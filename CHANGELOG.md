# Changelog

## Checkpoint 6

### Added
- **Selecting `discharge`:** several arms choose the first whose lower-bound confidence holds; `else` is the fallback and has no authority to
  `perform` (checked by `effectck` and the verifier); no match traps. Opcodes `ConfidenceGe`, `Uncertain`.
- **`requires cap::X` enforced:** `CapCheck` at run time, `seed run --grant CAP`, `VM::grant_capability`, static manifest `Module::required_capabilities()`.
- `budget: N` lowered; `with_confidence(value, lo, hi)` builtin.
- `docs/ASL_CP6_RESEARCH_NOTES.md`: frontier and competitive round (Scala capture checking, Turn, ELBA, Progent, PCAS, PACE).
- 11 new tests; **266 total**.

### Fixed
- `print` printed `42i64`; now plain.
- VM dispatch no longer clones every instruction.
- Removed unused `tracing` dependency from seeddbg.

### Known gaps
- `think`/`infer`/`ask`/`confident` are not parseable; `requires` has no token verification or static tracking. See Arc42 §8.4, §8.5 (CP7 plan).

## Checkpoint 5

### Added
- **Type checking:** a gradual checker (`integer`/`float`/`bool`/`string`/`unit`, plus `dynamic` and `never`) runs on every compile;
  ill-typed programs are compile errors (no implicit conversions). Spec Annex S.7a.
- 3 type-checking tests (16 ill-typed programs rejected, divergence/dynamic cases accepted); **255 tests total**.

### Fixed
- `parse_type` made every type `Named`, so `i64`/`string`/`bool` annotations were never recognised as primitives; they now are.
- Removed the dormant, never-called unification engine from `typeck.rs`.

### Known gaps
- Widths, user-defined types and generics are not tracked (`dynamic`). See Arc42 §8.4 and §8.5 (CP6 plan).

## Checkpoint 4

### Added
- **Register-frame VM (ADR-020 accepted):** per-call frames, real `Call`/recursion, string pool (`.aslb` 15.3), `Print`, `Trap`,
  bitwise opcodes, bounded call depth and step fuel; discharge authority is per frame.
- **Cursor-based lowering** with real `if`/`while`/`loop`/`for a..b`/`break value`/`continue`/short-circuit `&&` `||`/`match`
  (literals, `_`, names, guards), assignment and compound assignment; unresolved names and unsupported constructs are compile errors.
- **Dataflow IR verifier** (definite assignment, discharge depth at joins, operand/arity/range checks); `.aslb` is verified before run.
- Parser: assignment, compound assignment, ranges, bitwise operators, `continue`, `break value`.
- 23 end-to-end program tests (`seedvm/tests/programs.rs`); **252 tests total**.

### Fixed
- Lexer: `<<`/`>>`/`<<=`, `..` vs `..=`, `0..5`, `&=`, `|=`.
- `nameres` rewritten (two-pass, pattern binding, agent methods, builtins); fake "affine" rule removed.
- `binary.rs` header length is an explicit constant; older `.aslb` minors are rejected.
- Blanket `allow(unused)`/`allow(dead_code)` removed from `seedc`.

### Known gaps
- No type checking yet (`infer_types` is a no-op). See Arc42 §8.4 and §8.5 (CP5 plan).

## Checkpoint 3

### Fixed
- Block scoping in lowering restored (a CP2 overlay had replaced the lexical scope stack with a flat map): inner `let`
  shadows and no longer leaks.
- Multi-arm `discharge` is rejected as `Unsupported` instead of silently running every arm (fail closed).
- Core keywords (`let`, `fn`, `if`, ...) are reserved as names; domain keywords stay contextual.

### Changed
- Repo cleanup: removed tracked junk (`compile.log`, `run.log`, `fullRepoMixSnapshot.xml`, empty
  `ASl_1_0_0_tasklisttolaunch`) and the never-compiled root `tests/` (replaced by `seedc-cli/tests/cli_smoke.rs`).
- Removed every dependency cargo reports as unused (3 workspace-level, plus per-crate in seedc, seeddbg, seedls,
  seedpkg, seedvm); `lsp-types` is no longer built twice. MSRV is declared once and inherited by all crates.
- Renamed `docs/book/...Multi_Agent_Systems (2).pdf` to `docs/book/ASL_Unified_Effect_Type_System_Paper.pdf`
  (landing-page link updated).
- CI: runs on every branch push; added the dead-module guard (ADR-017).

### Added
- `seedc-cli/tests/cli_smoke.rs` (6 end-to-end tests) and 4 front-end regression tests: **206 tests total**.
- `docs/ASL_CP3_RESEARCH_NOTES.md` (evidence register, OWASP crosswalk, proposals).
- Spec draft Annex S (implemented syntax and gate semantics); Arc42 draft ADR-020 recommendation, ADR-027..030,
  Phase 0 status table, Reality Register (§8.4) and CP3 plan (§8.5); addendum items 18-27.

## Checkpoint 2

### Fixed
- Repo builds again (`lower_ident` / local name binding in lowering).
- `=>` is now lexed as one token (match and discharge arms could never parse).
- Parse errors are returned instead of printed and ignored; recovery can no
  longer loop forever on a stray token.
- Statements in blocks are chosen by lookahead; `let` is a real `Stmt::Let`, so
  effect/taint/contract checks now see it. Block-like expressions end a
  statement without `;`.
- Effect, taint and contract passes now cover agent and impl methods.
- Domain keywords (`query`, `memory`, ...) work as identifiers.
- `discharge` keeps its thresholds; VM gates use the lower confidence bound
  (fail-closed), report distinct taint/budget errors, and the discharge scope
  now closes (`DischargeEnd`).
- `seedls`, `seedfmt`, `seeddbg`, `seedpkg` compile and are in the workspace;
  `seeddbg` is now a small dependency-free DAP server.
- clippy `-D warnings` clean; `ast_dump.txt` only with `--features debug-ast-dump`.

### Added
- `§NAME { key: value }` seed blocks, `discharge e with { .. } { .. }`,
  `perform Effect::X(args) requires cap::Y`.
- Regression tests (`seedc/tests/frontend.rs`) and a CI smoke test of the examples.

### Known gaps (next)
- VM is a stack machine while the compiler emits SSA: variables and user
  function calls do not execute correctly yet.
- `typeck::infer_types` is a no-op; `nameres` is not a real resolver.
- IR has no string pool (effect names and `print` text are not preserved).
