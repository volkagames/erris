# Changelog

Notable changes to `erris`. Versions follow [Semantic Versioning](https://semver.org).

## [4.3.0] — unreleased

### Added

- **`StdOk` and `StdErr` in the prelude, in both modes.** std `Result`'s
  variants under short names, for a module that globs the prelude and also
  builds std results — a `fmt::Display` impl, a serde impl: `StdOk(())` where
  `std::result::Result::Ok(())` was written. The names exist with and without
  `tracked`, so that source reads the same in both modes.

### Documentation

- **README, "Tracked results (nightly)":** the design runs ahead of the
  language and the language moves the same way — the 2026 goals stabilize
  `Try` (rust-lang/goals#654) with this very pattern as their motivating
  example; the nightly gate is a feature gate, not a design bet.

## [4.2.0] — 2026-12-03

### Added

- **`erris::error!`, `warn!`, `info!`, `debug!` and `trace!`.** Each writes a
  failure's log line inside the span the report was raised in, at its level,
  with `error = ?report` and the caller's own fields and message:
  `erris::warn!(err, key = %key, "deleting failed")`. The code that logs a
  failure often runs after that span closed, where a plain `tracing::warn!`
  loses the span's fields. The event expands at the call site, so its target,
  file and line are the caller's. The macros sit at the crate root, outside the
  prelude, so they never collide with `tracing`'s; call them by path. They
  take any value with a `span()`, a treat `ApiError` included. Feature `span`.
  A crate that globs the whole of erris (`use erris::*`) next to tracing's
  macros (`use tracing::*`, `#[macro_use] extern crate tracing`) now finds
  `warn!` and its siblings ambiguous; name one of them by path.

## [4.1.0] — 2026-12-03

### Added

- **`Report::span()` and the `span` feature.** A report holds the span it was
  raised in, and keeps it open while the report lives. A link put on top keeps
  its cause's span, as the span trace does. The code that logs a failure, often
  after the span that raised it has closed, enters it
  (`report.span().in_scope(|| tracing::error!(..))`), and the line carries that
  span's fields as fields, not as text. A span trace can only be printed. The
  feature needs no subscriber layer; `spantrace` turns it on, so the default
  build has it.

## [4.0.0] — unreleased

All changes are in the nightly `tracked` feature. Code that does not enable it
builds and behaves as on 3.4. The step-by-step upgrade is in the README,
[Upgrading from 3.4 to 4.0](README.md#upgrading-from-34-to-40).

### Why

**A report is the outermost container.** A `Report` collects context and
locations as an error climbs the stack. A typed error, such as an HTTP layer's
`ApiError`, carries a report as its source, never the other way round. 3.4.2
broke that rule: a `?` turned a `Report` into any type with a `From<Report>`
impl. That caused two problems.

- **Closures and async blocks lost their error type.** If a report's `?` could
  produce any type with `From<Report>`, a closure or an async block whose
  error came from that `?` had no single error type. So
  `tokio::spawn(async move { work().await?; Ok(()) })` stopped compiling with
  `E0283`, and needed an `erris::Result::<_>::Ok(())` in every such block.
- **The error code was guessed, silently.** A `From<Report> for ApiError` sees
  a bare report after the fact. It can only guess the code, usually
  `internal_error`. Every `?` on an `erris::Result<T>` in a handler took that
  guess without a word: a missing record that should answer 404 answered 500,
  and the compiler pointed at nothing.

In 4.0 a report's `?` goes only into a report. The step that knows what
failed names the code, with a constructor that keeps the report as its source:
`.map_err(ApiError::not_found)?`, or the extension your error crate provides
(treat: `wrap_api_code`). A closure or an async block over a report infers its
type again.

**Why typed errors must be `std::error::Error`.** The conversion between
typed errors must never overlap with the report rule. `Report` cannot be a std
error, because its blanket `From<T: Error>` would clash with the reflexive
`From`. So "a typed error converts if it is a std error" keeps the two rules
apart, both for the compiler's coherence check and for type inference. A
tracked error gets logged and reported anyway, so `Display` and `Error` are
expected of it.

**Why a major version.** 3.4.2 shipped this conversion as a patch release and
broke code that compiled on 3.4.1. 4.0 changes the rules of `?` again, so the
change goes out under a major version. Users who stay on 3.x should pin
`=3.4.1`.

### Breaking

- **A `?` on an `erris::Result<T>` no longer makes a typed error.** It used
  to, in a function returning `erris::Result<_, B>`, when `B: From<Report>`
  (3.4.2). Now it does not compile: name the error at the failing step.
- **A tracked error type that is not a `std::error::Error` has no `?`.** Not
  even into its own type or into a std `Result`. Its results are not `Try`
  either, so `try_fold`, `try_for_each`, `try_collect` and `try` blocks are out
  too. To fix, give the type `Display` and `impl std::error::Error for X {}`.
- **Code generic over the error type needs `E: PassOn<E>`.** `E: TrackedError`
  alone no longer allows a `?`. Write `E: PassOn<E>`, and add `E: PassOn<F>`
  for a `?` into `erris::Result<_, F>`. rustc suggests `E: std::error::Error`
  instead, but that bound excludes `Report`.
- **No `?` on `TrackedResult<_, &mut E>` of a typed error** (the result of
  `as_mut()`), because std makes `&E` a std error but not `&mut E`. Take the
  error out, or use `as_ref()`. A borrowed `Report`, `&` or `&mut`, keeps its
  `?` into a result over the same borrow.
- **If you are coming from 3.4.1:** the error type of a `?`'s operand is not
  inferred from the function's return type. Wherever any type with a `From`
  impl would fit, the `?` fails with `E0283`. This happens in three places:
  - a closure or an async block over a typed error: give it a return type;
  - `Err(x.into())?`: write `Err(B::from(x))?`;
  - `make()?` for a callee generic over its error type: write `make::<B>()?`.

  This arrived with 3.4.2 and does not change in 4.0.

### Added

- **`?` converts between typed errors through `From`.** A `?` on
  `erris::Result<T, A>`, where `A` is a std error, compiles in a function
  returning `erris::Result<U, B>` wherever `B: From<A>`. It records one hop, at
  the `?`, on the converted error. A typed std error still becomes a `Report`
  as in 3.4.0.
- **`erris::tracked::PassOn<F>`**, a sealed trait that holds the rules above:
  what a `?` passes on, and into what. Its one public use is the bound for
  generic code.

### Fixed

- **A closure or an async block over a `Report` infers its error type again.**
  The `erris::Result::<_>::Ok(..)` annotations added for 3.4.2 can go.

### Documentation

- **New README section, "A Report stays a Report":** the rules as a table,
  the reasons, examples, and what changes for each kind of code.
- **The std `Result` boundary is described as it works.** A std `Result`
  follows std's rules on either side of a `?`. A report leaves erris as itself
  or as a `Box<dyn std::error::Error + Send + Sync>`. erris writes no
  `From<Report>` into a typed error.
- **`TrackedError::track_hop` documents when it runs:** after `From` when the
  `?`'s function returns a tracked result, and before `From` when it returns a
  std `Result`.

## [3.4.2]

- With `tracked`, a `?` converts between tracked error types through `From`.
  **This was a breaking change released as a patch.** Closures and async
  blocks over a `Report` need an annotation (`E0283`), and so do
  `Err(x.into())?` and calls to callees generic over their error type. A `?`
  silently turns a `Report` into any typed error with `From<Report>`. 4.0.0
  replaces this behaviour, and its notes explain why.
