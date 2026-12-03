//! Writing a failure's log line inside the span it was raised in.
//!
//! A report (and any error type with the same `span()`, such as treat's `ApiError`) holds the span
//! that was current where it was raised. The code that logs it often runs after that span closed: a
//! background task's tail, a loop's caller, an `inspect_err` at the edge. A plain
//! `tracing::warn!(error = ?err, ..)` there writes the line in whatever span is current, and the
//! fields of the span the failure came from (which key, which drive, which user) are lost.
//!
//! Each macro here enters the error's span, then writes one `tracing` event at its level with
//! `error = ?error` and the caller's own fields and message. The event is expanded at the call
//! site, so its target, file and line are the caller's: a log filter on the caller's module still
//! applies. Entering a span that is already current changes nothing, so the macros are safe where
//! the line is written inside the raising span too.
//!
//! The macros live at the crate root, not in the prelude, so `erris::warn!` never collides with
//! `tracing::warn!` in a module that globs `erris::prelude`. Call them by path.

/// The one expansion behind [`error!`], [`warn!`], [`info!`], [`debug!`] and [`trace!`].
#[doc(hidden)]
#[macro_export]
macro_rules! __event_in_span {
    ($level:expr, $error:expr $(,)?) => {{
        let error = &$error;
        error.span().in_scope(|| $crate::__tracing::event!($level, error = ?error))
    }};
    ($level:expr, $error:expr, $($rest:tt)+) => {{
        let error = &$error;
        error.span().in_scope(|| $crate::__tracing::event!($level, error = ?error, $($rest)+))
    }};
}

/// Logs `error` at `ERROR` inside the span it was raised in: `erris::error!(err, field = %value,
/// "what failed")`.
///
/// The event carries `error = ?err`, then the fields and message given, as `tracing::error!` takes
/// them; `error` is any value with a `span() -> &tracing::Span`, such as a
/// [`Report`](crate::Report). Do not name a field `error`. After the error come fields and a
/// message, or nothing; `tracing`'s `target:`, `parent:` and `name:` forms are not taken, since the
/// event's place is the caller's.
///
/// ```
/// let failed = erris::report!("the disk is gone");
/// erris::error!(failed, key = "docs/a.txt", "reading the file failed");
/// ```
#[macro_export]
macro_rules! error {
    ($($args:tt)+) => {
        $crate::__event_in_span!($crate::__tracing::Level::ERROR, $($args)+)
    };
}

/// Logs `error` at `WARN` inside the span it was raised in; see [`error!`].
#[macro_export]
macro_rules! warn {
    ($($args:tt)+) => {
        $crate::__event_in_span!($crate::__tracing::Level::WARN, $($args)+)
    };
}

/// Logs `error` at `INFO` inside the span it was raised in; see [`error!`].
#[macro_export]
macro_rules! info {
    ($($args:tt)+) => {
        $crate::__event_in_span!($crate::__tracing::Level::INFO, $($args)+)
    };
}

/// Logs `error` at `DEBUG` inside the span it was raised in; see [`error!`].
#[macro_export]
macro_rules! debug {
    ($($args:tt)+) => {
        $crate::__event_in_span!($crate::__tracing::Level::DEBUG, $($args)+)
    };
}

/// Logs `error` at `TRACE` inside the span it was raised in; see [`error!`].
#[macro_export]
macro_rules! trace {
    ($($args:tt)+) => {
        $crate::__event_in_span!($crate::__tracing::Level::TRACE, $($args)+)
    };
}
