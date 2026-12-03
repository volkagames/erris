//! `erris::error!` and its siblings: a failure's log line written inside the span the report was
//! raised in, at the macro's level, with the caller's target, however late it is written.
#![cfg(feature = "span")]

use erris::Report;
use std::io::Write;
use std::sync::{Arc, Mutex};

/// A writer the formatting layer writes into, read back by the test.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Captured {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Every level on, the target printed, so a line shows its level, its span and its target.
fn subscriber(out: &Captured) -> impl tracing::Subscriber + Send + Sync + use<> {
    let out = out.clone();
    tracing_subscriber::fmt()
        .with_ansi(false)
        .without_time()
        .with_max_level(tracing::Level::TRACE)
        .with_target(true)
        .with_writer(move || out.clone())
        .finish()
}

/// A report raised in a span that closed before the line is written: the line carries that span and
/// its field, the report as `error`, the caller's own field and message, and the caller's target.
/// Mutations: the macro not entering the report's span (no `deleting{..}`); `error` left out; the
/// event expanded inside erris (target `erris`).
#[test]
fn a_line_written_late_carries_the_span_the_report_was_raised_in() {
    let out = Captured::default();
    tracing::subscriber::with_default(subscriber(&out), || {
        let raised: Report = {
            let span = tracing::info_span!("deleting", key = "docs/a.txt");
            span.in_scope(|| erris::report!("the disk is gone"))
        };
        let other = tracing::info_span!("elsewhere");
        other.in_scope(|| erris::warn!(raised, attempt = 2, "deleting failed"));
    });
    let text = out.text();
    assert!(
        text.contains("deleting{key=\"docs/a.txt\"}"),
        "the raising span: {text}"
    );
    assert!(
        !text.contains("elsewhere"),
        "not the span current where it was written: {text}"
    );
    assert!(
        text.contains("error=the disk is gone"),
        "the report as `error`: {text}"
    );
    assert!(
        text.contains("attempt=2") && text.contains("deleting failed"),
        "the caller's fields and words: {text}"
    );
    assert!(text.contains("test_event:"), "the caller's target: {text}");
}

/// Each macro writes at its own level. Mutation: a macro wired to another level.
#[test]
fn each_macro_writes_at_its_level() {
    let out = Captured::default();
    tracing::subscriber::with_default(subscriber(&out), || {
        let raised = erris::report!("failed");
        erris::error!(raised, "at error");
        erris::warn!(raised, "at warn");
        erris::info!(raised, "at info");
        erris::debug!(raised, "at debug");
        erris::trace!(raised, "at trace");
    });
    let text = out.text();
    for (level, words) in [
        ("ERROR", "at error"),
        ("WARN", "at warn"),
        ("INFO", "at info"),
        ("DEBUG", "at debug"),
        ("TRACE", "at trace"),
    ] {
        let line = text
            .lines()
            .find(|line| line.contains(words))
            .unwrap_or_default();
        assert!(
            line.trim_start().starts_with(level),
            "{words} at {level}: {text}"
        );
    }
}

/// Written inside the very span the report was raised in, the line names that span once: the doc's
/// claim that entering a span already current changes nothing, which `tracing` holds and this pins.
#[test]
fn a_line_written_inside_its_own_span_names_it_once() {
    let out = Captured::default();
    tracing::subscriber::with_default(subscriber(&out), || {
        let span = tracing::info_span!("reading", key = "docs/b.txt");
        span.in_scope(|| {
            let raised = erris::report!("short read");
            erris::error!(raised, "reading failed");
        });
    });
    let text = out.text();
    assert_eq!(text.matches("reading{").count(), 1, "{text}");
}

/// The shape callers write: the error as `inspect_err` lends it (`&Report`, the macro then holding
/// `&&Report`), with nothing after it, written inside the raising span. Mutations: the arm without
/// fields or message removed (no longer compiles); the span not entered for a borrowed report.
#[test]
fn a_borrowed_report_alone_is_logged_in_its_span() {
    let out = Captured::default();
    tracing::subscriber::with_default(subscriber(&out), || {
        let failed: Result<(), Report> = {
            let span = tracing::info_span!("sending", target_id = 7);
            span.in_scope(|| Err(erris::report!("no route")))
        };
        let _ = failed.as_ref().inspect_err(|err| erris::warn!(err));
    });
    let text = out.text();
    assert!(
        text.contains("sending{target_id=7}") && text.contains("error=no route"),
        "{text}"
    );
}
