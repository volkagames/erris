//! `Report::span`: the span a report was raised in, held open after the code
//! that entered it returned, so a logger that writes the failure later enters
//! it and the line carries that span's fields.
#![cfg(feature = "span")]

use erris::{Report, WrapReport, report};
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

fn subscriber(out: &Captured) -> impl tracing::Subscriber + Send + Sync + use<> {
    let out = out.clone();
    tracing_subscriber::fmt()
        .with_ansi(false)
        .without_time()
        .with_writer(move || out.clone())
        .finish()
}

/// Raised inside a span whose handle is dropped before the failure is logged:
/// the report still holds the span, and a line written inside it names the
/// span and its field. Without the held span the line carries no `deleting`.
#[test]
fn a_failure_logged_later_carries_the_span_it_was_raised_in() {
    let out = Captured::default();
    tracing::subscriber::with_default(subscriber(&out), || {
        let raised: Report = {
            let span = tracing::info_span!("deleting", key = "docs/a.txt");
            span.in_scope(|| report!("the storage refused"))
        };
        assert!(
            tracing::Span::current().is_none(),
            "the raising span is no longer entered"
        );

        raised.span().in_scope(|| tracing::warn!("failed"));
    });
    let text = out.text();
    assert!(text.contains("deleting{key=\"docs/a.txt\"}"), "{text}");
}

/// A link put on top outside the span keeps the span its cause was raised in,
/// not the one current where the context was added.
#[test]
fn a_link_on_top_keeps_the_span_of_its_cause() {
    let out = Captured::default();
    tracing::subscriber::with_default(subscriber(&out), || {
        let raising = tracing::info_span!("raising");
        let failed: Result<(), std::io::Error> = Err(std::io::Error::other("disk"));
        let raised = raising.in_scope(|| failed.wrap_report("reading the file").unwrap_err());

        let wrapping = tracing::info_span!("wrapping");
        let wrapped = wrapping.in_scope(|| {
            Err::<(), Report>(raised)
                .wrap_report("answering")
                .unwrap_err()
        });

        assert_eq!(wrapped.span().id(), raising.id());
    });
}

/// A hop recorded by `track` (every `?` under `tracked`) and a report shared
/// through an `Arc` keep the span the report was raised in, not the span of the
/// caller that passed it on. Mutation: the `Report` or the `ArcReport` arm of
/// `ReportType::span` answering `None`.
#[test]
fn a_tracked_or_shared_report_keeps_its_span() {
    let out = Captured::default();
    tracing::subscriber::with_default(subscriber(&out), || {
        let raising = tracing::info_span!("raising");
        let raised = raising.in_scope(|| report!("disk"));
        let shared = raising.in_scope(|| Arc::new(report!("disk")));

        let passing = tracing::info_span!("passing");
        let tracked = passing.in_scope(|| raised.track());
        let unshared = passing.in_scope(|| Report::from_arc_report(shared));

        assert_eq!(tracked.span().id(), raising.id());
        assert_eq!(unshared.span().id(), raising.id());
    });
}

/// A report raised with no span entered holds none.
#[test]
fn a_report_raised_outside_any_span_holds_none() {
    let out = Captured::default();
    tracing::subscriber::with_default(subscriber(&out), || {
        let raised = report!("no span");
        assert!(raised.span().is_none());
    });
}
