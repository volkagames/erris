//! Without `tracked` the prelude's `Ok`/`Err` are std's own, and the short
//! names `StdOk`/`StdErr` are std's variants under two more names, so source
//! reading them compiles with and without the feature.
#![cfg(not(feature = "tracked"))]

use erris::prelude::*;

#[test]
fn does_not_substitute_result() {
    let std: Result<u32, Report> = Ok(1);
    assert_eq!(std.ok(), Some(1));
}

#[test]
fn std_variants_come_under_short_names() {
    let ok: Result<u32, Report> = StdOk(1);
    assert_eq!(ok.ok(), Some(1));

    let failed: Result<u32, Report> = StdErr(erris::report!("boom"));
    assert_eq!(failed.err().expect("an error").to_string(), "boom");
}
