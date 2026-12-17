//! `erris` is an error-reporting library in the spirit of `anyhow` / `eyre`:
//! a single [`Report`] type that any error converts into, capturing the caller
//! location (and, with features, a span trace and backtrace) at each step.
//!
//! # Which method do I call?
//!
//! The verb depends on what you are holding.
//!
//! | You have… | To build a report | To add context |
//! |-----------|-------------------|----------------|
//! | a message / error value | [`report!`] | — |
//! | a [`Report`] | — | [`Report::with_message`], [`Report::with_report`], [`Report::with_err`] |
//! | a `Result<T, E>` | — | [`WrapReport::wrap_report`], [`TrackReport::track`], [`OkOrReport::ok_or_report`] |
//! | an `Option<T>` | — | [`OkOrReport::ok_or_report`] |
//! | a `Box<dyn Error>` result | — | [`WrapBoxReport::wrap_report`] |
//!
//! `with_*` operates on a `Report` you already hold; `wrap_report` / `track` /
//! `ok_or_report` operate on the `Result`/`Option` in the `?` position. Both
//! record a fresh location via `#[track_caller]`.
//!
//! # Messages with arguments
//!
//! Pass a message that interpolates values as `format_args!`, not `format!`:
//! `format_args!` only borrows its arguments, so the message is formatted on
//! the error path alone. [`OkOrReport::ok_or_report`] and
//! [`WrapReport::wrap_report`] take any [`ReportMessage`].
//!
//! ```
//! use erris::prelude::*;
//!
//! fn find<'a>(names: &[&'a str], code: &str) -> erris::Result<&'a str> {
//!     let name = names
//!         .iter()
//!         .find(|n| **n == code)
//!         .ok_or_report(format_args!("missing template `{code}`"))?;
//!     Ok(*name)
//! }
//!
//! let err = find(&["achieve"], "goal").unwrap_err();
//! assert_eq!(err.to_string(), "missing template `goal`");
//! ```
//!
//! The arguments are still evaluated up front. When they are expensive, or the
//! error is a report of its own, build it in [`OkOrReport::ok_or_report_with`]'s
//! closure.
//!
//! # Example
//!
//! ```
//! # #[cfg(feature = "tracked")] use std::result::Result::Err;
//! use erris::prelude::*;
//! use erris::report;
//!
//! fn load() -> erris::Result<()> {
//!     let value: Result<(), std::io::Error> = Err(std::io::Error::other("disk gone"));
//!     value.wrap_report("could not load config")?; // adds context + location
//!     Ok(())
//! }
//!
//! let err = load().unwrap_err();
//! assert_eq!(err.to_string(), "could not load config");
//! ```
//!
//! # Recovering a typed error
//!
//! [`unwrap_ref`](crate::ReportError::unwrap_ref) /
//! [`unwrap_recursive`](crate::ReportError::unwrap_recursive) (reached on a
//! `Report` through `Deref`) downcast back to a concrete error type anywhere in
//! the chain, including a boxed error's own `source()` chain.
//!
//! # Assertion macros
//!
//! [`be`] holds `?`-friendly checks — [`be::some!`](be::some), [`be::eq!`](be::eq),
//! [`be::in_range!`](be::in_range), … — that hand back a [`Result`] instead of panicking.
//!
//! # Features
//!
//! - `span`: hold the span each report was raised in ([`Report::span`]), so a logger that writes
//!   the failure later enters it and the line carries that span's fields; `erris::error!` …
//!   `erris::trace!` write that line. Needs no subscriber layer.
//! - `spantrace` (default, implies `span`): capture a `tracing` span trace per report link.
//! - `to_json` (implies `spantrace`): [`Report::to_json`] and the `tracing_fields` span-field
//!   layer.
//! - `backtrace`: capture a `std::backtrace::Backtrace`.
//! - `serde_json_value`: inject arbitrary `serde_json::Value` into layer fields via
//!   [`JsonVisitor::record_json`](tracing_fields::JsonVisitor::record_json).
//! - `keep-duplicate-location`: keep consecutive locations that differ only by column; by default
//!   they collapse into one entry per file and line.
//! - `tracked` (nightly only): [`Result`] becomes `TrackedResult`, whose `?` records a location on
//!   every hop, and the `Ok`/`Err` of [`prelude`] become its variants. Not additive: it changes the
//!   type for every crate in the build.
//! - `axum` (with `tracked`): a `TrackedResult` whose value and error are axum responses is one
//!   too, so a handler returns `erris::Result<T, ApiError>` for an error type implementing
//!   [`TrackedError`](tracked::TrackedError).
#![cfg_attr(
    any(feature = "tracked", docsrs),
    feature(try_trait_v2, try_trait_v2_residual)
)]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![warn(
    bad_style,
    dead_code,
    improper_ctypes,
    missing_debug_implementations,
    non_shorthand_field_patterns,
    overflowing_literals,
    path_statements,
    patterns_in_fns_without_body,
    unconditional_recursion,
    unreachable_pub,
    unused_allocation,
    unused_comparisons,
    unused_parens,
    unused,
    while_true
)]

pub mod be;
mod report;
mod report_debug;
mod report_into;
mod report_iterator;
#[doc(hidden)]
pub mod report_kind;
mod result_ext;

pub use report::*;
pub use report_debug::*;
pub use report_into::*;
pub use report_iterator::*;
pub use report_kind::*;
pub use result_ext::*;

#[cfg(feature = "to_json")]
mod report_to_json;

#[cfg(feature = "to_json")]
pub use report_to_json::*;

// docs.rs documents the module without the feature, so that `Result` below
// stays the std alias there.
#[cfg(any(feature = "tracked", docsrs))]
#[cfg_attr(docsrs, doc(cfg(feature = "tracked")))]
pub mod tracked;

#[cfg(any(feature = "tracked", docsrs))]
#[cfg_attr(docsrs, doc(cfg(feature = "tracked")))]
pub use tracked::TrackedResult;

#[cfg(not(feature = "tracked"))]
pub type Result<T, E = Report> = std::result::Result<T, E>;

// With `tracked` on, the crate's `Result` is the tracking one.
#[cfg(feature = "tracked")]
pub use tracked::TrackedResult as Result;

// The tracing_fields layer stores span fields as `serde_json::Map`, so it needs
// serde_json — which only the `to_json` feature pulls in. It is consumed solely
// by the JSON output path, so gate it on `to_json` (which implies `spantrace`).
#[cfg(feature = "to_json")]
pub mod tracing_fields;

// re export
#[cfg(feature = "backtrace")]
pub use std::backtrace::Backtrace;
// The `be` comparison macros record their operands in a span, and the logging
// macros write inside a report's span, so they need a path to `tracing` that
// resolves in the caller's crate.
#[cfg(feature = "span")]
#[doc(hidden)]
pub use tracing as __tracing;

/// Logging a failure inside the span it was raised in: [`error!`], [`warn!`], [`info!`],
/// [`debug!`], [`trace!`].
#[cfg(feature = "span")]
mod event;
#[cfg(feature = "spantrace")]
pub use tracing_error::SpanTrace;

pub mod prelude {
    // `Ok` and `Err` are always exported, so a module that globs the prelude
    // reads the same in both modes: std's variants by default, the tracking ones
    // with `tracked` (a glob import outranks the std prelude). `Result` is not:
    // a bare `Result<T, E>` keeps meaning std's, an erris result is spelled
    // `erris::Result<T>`. std's variants come under the short names
    // `StdOk`/`StdErr` too, in both modes: a module that builds both kinds
    // spells the std ones without a full path.
    // `.transpose()` on an `Option<TrackedResult>`, like std's on an
    // `Option<Result>`.
    #[cfg(feature = "tracked")]
    pub use crate::tracked::OptionTranspose;
    #[cfg(feature = "tracked")]
    pub use crate::tracked::{Err, Ok};
    pub use crate::{
        BoxIntoReport,
        IntoStd,
        OkOrReport,
        Report,
        TrackReport,
        WrapBoxReport,
        WrapReport,
    };
    #[cfg(not(feature = "tracked"))]
    pub use std::result::Result::{Err, Ok};
    pub use std::result::Result::{Err as StdErr, Ok as StdOk};
}

/// Build a [`Report`] from a message, a format string, an error value, or
/// another report.
///
/// - `report!()` — a transparent (message-less) report, useful as an anchor for a later
///   `with_message`.
/// - `report!("literal")` / `report!("x = {x}")` — a message report.
/// - `report!(value)` — dispatches on the value: a `Display`-able string, a `std::error::Error`, a
///   boxed `dyn Error`, an `Arc<Report>`, or a `Report`.
/// - `report!("{}", arg)` — a formatted message report.
///
/// The caller location is captured at the macro site.
///
/// ```
/// let e = erris::report!("bad value: {}", 42);
/// assert_eq!(e.to_string(), "bad value: 42");
/// ```
#[macro_export]
macro_rules! report {
    () => ({
        $crate::Report::new_transparent()
    });
    ($msg:literal $(,)?) => ({
        $crate::Report::from_format_args(::std::format_args!($msg))
    });
    ($err:expr $(,)?) => ({
        use $crate::report_kind::*;
        let error = match $err {
            error => (&error).report_kind().new_report(error),
        };
        error
    });
    ($fmt:expr, $($arg:tt)*) => {
        $crate::Report::from_message(::std::format!($fmt, $($arg)*))
    };
}
