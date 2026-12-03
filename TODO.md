# TODO

Decided work not yet built.

| What | Why | Done when |
|---|---|---|
| One span lookup per report link under `spantrace` | Each link asks the dispatcher for the current span three times: `SpanTrace::capture()`, `span_id`, and the held `span`. Taking the span once, building the trace with `SpanTrace::new(span.clone())` and reading `span_id()` off the held span halves a report's cost under `spantrace` (about 155 → 75 ns a link in a release build, `Registry` subscriber). | `new_track!` reads the current span once; `ReportTrack` has no `span_id` field. |
| `span_id()` from the held span | `span_id` records the span current where a link was added and does not hold it open, so by the time `to_json` reads the registry that id may be closed and reused, and its chain is a stranger's. It also disagrees with `span()` and the span trace, which take the cause's span on a link put on top. Changes what `to_json` shows for a wrapped link: the cause's span chain, not the wrapping site's. | `span_id()` is `self.span().id()`; a `to_json` test wraps a report in another span and reads the cause's chain; a CHANGELOG line names the change. |
