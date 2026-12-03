# ASL CP6 Research Notes: frontier and competitive round (2026-11-24)

Same evidence rule as `docs/ASL_CP3_RESEARCH_NOTES.md`: everything here was read at
**abstract / excerpt level through search results**, so **nothing here may ground a MUST**.
Statuses: **EXCERPT** (abstract plus fragments read), **AUTHOR-CLAIM** (a comparison the
authors made about their own work, unchecked), **PROPOSAL** (ASL design idea).

## 1. Competitive landscape

### 1.1 Language-level approaches (closest to ASL)

| System | What it is | Key ideas | Status |
|---|---|---|---|
| **Scala 3 capture checking** as an agent "safety harness" (Odersky et al., arXiv:2603.00991, Mar 2026) | Agents write code in a capability-safe typed language instead of calling tools directly | Capabilities are ordinary variables tracked *statically* by the type system; using an undeclared capability is rejected before the program runs; "local purity" enforced by types; reported: agents generate capability-safe code without significant task loss | EXCERPT |
| **Turn** (Kizito, arXiv:2603.08755, Mar 2026) | Compiled, actor-based language with a Rust bytecode VM for agentic software | "Cognitive type safety" (a struct definition becomes a JSON Schema that types LLM output); per-agent context window, memory and mailbox; opaque, unforgeable capability handles issued by the VM host (no raw credentials in program memory); durable execution (checkpoint/resume); open source. Single-author preprint | EXCERPT, AUTHOR-CLAIM |
| **Language-Based Agent Control** (ELBA, arXiv:2605.12863) | One typed host language (Haskell) for scaffolding, agent-generated code and libraries | Type system as the outer control layer: capabilities, information-flow control and resource bounds hold for the whole system; effect-restricting EDSLs | EXCERPT |

### 1.2 Runtime policy and information-flow approaches

| System | Idea | Status |
|---|---|---|
| **Progent** (Shi et al., arXiv:2504.11703; UC Berkeley) | Tool-level privilege control with a JSON policy DSL: allow/deny on tools and argument conditions, **fallback actions when a call is blocked**, dynamic policy updates | EXCERPT |
| **PCAS** (arXiv:2602.16708) | Policy compiler: system state as a dependency graph of events; policies in a Datalog-derived language; a reference monitor intercepts all actions. Its own comparison table ranks Progent, NeMo Guardrails, Invariant Guardrails, AgentSpec, ShieldAgent, GuardAgent and FIDES below PCAS | EXCERPT, **AUTHOR-CLAIM** (self-comparison) |
| **CaMeL / FIDES** | control/data-flow separation and IFC labels (see CP3 notes R1, R2) | EXCERPT |
| **PACE** (arXiv:2610.01349), AgentArmor, Task Shield, ClawGuard | provenance-aware capability enforcement; trace-as-program-graph typing; task-alignment checks; user-confirmed rules at tool boundaries | EXCERPT (described in PACE's related-work text) |

## 2. Where ASL stands (honest)

| Capability | Competitors | ASL today |
|---|---|---|
| Static capability tracking in the type system | Scala capture checking, ELBA | **Not yet.** CP6 adds a *static manifest* (`Module::required_capabilities`) and a run-time check; capabilities are not yet tracked through types or function signatures |
| Run-time capability enforcement | Turn (host-issued handles), Progent, PACE | **Yes (CP6)**: `perform .. requires cap::X` lowers to a `CapCheck`; the host grants (`--grant`, `VM::grant_capability`); without a grant the effect never runs. No token verification/attenuation yet, though `capability.rs` implements both |
| Fallback when an action is blocked | Progent | **Yes (CP6)**: a selecting `discharge` has an `else` arm that runs *without* authority to `perform` |
| Dynamic policy update | Progent | No |
| Datalog-style policy / provenance graph | PCAS | `datalog.rs` and `trace_events.rs` exist as tested libraries; **not wired** into the executor |
| Information-flow control | CaMeL, FIDES, ELBA | static taint pass + `taint.rs` library; **not wired** to the executor |
| **Calibrated confidence gates** | none of the above | **Partly.** Lower-bound (fail-closed) gating with a selecting/fallback structure is implemented and tested; *calibration* of the interval is not (see CP3 notes P1) |
| Typed LLM output (schema) | Turn | No. `infer`/`think`/`ask` cannot even be written in source yet |
| Durable execution / checkpoint-resume | Turn | No |
| Isolation per agent (context, memory, mailbox) | Turn | Library pieces only |
| Protocol bindings (MCP 2026-07-28, A2A v1.0) | not the focus of the above | tested libraries (see addendum §7) |

Reading of the table: ASL's *differentiators* are confidence-gated, scope-limited effects
(`discharge`) and the combination with taint, capabilities, bi-temporal memory and protocol
bindings in one language. Its *gaps* against published competitors are static capability
tracking (Scala, ELBA), typed model outputs and durable execution (Turn), and wiring its
policy libraries into the executor (PCAS). None of these comparisons is independently verified.

## 3. Proposals

* **P6 — static capability sets (from Scala capture checking / ELBA):** give each function an
  inferred capability set (the union of its `requires` plus its callees'); `seed check --caps`
  prints it; a function annotated with a capability budget that exceeds it is a compile error.
  This turns the CP6 manifest into a type-level guarantee.
* **P7 — typed inference (from Turn):** `infer<T>(prompt)` where `T` is a record type; the
  compiler derives a schema, the VM validates model output against it and returns a value whose
  *confidence* comes from the validation outcome plus the calibration of P1. Failure to validate
  is a typed error, not a string.
* **P8 — durable execution (from Turn):** checkpoint a frame stack + memory at `discharge`
  boundaries so an agent can resume after a crash without re-performing effects; effects are
  recorded in the trace log with idempotency keys.
* **P9 — wire the policy libraries:** call `taint.rs` on `perform` arguments and `capability.rs`
  token verification on `CapCheck`, with `datalog.rs` as the policy backend (the PCAS idea, built
  from parts ASL already has).

## 4. Sources

* Odersky et al., *Tracking Capabilities for Safer Agents* — arXiv:2603.00991
* Kizito, *Turn: A Language for Agentic Computation* — arXiv:2603.08755
* *Language-Based Agent Control* — arXiv:2605.12863
* Shi et al., *Progent: Programmable Privilege Control for LLM Agents* — arXiv:2504.11703
* *PCAS: Policy Compiler for Secure Agentic Systems* — arXiv:2602.16708
* *PACE: Provenance-Aware Capability Enforcement for Tool-Using LLM Agents* — arXiv:2610.01349
