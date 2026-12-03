//! End-to-end: source text → compile → verify → register-frame VM.
use seedvm::executor::VM;
use seedvm::state::VmError;
use seedvm::value::Value;

fn build(src: &str) -> seedc::ir::Module {
    let bytes = seedc::compile(src).unwrap_or_else(|e| panic!("compile failed: {e:?}\n{src}"));
    let module = seedc::binary::deserialize(&bytes).expect("deserialize");
    seedc::ir::verify(&module).expect("verify");
    module
}

fn run(src: &str) -> (Value, Vec<String>) {
    let mut vm = VM::new(build(src), 7);
    vm.echo_stdout = false;
    let v = vm
        .run_main()
        .unwrap_or_else(|e| panic!("runtime error: {e:?}\n{src}"));
    (v, vm.output)
}

fn run_err(src: &str) -> VmError {
    let mut vm = VM::new(build(src), 7);
    vm.echo_stdout = false;
    vm.run_main().expect_err("expected a runtime error")
}

fn int(src: &str) -> i64 {
    match run(src).0 {
        Value::I64(n) => n,
        other => panic!("expected integer, got {other:?}"),
    }
}

#[test]
fn hello_prints_the_real_string() {
    let (_, out) = run(r#"fn main() { print("Hello, Agent!") }"#);
    assert_eq!(out, vec!["Hello, Agent!"]);
}

#[test]
fn variables_and_arithmetic() {
    assert_eq!(
        int("fn main() -> i64 { let a = 3; let b = 4; let c = a + b; c * c }"),
        49
    );
}

#[test]
fn shadowing_and_block_scope() {
    assert_eq!(
        int("fn main() -> i64 { let x = 1; { let x = 10; x }; x }"),
        1
    );
    assert_eq!(int("fn main() -> i64 { let x = 1; let x = x + 1; x }"), 2);
}

#[test]
fn function_calls_return_values() {
    let src = "fn add(a: i64, b: i64) -> i64 { a + b }
               fn main() -> i64 { add(add(1, 2), add(3, 4)) }";
    assert_eq!(int(src), 10);
}

#[test]
fn recursion_works() {
    let fact = "fn fact(n: i64) -> i64 { if n <= 1 { 1 } else { n * fact(n - 1) } }
                fn main() -> i64 { fact(10) }";
    assert_eq!(int(fact), 3_628_800);
    let fib = "fn fib(n: i64) -> i64 { if n < 2 { n } else { fib(n - 1) + fib(n - 2) } }
               fn main() -> i64 { fib(15) }";
    assert_eq!(int(fib), 610);
}

#[test]
fn if_is_an_expression_and_code_after_it_runs() {
    let src = "fn main() -> i64 { let a = if 1 < 2 { 10 } else { 20 }; a + 1 }";
    assert_eq!(int(src), 11);
}

#[test]
fn while_loops_and_assignment() {
    let src = "fn main() -> i64 { let i = 0; let s = 0; while i < 10 { s += i; i += 1; } s }";
    assert_eq!(int(src), 45);
}

#[test]
fn for_over_ranges() {
    assert_eq!(
        int("fn main() -> i64 { let s = 0; for i in 0..5 { s += i; } s }"),
        10
    );
    assert_eq!(
        int("fn main() -> i64 { let s = 0; for i in 1..=5 { s += i; } s }"),
        15
    );
}

#[test]
fn loop_break_with_value_and_continue() {
    assert_eq!(
        int("fn main() -> i64 { let i = 0; loop { i += 1; if i == 7 { break i * 2; } } }"),
        14
    );
    let src =
        "fn main() -> i64 { let s = 0; for i in 0..10 { if i % 2 == 0 { continue; } s += i; } s }";
    assert_eq!(int(src), 25);
}

#[test]
fn logical_operators_short_circuit() {
    // `boom` would divide by zero if it ran
    let src = "fn boom() -> bool { 1 / 0 == 0 }
               fn main() -> bool { false && boom() }";
    assert_eq!(run(src).0, Value::Bool(false));
    let src = "fn boom() -> bool { 1 / 0 == 0 }
               fn main() -> bool { true || boom() }";
    assert_eq!(run(src).0, Value::Bool(true));
}

#[test]
fn bitwise_and_shift_operators() {
    assert_eq!(int("fn main() -> i64 { (6 & 3) | (1 << 4) }"), 18);
    assert_eq!(int("fn main() -> i64 { 5 ^ 1 }"), 4);
}

#[test]
fn strings_compare_and_concatenate() {
    let (v, _) = run(r#"fn main() -> string { "foo" + "bar" }"#);
    assert_eq!(v, Value::String(std::rc::Rc::new("foobar".into())));
    assert_eq!(
        run(r#"fn main() -> bool { "a" < "b" }"#).0,
        Value::Bool(true)
    );
}

#[test]
fn match_literals_wildcard_binding_and_guard() {
    let m = |n: i64| {
        int(&format!(
            "fn main() -> i64 {{ match {n} {{ 1 => 100, 2 => 200, x if x > 50 => x, _ => 0 }} }}"
        ))
    };
    assert_eq!((m(1), m(2), m(77), m(5)), (100, 200, 77, 0));
}

#[test]
fn non_exhaustive_match_traps() {
    let err = run_err("fn main() -> i64 { match 3 { 1 => 1, 2 => 2 } }");
    assert!(matches!(err, VmError::Trap(m) if m.contains("non-exhaustive")));
}

#[test]
fn print_formats_each_value() {
    let (_, out) = run(r#"fn main() { print("n =", 42); print(1 + 2); print(2.5, true) }"#);
    assert_eq!(out, vec!["n = 42", "3", "2.5 true"]);
}

#[test]
fn perform_inside_discharge_records_the_real_effect_name() {
    let src = r#"fn main() { discharge 1 with { confidence: 0.5, taint: 0.5 } { perform Effect::Search("q") } }"#;
    let mut vm = VM::new(build(src), 7);
    vm.echo_stdout = false;
    vm.run_main().expect("runs");
    assert_eq!(vm.state.effects, vec!["Effect::Search".to_string()]);
}

#[test]
fn break_out_of_a_discharge_inside_a_loop_closes_the_scope() {
    // verifier + VM both accept it: DischargeEnd is emitted before the jump
    let src = r#"fn main() -> i64 {
        let n = 0;
        loop {
            discharge 1 with { confidence: 0.5, taint: 0.5 } {
                perform Effect::Tick(n);
                n += 1;
                if n == 3 { break n; }
            }
        }
    }"#;
    assert_eq!(int(src), 3);
}

#[test]
fn runtime_errors_are_reported() {
    assert!(matches!(
        run_err("fn main() -> i64 { 1 / 0 }"),
        VmError::DivisionByZero
    ));
    assert!(matches!(
        run_err("fn f(n: i64) -> i64 { f(n + 1) } fn main() -> i64 { f(0) }"),
        VmError::CallDepthExceeded { .. }
    ));
}

#[test]
fn runaway_loop_hits_the_step_limit() {
    let mut vm = VM::new(build("fn main() { loop { } }"), 7);
    vm.echo_stdout = false;
    vm.max_steps = 10_000;
    assert!(matches!(vm.run_main(), Err(VmError::FuelExhausted { .. })));
}

// ── compile-time rejection (fail closed) ──

fn compile_err(src: &str) -> String {
    format!(
        "{:?}",
        seedc::compile(src).expect_err("expected a compile error")
    )
}

#[test]
fn unresolved_names_and_calls_are_compile_errors() {
    assert!(compile_err("fn main() -> i64 { nope }").contains("UnresolvedName"));
    assert!(compile_err("fn main() { nope(1) }").contains("UnresolvedName"));
}

#[test]
fn wrong_argument_count_is_a_compile_error() {
    assert!(
        compile_err("fn f(a: i64) -> i64 { a } fn main() -> i64 { f(1, 2) }").contains("argument")
    );
}

#[test]
fn unsupported_constructs_are_compile_errors_not_silent_nops() {
    // method calls and member access parse but have no back end yet
    assert!(compile_err("fn main() { let a = 1; a.foo() }").contains("not supported"));
    assert!(compile_err("fn main() { let a = 1; let b = a.field; }").contains("not supported"));
}

#[test]
fn break_outside_a_loop_is_a_compile_error() {
    assert!(compile_err("fn main() { break; }").contains("outside of a loop"));
}

// ── type checking (CP5) ──

fn rejects(src: &str) {
    let e = compile_err(src);
    assert!(
        e.contains("Mismatch"),
        "expected a type mismatch for:\n{src}\ngot: {e}"
    );
}

#[test]
fn ill_typed_programs_are_rejected_at_compile_time() {
    rejects(r#"fn main() -> i64 { 1 + "a" }"#);
    rejects(r#"fn main() { let x: i64 = "s"; }"#);
    rejects("fn main() { if 1 { } }");
    rejects("fn main() { while 3 { } }");
    rejects(r#"fn f() -> i64 { "x" }"#);
    rejects("fn f(a: i64) -> i64 { a } fn main() -> i64 { f(true) }");
    rejects(r#"fn main() -> i64 { if true { 1 } else { "a" } }"#);
    rejects(r#"fn main() -> bool { 1 == "a" }"#);
    rejects(r#"fn main() { let x = 1; x = "a"; }"#);
    rejects("fn main() { let x = 1; x += 2.5; }");
    rejects("fn main() -> i64 { 1 + 2.5 }");
    rejects("fn main() -> bool { !5 }");
    rejects("fn main() -> i64 { true && 1; 0 }");
    rejects("fn main() { for i in 0..true { } }");
    rejects(r#"fn main() -> i64 { match 1 { "a" => 1, _ => 2 } }"#);
    rejects("fn main() -> i64 { return true; }");
}

#[test]
fn well_typed_programs_with_divergence_and_dynamic_values_are_accepted() {
    // `return` / `break` / `loop {}` have type Never and fit any context
    assert_eq!(
        int("fn f(c: bool) -> i64 { if c { return 1 } else { 2 } } fn main() -> i64 { f(true) + f(false) }"),
        3
    );
    assert_eq!(
        int("fn main() -> i64 { let i = 0; loop { i += 1; if i > 4 { break i; } } }"),
        5
    );
    // dynamic values (effects, inference) are compatible with any type
    let src = r#"fn main() -> i64 {
        let r = discharge 1 with { confidence: 0.5, taint: 0.5 } { perform Effect::Probe(1) };
        0
    }"#;
    assert_eq!(int(src), 0);
    // unit-returning function used as a statement; if-without-else is unit
    run("fn tick() { print(1) } fn main() { tick(); if true { tick() } }");
    // string concatenation and comparison type-check
    assert_eq!(
        run(r#"fn main() -> bool { "a" + "b" == "ab" }"#).0,
        Value::Bool(true)
    );
    // integers and floats do not mix, but each works alone
    assert_eq!(run("fn main() -> f64 { 1.5 * 2.0 }").0, Value::F64(3.0));
}

#[test]
fn the_type_error_names_expected_and_found() {
    let e = compile_err(r#"fn main() -> i64 { 1 + "a" }"#);
    assert!(e.contains("integer") && e.contains("string"), "got: {e}");
}

// ── CP6: selecting discharge, budgets, capabilities ──

const PICK: &str = r#"
fn pick(lo: f64) -> i64 {
    let r = with_confidence(1, lo, 0.99);
    discharge r {
        confidence >= 0.9 => { perform Effect::Act(1); 1 }
        confidence >= 0.5 => { perform Effect::Careful(1); 2 }
        else => { 3 }
    }
}
"#;

#[test]
fn a_selecting_discharge_picks_the_first_arm_whose_confidence_holds() {
    let src =
        format!("{PICK} fn main() -> i64 {{ pick(0.95) * 100 + pick(0.6) * 10 + pick(0.2) }}");
    let mut vm = VM::new(build(&src), 7);
    vm.echo_stdout = false;
    assert_eq!(vm.run_main().expect("runs"), Value::I64(123));
    // the fallback arm ran without performing anything
    assert_eq!(
        vm.state.effects,
        vec!["Effect::Act".to_string(), "Effect::Careful".to_string()]
    );
}

#[test]
fn with_no_matching_arm_and_no_else_the_program_traps() {
    let src = r#"fn main() -> i64 {
        discharge with_confidence(1, 0.2, 0.9) {
            confidence >= 0.9 => { 1 }
            confidence >= 0.8 => { 2 }
        }
    }"#;
    assert!(matches!(run_err(src), VmError::Trap(m) if m.contains("no `discharge` arm")));
}

#[test]
fn a_single_arm_is_a_gate_and_a_refused_gate_is_an_error() {
    let src = r#"fn main() -> i64 {
        discharge with_confidence(1, 0.2, 0.9) with { confidence: 0.9, taint: 0.5 } { 1 }
    }"#;
    assert!(matches!(run_err(src), VmError::LowConfidence { .. }));
    let ok = r#"fn main() -> i64 {
        discharge with_confidence(1, 0.95, 0.99) with { confidence: 0.9, taint: 0.5 } { 7 }
    }"#;
    assert_eq!(int(ok), 7);
}

#[test]
fn the_gate_uses_the_lower_bound_not_the_upper_bound() {
    // upper bound 0.99 would pass 0.9; the lower bound 0.2 must not
    let src = r#"fn main() -> i64 {
        discharge with_confidence(1, 0.2, 0.99) with { confidence: 0.9, taint: 0.5 } { 1 }
    }"#;
    assert!(matches!(run_err(src), VmError::LowConfidence { .. }));
}

#[test]
fn budget_is_parsed_lowered_and_validated() {
    let ok = |b: &str| {
        format!(
            "fn main() -> i64 {{ discharge with_confidence(1, 0.9, 0.99) with {{ confidence: 0.5, taint: 0.5, budget: {b} }} {{ 4 }} }}"
        )
    };
    assert_eq!(int(&ok("remaining")), 4);
    assert_eq!(int(&ok("1000")), 4);
    assert!(compile_err(&ok("lots")).contains("budget"));
}

#[test]
fn an_invalid_uncertain_interval_is_an_error() {
    assert!(matches!(
        run_err("fn main() -> i64 { let r = with_confidence(1, 0.9, 0.1); 0 }"),
        VmError::InvalidOperand(_)
    ));
}

const NET: &str = r#"fn main() {
    discharge 1 with { confidence: 0.5, taint: 0.5 } {
        perform Effect::Fetch(1) requires cap::network_read
    }
}"#;

#[test]
fn requires_is_enforced_at_run_time() {
    // no grant: the effect is refused before it runs
    let mut vm = VM::new(build(NET), 7);
    vm.echo_stdout = false;
    assert!(
        matches!(vm.run_main(), Err(VmError::MissingCapability(c)) if c == "cap::network_read")
    );
    assert!(vm.state.effects.is_empty(), "the effect must not have run");
    // granted: it runs
    let mut vm = VM::new(build(NET), 7);
    vm.echo_stdout = false;
    vm.grant_capability("cap::network_read");
    vm.run_main().expect("runs with the grant");
    assert_eq!(vm.state.effects, vec!["Effect::Fetch".to_string()]);
}

#[test]
fn a_different_capability_does_not_satisfy_requires() {
    let mut vm = VM::new(build(NET), 7);
    vm.echo_stdout = false;
    vm.grant_capability("cap::network_write");
    assert!(matches!(vm.run_main(), Err(VmError::MissingCapability(_))));
}

#[test]
fn the_capability_manifest_is_static_and_sorted() {
    let src = r#"fn a() { discharge 1 with { confidence: 0.5, taint: 0.5 } {
            perform Effect::X(1) requires cap::zeta;
            perform Effect::Y(1) requires cap::alpha;
            perform Effect::Z(1) requires cap::alpha
        } }
        fn main() { a() }"#;
    assert_eq!(
        build(src).required_capabilities(),
        vec!["cap::alpha", "cap::zeta"]
    );
    assert!(build("fn main() { print(1) }")
        .required_capabilities()
        .is_empty());
}

#[test]
fn an_else_arm_that_performs_is_rejected_at_compile_time() {
    let src = r#"fn main() -> i64 {
        discharge with_confidence(1, 0.9, 0.99) {
            confidence >= 0.5 => { 1 }
            else => { perform Effect::X(1); 2 }
        }
    }"#;
    assert!(compile_err(src).contains("UndischargedEffect"));
}
