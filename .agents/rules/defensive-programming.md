# Defensive Programming Rules

These rules restrict defensive programming to system boundaries. They apply to production code,
test code, and code review.

## Principle

- Validate once at the boundary and trust the value after it. Boundaries are inbound requests,
  configuration, external payloads, files, messages, and rows read from storage.
- Fail loudly. An impossible state is a defect; return an error or panic where the invariant is
  violated instead of converting it into a default value, an empty result, or a log line.
- Every guard must name the concrete input or state that reaches it. If no such input exists
  today, delete the guard.

## Prohibited

- Presence checks or unwraps on values that cannot be absent: injected collaborators, values
  created in the same function, and values already enforced by a constructor or type.
- Guards that only restate a required function parameter or type invariant.
- Error handling that logs and continues, returns a fallback, or replaces the error with a new
  copy of itself.
- Panicking on untrusted input; use the boundary error path. `unwrap()` and `expect()` are for
  invariants that the type system cannot express and must carry a proof in their message.
- Defaults that hide failure: zero or empty-string fallbacks, empty collections returned on
  error, unbounded retries, and best-effort branches that report nothing.
- The same validation repeated in transport, service, and persistence layers. Validate where the
  rule is owned; downstream layers assume it.
- Optional or nullable wrappers used only to avoid a check the type system already covers.
- Defensive copies of immutable values and of collections that are never mutated.
- Type checks and casts for types the signature already guarantees.
- Parameters, overloads, flags, and abstractions added for hypothetical callers.
- Hardening of code the task does not touch: new guards, retries, or fallbacks on unrelated
  paths.
- Wrapping an error without adding context.

## Required

- Validate inbound requests at the transport boundary with the chosen framework's standard
  validation, configuration at startup, and external payloads at the adapter that receives them.
- Enforce invariants in constructors and factory functions so callers never re-check them.
- When a guard is necessary, return an error that names the violated invariant and the offending
  value. Panic only for an internal invariant violation, never for untrusted input.
- Prefer types that make illegal states unrepresentable: newtypes, enums, and constructors that
  return `Result`.
- Handle an error only in the layer that can act on it; otherwise let it propagate.
- Return an empty collection only when empty is a valid answer; never use it as an error mask.
- Do not test states the types or schema make impossible; test boundary rejection instead.

## Review

- For every added condition, error conversion, presence check, default, and retry, ask which
  concrete input reaches it. Remove it when the answer is hypothetical.
- Report each removed guard and the failure it claimed to prevent.
