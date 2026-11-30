# erris

`Report` is a container that wraps any error and builds a chain of causes as it
propagates, recording context and a caller location at each `?`. Its job is
introspection: instead of collapsing failures into one opaque value, it keeps the
whole chain walkable — and prints a readable message chain with the exact source
location of every link.

## Why not just [`eyre`]

erris covers the same job as `eyre` — one report type, `?`-friendly context — but
keeps the internals honest:

- **A real enum, no vtable magic.** The report is a concrete
  `enum ReportType { Transparent, Message, Report, ArcReport, Error, Wrapper }`,
  not a type-erased handler behind a hand-built vtable. Match on it, read it in a
  debugger, reason about its layout — the type tells the truth.
- **`wrap` / `track` take real errors, not anything that formats to a string.**
  Context methods are bounded on `std::error::Error` (via `IntoReport`), so a
  lossy `Display` / `Into<String>` value cannot silently become an error link.
- **Introspection-first.** The chain is walkable (`chain`, `unwrap_ref` /
  `unwrap_recursive`) and, with `to_json`, captured as JSON for structured
  logging — not just a `Display` blob.
- **`Location` instead of a backtrace by default.** Each link records a
  `&'static Location` via `#[track_caller]` — cheap, allocation-free, and it
  points at the propagation site instead of dumping a noisy stack. A full
  `Backtrace` stays available behind an opt-in feature.
- **Native `tracing` integration.** Each report captures the active span, and the
  `tracing_fields` layer records that span's field values into the report itself.
  `to_json` then emits the whole span chain — target, name, source location and
  captured fields — right in the log line, so the request id / user / route
  travels with the error instead of living in a separate log elsewhere.
- **Multiple `erris` versions coexist.** Reports cross a version boundary through
  the version-stable `erris-meta` trait (pinned to `1.x` forever, so its `TypeId`
  never splits): locations, spans, and both branches of every context wrapper
  survive, instead of collapsing into a bare `dyn Error` string mid-trace.

## Which method do I call?

The verb depends on what you are holding. Every one of them records a fresh
location via `#[track_caller]`.

| You have… | Call |
|-----------|------|
| a message or an error value | `report!` |
| a `Report` | `Report::with_message`, `with_report`, `with_err` |
| a `Result<T, E>` | `WrapReport::wrap_report`, `TrackReport::track`, `OkOrReport::ok_or_report` |
| an `Option<T>` | `OkOrReport::ok_or_report` |
| a `Result` with a boxed `dyn Error` | `WrapBoxReport::wrap_report` |

`with_*` operates on a report you already hold; the rest operate on the `Result`
or `Option` in the `?` position.

## Messages with arguments

Put a message that interpolates values in `format_args!`, not `format!` or a
closure:

```rust
let tpl = templates
    .get(code)
    .ok_or_report(format_args!("missing template `{code}`"))?;
```

`format!` builds the `String` on every call, the `Ok` path included.
`format_args!` only borrows its arguments, and the message is formatted when the
report is built, on the error path. `ok_or_report` and `wrap_report` take any
`ReportMessage`: a `&'static str`, a `String`, a `Cow<'static, str>` or
`format_args!(..)`.

The arguments themselves are evaluated up front:
`format_args!("{}", ty.to_rust())` calls `to_rust` on the `Ok` path too. When
the arguments are expensive, or the error is a report of its own, build it in
the closure:

```rust
let ty = key_ty.ok_or_report_with(|| report!("bad key `{}`", ty.to_rust()))?;
```

- a literal: `ok_or_report("missing id")`;
- a message with arguments: `ok_or_report(format_args!("missing `{code}`"))`;
- expensive arguments, or a report or error value: `ok_or_report_with(|| report!(..))`.

## Example

```rust
use erris::prelude::*;
use erris::report;

fn load() -> erris::Result<()> {
    let value: Result<(), std::io::Error> = Err(std::io::Error::other("disk gone"));
    value.wrap_report("could not load config")?;
    Ok(())
}
```

Debug output lists the message chain and the captured locations:

```text
could not load config

Caused by:
   0: disk gone

Location:
   0: src/config.rs:12:11
```

## Assertion macros — `be::*`

Check a value, get a `Result` instead of a panic:

```rust
use erris::be;

fn check(v: Option<u32>) -> erris::Result<u32> {
    let v = be::some!(v, "value is required")?;
    be::in_range!(v, 1..=100)?;
    Ok(v)
}
```

| Macro | `Ok` when | `Ok` value |
|-------|-----------|------------|
| `be::some!(opt)` | `Some(v)` | `v` (moved out) |
| `be::some_ref!(opt)` | `Some(v)` | `&v` |
| `be::none!(opt)` | `None` | `()` |
| `be::ok!(res)` | `Ok(v)` | `v` (moved out) |
| `be::err!(res)` | `Err(e)` | `e` (moved out) |
| `be::sure!(cond)` | the condition holds | `()` |
| `be::empty!(v)` / `be::non_empty!(v)` | `is_empty()` / `!is_empty()` | `()` |
| `be::zero!(v)` / `be::non_zero!(v)` | `== 0` / `!= 0` | `()` |
| `be::eq!(a, b)` / `be::ne!(a, b)` | `==` / `!=` | `()` |
| `be::lt!(a, b)` / `le!` / `gt!` / `ge!` | `<` / `<=` / `>` / `>=` | `()` |
| `be::matches!(v, Pat)` | the pattern matches | `()` |
| `be::contains!(hay, needle)` | `hay.contains(needle)` | `()` |
| `be::len!(v, n)` | `v.len() == n` | `()` |
| `be::in_range!(v, r)` | `r.contains(&v)` | `()` |

A macro that narrows a type hands back the narrowed value, a plain predicate
hands back `()`; the checked expression is evaluated exactly once. `be::ok!`
keeps the original error as the cause of the report instead of dropping it.
`be::matches!` matches by value, exactly like `std::matches!`; pass `&v` to keep
the value and bind references. Call the macros as `be::name!` — a glob
`use erris::be::*` clashes with std's `matches!`.

Every macro takes an optional message — a literal, a format string with
arguments, or any expression `report!` accepts. Without one the report names the
expression that failed:

```text
expected non zero: config.retries
expected timeout == expected, got 30 and 45
```

A message of your own replaces the default one, operand values included. The
comparison macros still record the operands in a span, but they reach the
report only with `spantrace` on and a `tracing_error::ErrorLayer` subscriber
installed.

## Tracked results (nightly)

With std `Result`, a `?` that hands a `Report` on unchanged records nothing: the
hop needs an explicit `.track()?`. The `tracked` feature turns `erris::Result`
into `TrackedResult`, whose `?` records the location itself:

```rust
use erris::prelude::*; // `Ok`/`Err`: std's by default, the tracking ones with `tracked`

fn parse(s: &str) -> erris::Result<u32> {
    let n: u32 = s.parse()?; // std error -> Report, located here
    Ok(n)
}

fn double(s: &str) -> erris::Result<u32> {
    let n = parse(s)?; // located here too, with no `.track()`
    Ok(n * 2)
}
```

The same code builds without `tracked`, so turning the feature on or off
changes no source. There the `?` in `double` records nothing; write
`parse(s).track()?` to locate that hop by hand.

`TrackedResult` mirrors the methods of std `Result`. Its error is a `Report`
unless the type names another error that implements `TrackedError` (see
[Other error types](#other-error-types)). A function whose signature a foreign
trait dictates — a `FromStr` impl, a serde or `fmt` impl — keeps returning std
`Result`; `?` converts in both directions
and records the hop either way. Each hop is recorded once: a report already
located on the `?` line — by `wrap_report`, a `be` macro, or the error
conversion itself — gets no second frame. `wrap_report`, `ok_or_report`,
`track` and the `be` macros return `erris::Result`, so with `tracked` on they
return a `TrackedResult`, and `be::ok!` / `be::err!` accept one.

Before turning it on:

- **It needs nightly.** The hook is `try_trait_v2`, which is unstable. Tested
  with the nightlies of 2026-07-30 (1.99) and 2026-09-25 (1.100).
- **It is not additive.** Cargo unifies features across the build, so `tracked`
  changes `erris::Result` for every crate that depends on erris, not only yours.
  Enable it in an application, never in a library.
- **`Ok` and `Err` come from the prelude.** A module that globs `erris::prelude`
  gets the tracking `Ok`/`Err` with `tracked` and std's without it. A bare
  `Result<T, E>` stays std's; an erris result is `erris::Result<T>`.
- **`erris::Result<T, E>` needs a tracking `E`.** An error type that does not
  implement `TrackedError` is a compile error with a hint.

### Other error types

An error type of your own — say, an HTTP layer's typed error — takes part by
implementing `erris::tracked::TrackedError`, whose one method records the hop of
a `?`, and by being a `std::error::Error`, which a `?` on its results needs
(see [A Report stays a Report](#a-report-stays-a-report)):

```rust
use erris::tracked::TrackedError;

#[derive(Debug)]
struct ApiError { /* code, message, cause, hops */ }

impl std::fmt::Display for ApiError { /* the message */ }

impl std::error::Error for ApiError {}

impl TrackedError for ApiError {
    #[track_caller]
    fn track_hop(self) -> Self {
        self.track() // record `Location::caller()`, the `?` site
    }
}
```

Its functions then return `erris::Result<T, ApiError>` and use the same
prelude `Ok`/`Err` as the rest of the code. With the `axum` feature, a
`TrackedResult` whose value and error are both axum responses is a response
too, so a handler returns it directly:

```rust
async fn handler() -> erris::Result<Json<User>, ApiError> {
    let user = load_user().await?; // an `ApiError` passed on, located here
    Ok(Json(user))
}
```

### A Report stays a Report

What a `?` between two `erris::Result`s does depends on the error it passes on:

| The operand's error | Goes into a function returning | How |
|---------------------|--------------------------------|-----|
| a `Report` | `erris::Result<T>` only | unchanged; the hop is recorded at the `?` |
| a `&Report` or `&mut Report` (from `as_ref()` / `as_mut()`) | a result over the same borrow only | unchanged; a borrow records no hop |
| a typed error `A` that is a `std::error::Error` | `erris::Result<T, B>` for any `B: From<A>`: `A` itself, another typed error, a `Report` | through `From`; the hop is recorded at the `?`, on the converted error |
| a typed error that is not a `std::error::Error` | nothing, not even a std `Result`: its results take no `?` and are not `Try`, so no `try_fold`, `try_for_each`, `try_collect` or `try` blocks either (`collect`, `Sum`, `.into_std()` and the other inherent methods still work) | — |

A std `Result` follows std's rules on either side of a `?`: a `?` on one, or
one inside a function returning one, converts through `From` as std's `?`
does. That is how a report leaves erris where a foreign trait dictates the
signature: as itself, or as a `Box<dyn std::error::Error + Send + Sync>`.
erris writes no `From<Report>` into a typed error; one a crate writes would
apply there, and only there.

Code generic over the error type bounds it by `E: erris::tracked::PassOn<E>`,
the one bound a `Report` and a typed std error both meet, and adds
`E: PassOn<F>` for a `?` into `erris::Result<_, F>`. Where the bound is
missing, rustc suggests `E: std::error::Error`, which shuts out a `Report`:

```rust
use erris::tracked::PassOn;

fn retry<T, E: PassOn<E>>(mut f: impl FnMut() -> erris::Result<T, E>) -> erris::Result<T, E> {
    if let Ok(t) = f() {
        return Ok(t);
    }
    let t = f()?;
    Ok(t)
}
```

Why:

- **Closures and async blocks infer their error.** If a report could become
  any type with a `From<Report>`, a closure or an async block whose error came
  from a report's `?` would have no single error type: `E0283`, and an
  `erris::Result::<_>::Ok(..)` at every such block. A report going only into a
  report names the type.
- **The code is decided where the failure happens.** A `From<Report> for
  ApiError` sees a bare report after the fact and can only guess its code
  (`internal_error`, most likely); every `?` on an `erris::Result<T>` in a
  handler would take that guess silently. Without that path, the step that
  knows what failed names the code and keeps the report as the typed error's
  source: a report is the container a typed error carries, never the other
  way round.
- **Why `std::error::Error`.** It is what tells a typed error's `?` apart from
  a report's: `Report` cannot be a std error (its `From<T: Error>` would clash
  with the reflexive `From`), so the two conversions never overlap. A tracked
  error is logged and reported, so `Debug`, `Display` and `source` are expected
  of it anyway.

A library on `erris::Result<T>`: closures and async blocks end in a plain
`Ok(..)`:

```rust
fn load(name: &str) -> erris::Result<u32> { /* … */ }

let total = |names: &[&str]| {
    let mut sum = 0;
    for name in names {
        sum += load(name)?;
    }
    Ok(sum)
};

let task = async {
    load("config")?;
    Ok(())
};
```

Per-area typed errors, both std errors, convert where their author declares it,
and become a report like any std error:

```rust
impl From<AccessFailure> for FolderFailure { /* map the code */ }

fn make_folder() -> erris::Result<(), FolderFailure> {
    require_write()?; // an `erris::Result<(), AccessFailure>`, converted here
    Ok(())
}

fn sync() -> erris::Result<()> {
    make_folder()?; // `FolderFailure` into a `Report`
    Ok(())
}
```

A typed error made from a report is made at the step that failed: a
constructor that picks the code and keeps the report as its source, through
`map_err`, or the extension your error type's crate provides (treat:
`wrap_api_code`):

```rust
async fn handler(id: UserId) -> erris::Result<Json<User>, ApiError> {
    let user = load_user(id) // an `erris::Result<User>`
        .await
        .map_err(|report| ApiError::unavailable("user store", report))?;
    Ok(Json(user))
}
```

A tracked error type that is not a std error gains `?` with two impls:

```rust
impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for ApiError {} // with `source` if it carries a cause
```

What it changes, by the code you have:

| Your code | What changes |
|-----------|--------------|
| `erris::Result<T>` only | nothing; an `erris::Result::<_>::Ok(..)` added to a closure or an async block can go |
| typed errors that are std errors, converting through `From` | nothing |
| a tracked error type that is not a std error | `Display` and `impl std::error::Error`, once per type |
| a `?` in code generic over the error type (`E: TrackedError`) | the bound becomes `E: PassOn<E>` |
| a `?` on an `erris::Result<T>` that turned the report into a typed error through `From<Report>` | a compile error at that `?`, the place the code was being guessed: name it there |
| a `?` on `as_mut()`'s `TrackedResult<_, &mut E>` of a typed error | no `?`: std makes `&E` a std error, not `&mut E`; take the error out, or `as_ref()` over a std error. A borrowed `Report`, `&` or `&mut`, keeps its `?` |

The cost is a breaking change: a tracked error type that is not a std error
loses `?`, even into its own type, and the `try_*` adaptors, until it gets the
two impls; code generic over the error type states `E: PassOn<E>`.

### Enabling `tracked` in an application

1. Pin a nightly toolchain (`rust-toolchain.toml`) and enable the feature on the
   application crate only: `erris = { version = "4", features = ["tracked"] }`.
   Crates that ship erris-based traits may need their own `tracked` feature
   forwarding to `erris/tracked`.
2. Glob `use erris::prelude::*;` in every module that returns `erris::Result`.
3. Drop `.track()` before `?` in the application's own code — with `tracked` it
   adds nothing there:
   `perl -pi -e 's/\.track\(\)\?/?/g' $(git ls-files 'path/to/app/*.rs')`.
   Keep it where a result is handed on without `?` (a tail call, a `return`),
   and in code that also builds without `tracked`, such as a library, where it
   is what locates the hop.
4. Fix what the compiler reports:

| Error | Cause | Fix |
|-------|-------|-----|
| `E0308` expected `Result`, found `TrackedResult` (or back) inside a derive's expansion | a derive emits bare `Ok`/`Err` (`strum::EnumString`, `enum_dispatch`, …) in a module that globs the prelude | move the type to a module without the glob and re-export it |
| `E0308` in a `fmt::Display`, `FromStr`, serde or framework impl | std result in a module that globs the prelude | `std::result::Result::Ok(..)` / `Err(..)` |
| `E0599` no method `transpose` on `Option<TrackedResult<_>>` | the glob is missing | `use erris::prelude::*;` (brings `OptionTranspose`) |
| a std API wants `Result` (`try_join_all`, diesel `transaction`, `OnceCell::get_or_try_init`) | it is bounded on std `Result` | `.into_std()` |
| `erris::Result<T, E>` does not compile | `E` does not implement `TrackedError` | implement it, or `std::result::Result<T, E>` |
| `E0277` the trait bound `X: std::error::Error` is not satisfied, on a `?` | `X` is a tracked error that is not a std error | `Display` and `impl std::error::Error for X {}` |
| `E0277` the trait bound `E: std::error::Error` is not satisfied, on a `?` in code generic over `E` (required for `E` to implement `PassOn<E>`) | `E: TrackedError` alone does not say the error can pass on | `E: PassOn<E>`, not the `std::error::Error` rustc suggests, which shuts out a `Report` |
| `E0277` the trait bound `&mut X: std::error::Error` is not satisfied (implemented for `&X`, but not for `&mut X`), on a `?` | the result came from `as_mut()` over a typed error: `&mut E` is no std error | take the error out (`res?` on the owned result), or `as_ref()` over a std error |
| `E0277` `?` couldn't convert the error: `erris::Report: std::error::Error` is not satisfied | a `?` on an `erris::Result<T>` in a function returning a typed error: a report goes only into a report | name the error at that step: a constructor that keeps the report as its source, through `map_err`, or the extension your error type's crate provides (treat: `wrap_api_code`) |
| `E0283` type annotations needed on the `Ok(..)` of a closure or an async block | its error type has no hint but a `?` on a typed error, which any type with a `From` impl would fit | a return type on the closure, or `erris::Result::<_, B>::Ok(..)` |
| `E0283` type annotations needed on `Err(x.into())?` | the residual's error type is not taken from the function's return type: any type the return type has a `From` for would fit | `Err(B::from(x))?`, or `return Err(x.into())` |
| `E0283` type annotations needed on `make()?`, where `make` is generic over its error type | the same: `make`'s error type is not taken from the caller's return type | a turbofish: `make::<B>()?` |

### Libraries

A library never enables `tracked`, but an application may turn it on for the
whole build, so a library that returns `erris::Result` compiles in both modes.
Write it the way the table above describes — the prelude glob, `erris::Result<T>`,
spelled-out std results, `into_std()` at std boundaries — and check both modes in
CI:

```sh
cargo check --all-targets
cargo +nightly check --all-targets --features erris/tracked
```

## Features

- `spantrace` _(default)_ — capture a `tracing` span trace per report link.
- `to_json` (implies `spantrace`) — `Report::to_json` plus the `tracing_fields`
  span-field layer.
- `backtrace` — capture a `std::backtrace::Backtrace`.
- `serde_json_value` (implies `to_json`) — inject a pre-serialised
  `serde_json::Value` into span fields via `JsonVisitor::record_json`.
- `keep-duplicate-location` — keep consecutive locations that differ only by
  column; by default they collapse into one entry per file and line.
- `tracked` _(nightly only)_ — `erris::Result` becomes `TrackedResult`, whose `?`
  records a location on every hop, and the prelude's `Ok`/`Err` become its
  variants. See [Tracked results](#tracked-results-nightly).
- `axum` (with `tracked`) — an axum handler can return a `TrackedResult` whose
  value and error are both responses. See [Other error types](#other-error-types).

Minimum supported Rust version: 1.86; `tracked` needs a nightly toolchain.

Full API documentation: [docs.rs/erris](https://docs.rs/erris).

## Upgrading from 3.4 to 4.0

All of these concern `tracked`; see
[A Report stays a Report](#a-report-stays-a-report) for the rules and their
reasons.

- **A `?` on a `TrackedResult` needs a `Report` or a std error.** A tracked
  error type that is not a `std::error::Error` loses `?`, even into its own
  type, and the `try_*` adaptors: give it `Display` and
  `impl std::error::Error for X {}`.
- **Code generic over the error type bounds it by `E: PassOn<E>`.** A `?` on
  an `erris::Result<T, E>` with only `E: TrackedError` in scope no longer
  compiles; `erris::tracked::PassOn<E>` is the one bound a `Report` and a
  typed std error both meet, plus `E: PassOn<F>` for a `?` into
  `erris::Result<_, F>`.
- **`?` converts between typed errors through `From`.** A `?` on an
  `erris::Result<T, A>`, `A` a std error, compiles in a function returning
  `erris::Result<U, B>` wherever `B: From<A>`, and records one hop at the `?`.
  A typed std error into a `Report` behaves as in 3.4.0.
- **A `?` on an `erris::Result<T>` never makes a typed error of the report.**
  3.4.2 converted it where the type implemented `From<Report>`; that `?` is now
  a compile error: name the error at that step, with a constructor that keeps
  the report as its source, through `map_err`, or the extension your error
  type's crate provides (treat: `wrap_api_code`). A std `Result` keeps std's
  rules, so a `From<Report>` you keep still applies to a `?` on one or inside
  a function returning one; drop it, and name the code at the failing step.
- **A closure or an async block over a `Report` infers it again.** The
  `erris::Result::<_>::Ok(..)` annotations added for 3.4.2 can go.
- **The error type of a `?`'s operand is not taken from the function's return
  type** where any type the return type has a `From` for would fit; there the
  `?` is `E0283`:
  - a closure or an async block whose error comes from a typed error's `?`:
    give it a return type, or write `erris::Result::<_, B>::Ok(..)`;
  - `Err(x.into())?` in a function returning `erris::Result<T, B>`: write
    `Err(B::from(x))?`, or `return Err(x.into())`;
  - `make()?`, where `make` is generic over its error type
    (`fn make<E: TrackedError + From<Code>>() -> erris::Result<(), E>`): write
    `make::<B>()?`.
- **No `?` on `TrackedResult<_, &mut E>` of a typed error** (from `as_mut`):
  take the error out, or use `as_ref()` over a std error, whose `&E` passes a
  `?`. A borrowed `Report`, `&Report` or `&mut Report`, keeps its `?` into a
  result over the same borrow.

## Upgrading from 3.3

- **`ok_or_report` and `wrap_report` take a `ReportMessage`** instead of
  `impl Into<Cow<'static, str>>`. A `&'static str`, a `String` and a `Cow` work
  as before; a type of your own that converts into `Cow` needs
  `Cow::from(value)`. New: `format_args!(..)`, see
  [Messages with arguments](#messages-with-arguments).

## Upgrading from 3.0

- **The prelude always exports `Ok`/`Err`** — std's without `tracked`, so
  nothing changes there — and no longer exports `Result`: write
  `erris::Result<T>`, and a bare `Result<T, E>` in a module that globs the
  prelude is std's.
- **`TrackedResult::track` is no longer deprecated.** It is the way to record a
  hop handed on without `?`.
- **`TrackedResult::map_err` works like std's**: it returns a std
  `Result<T, F>` with the closure's error type, so mapping into a foreign
  error reads the same in both modes. A `?` on it still records the hop; to add
  context and stay tracked, use `wrap_report`.
- **New:** `OptionTranspose` (`.transpose()` on `Option<TrackedResult>`) and
  `IntoStd` (`.into_std()` on a std `Result<T, Report>`, `&Report` or
  `&mut Report`), both in the prelude.

## Upgrading from 2.x

- **`be::matches!` matches by value**, like `std::matches!`. Drop the `*` on
  `Copy` bindings in guards (`Some(n) if *n > 2` becomes `Some(n) if n > 2`) and
  on `&str` values (`be::matches!(*cmd, "a")` becomes `be::matches!(cmd, "a")`).
  Where the pattern binds part of a value that has to stay in place, pass a
  reference: `be::matches!(&state, Some(s) if s.is_empty())`.
- **`be::ok!` adds no link for a `Report` error.** The error is now the cause as
  is, as with `wrap_report`, so its chain is one link shorter than in 2.x.
- **Features, as since 2.2.0:** `to_json` is not a default — enable it if you
  call `Report::to_json`; `valuable` is gone.

## License

Licensed under either of [Apache-2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT) at
your option.

[`eyre`]: https://docs.rs/eyre
