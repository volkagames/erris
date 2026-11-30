//! `?` between two tracked error types: a residual converts into the function's
//! error type through the `From` impl its author declared, and the `?` records
//! one hop, on the converted error, at its own line. The residual's error is a
//! std error, which a `?` between tracked error types requires.
#![cfg(feature = "tracked")]

use erris::prelude::*;
use erris::tracked::{Result, TrackedError};
use std::panic::Location;
use std::result::Result as StdResult;

/// A tracked std error that records every hop, starting with the line it was
/// raised on, and the error types it came through.
macro_rules! tracked_error {
    ($name:ident) => {
        #[derive(Debug)]
        struct $name {
            message: &'static str,
            lines: Vec<u32>,
            through: Vec<&'static str>,
        }

        impl $name {
            // Not every error type is raised directly; some only arrive by `From`.
            #[allow(dead_code)]
            #[track_caller]
            fn new(message: &'static str) -> Self {
                $name {
                    message,
                    lines: vec![Location::caller().line()],
                    through: vec![stringify!($name)],
                }
            }
        }

        impl TrackedError for $name {
            #[track_caller]
            fn track_hop(mut self) -> Self {
                self.lines.push(Location::caller().line());
                self
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.message)
            }
        }

        impl std::error::Error for $name {}
    };
}

tracked_error!(AccessError);
tracked_error!(FolderError);
tracked_error!(EdgeError);

/// The user's conversion keeps the message and the hops recorded so far; it
/// records no hop of its own, so the one hop at the `?` comes from the `?`.
impl From<AccessError> for FolderError {
    fn from(e: AccessError) -> Self {
        let mut through = e.through;
        through.push("FolderError");
        FolderError {
            message: e.message,
            lines: e.lines,
            through,
        }
    }
}

impl From<FolderError> for EdgeError {
    fn from(e: FolderError) -> Self {
        let mut through = e.through;
        through.push("EdgeError");
        EdgeError {
            message: e.message,
            lines: e.lines,
            through,
        }
    }
}

const ACCESS_LEAF: u32 = line!() + 2;
fn require_write() -> Result<(), AccessError> {
    Err(AccessError::new("forbidden"))
}

const FOLDER_HOP: u32 = line!() + 2;
fn make_folder() -> Result<u32, FolderError> {
    require_write()?;
    Ok(1)
}

#[test]
fn question_mark_converts_into_another_tracked_error() {
    let e = make_folder().unwrap_err();
    assert_eq!(e.message, "forbidden");
    assert_eq!(e.through, ["AccessError", "FolderError"]);
    // Raised at the leaf, then exactly one hop, at the `?`.
    assert_eq!(e.lines, [ACCESS_LEAF, FOLDER_HOP]);
}

#[test]
fn a_chain_of_conversions_records_each_hop_in_order() {
    const EDGE_HOP: u32 = line!() + 2;
    fn handler() -> Result<u32, EdgeError> {
        let n = make_folder()?;
        Ok(n)
    }

    let e = handler().unwrap_err();
    assert_eq!(e.message, "forbidden");
    assert_eq!(e.through, ["AccessError", "FolderError", "EdgeError"]);
    assert_eq!(e.lines, [ACCESS_LEAF, FOLDER_HOP, EDGE_HOP]);
}

#[test]
fn success_passes_through_a_conversion() {
    fn allowed() -> Result<u32, AccessError> {
        Ok(7)
    }
    fn make() -> Result<u32, FolderError> {
        let n = allowed()?;
        Ok(n + 1)
    }

    assert_eq!(make().ok(), Some(8));
}

#[test]
fn the_same_error_type_passes_through_unchanged() {
    const HOP: u32 = line!() + 2;
    fn again() -> Result<u32, FolderError> {
        let n = make_folder()?;
        Ok(n)
    }

    let e = again().unwrap_err();
    assert_eq!(e.through, ["AccessError", "FolderError"]);
    assert_eq!(e.lines, [ACCESS_LEAF, FOLDER_HOP, HOP]);
}

/// A tracked error that records no hop: only the error it is converted into
/// can record the hop of a `?`.
#[derive(Debug)]
struct Silent {
    line: u32,
}

impl TrackedError for Silent {
    fn track_hop(self) -> Self {
        self
    }
}

impl std::fmt::Display for Silent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("silent")
    }
}

impl std::error::Error for Silent {}

impl From<Silent> for FolderError {
    fn from(e: Silent) -> Self {
        FolderError {
            message: "silent",
            lines: vec![e.line],
            through: vec!["Silent", "FolderError"],
        }
    }
}

#[test]
fn the_hop_is_recorded_after_the_conversion() {
    const RAISED: u32 = line!() + 2;
    fn silent() -> Result<u32, Silent> {
        Err(Silent { line: line!() })
    }
    const HOP: u32 = line!() + 2;
    fn hop() -> Result<u32, FolderError> {
        let n = silent()?;
        Ok(n)
    }

    let e = hop().unwrap_err();
    assert_eq!(e.through, ["Silent", "FolderError"]);
    // Recorded on the source, the hop would be lost to the silent `track_hop`.
    assert_eq!(e.lines, [RAISED, HOP]);
}

/// A tracked error that is a std error becomes a `Report` at the `?`, located
/// there once, as any std error does.
#[derive(Debug)]
struct StdTracked(&'static str);

impl TrackedError for StdTracked {
    fn track_hop(self) -> Self {
        self
    }
}

impl std::fmt::Display for StdTracked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for StdTracked {}

#[test]
fn a_std_error_of_its_own_still_becomes_a_report() {
    fn leaf() -> Result<u32, StdTracked> {
        Err(StdTracked("not_found"))
    }
    const HOP: u32 = line!() + 2;
    fn lib() -> Result<u32> {
        let n = leaf()?;
        Ok(n)
    }

    let report = lib().unwrap_err();
    assert_eq!(report.to_string(), "not_found");
    let lines: Vec<u32> = report
        .chain()
        .filter_map(|link| link.location())
        .map(|location| location.line())
        .collect();
    assert_eq!(lines, [HOP]);
}

impl From<std::num::ParseIntError> for FolderError {
    #[track_caller]
    fn from(_: std::num::ParseIntError) -> Self {
        FolderError::new("invalid_argument")
    }
}

#[test]
fn std_residuals_cross_in_both_directions_unchanged() {
    // A std `Result` into a tracked one: `From`, then the hop.
    const PARSE: u32 = line!() + 2;
    fn parse(s: &str) -> Result<u32, FolderError> {
        let n: u32 = s.parse()?;
        Ok(n)
    }
    assert_eq!(parse("x").unwrap_err().lines, [PARSE, PARSE]);

    // A tracked residual into a std `Result`: the hop, then `From`.
    const BOUNDARY: u32 = line!() + 2;
    fn boundary() -> StdResult<u32, EdgeError> {
        let n = make_folder()?;
        StdResult::Ok(n)
    }
    let e = boundary().unwrap_err();
    assert_eq!(e.through, ["AccessError", "FolderError", "EdgeError"]);
    assert_eq!(e.lines, [ACCESS_LEAF, FOLDER_HOP, BOUNDARY]);
}

/// The shape graphql-rpcgen generates over treat's `ApiError<C>`: an error
/// generic over its code that records the raise site and each hop, and a
/// failure newtype per error group, `From` one group into another that
/// includes it, mapping the code and keeping everything else.
mod groups {
    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum AccessCode {
        Forbidden,
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum FolderCode {
        Forbidden,
        NameTaken,
    }

    impl From<AccessCode> for FolderCode {
        fn from(code: AccessCode) -> Self {
            match code {
                AccessCode::Forbidden => Self::Forbidden,
            }
        }
    }

    /// Like treat's `ApiError<C>`.
    #[derive(Debug)]
    struct ApiError<C> {
        code: C,
        message: &'static str,
        location: &'static Location<'static>,
        hops: Vec<&'static Location<'static>>,
    }

    impl<C> ApiError<C> {
        #[track_caller]
        fn new(code: C, message: &'static str) -> Self {
            ApiError {
                code,
                message,
                location: Location::caller(),
                hops: Vec::new(),
            }
        }

        fn map_code<D>(self, f: impl FnOnce(C) -> D) -> ApiError<D> {
            ApiError {
                code: f(self.code),
                message: self.message,
                location: self.location,
                hops: self.hops,
            }
        }
    }

    impl<C> std::fmt::Display for ApiError<C> {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.message)
        }
    }

    /// As treat's: a `?` on the line the error was raised on, or already
    /// tracked on, adds no second frame.
    impl<C> TrackedError for ApiError<C> {
        #[track_caller]
        fn track_hop(mut self) -> Self {
            let here = Location::caller();
            let on_this_line =
                |top: &Location<'_>| top.file() == here.file() && top.line() == here.line();
            let raised_here = on_this_line(self.location);
            let tracked_here = self.hops.last().is_some_and(|hop| on_this_line(hop));
            if !raised_here && !tracked_here {
                self.hops.push(here);
            }
            self
        }
    }

    /// A failure is a std error, as treat's are, so a `?` converts it.
    #[derive(Debug)]
    struct AccessFailure(ApiError<AccessCode>);

    impl std::fmt::Display for AccessFailure {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            self.0.fmt(f)
        }
    }

    impl std::error::Error for AccessFailure {}

    impl TrackedError for AccessFailure {
        #[track_caller]
        fn track_hop(self) -> Self {
            Self(TrackedError::track_hop(self.0))
        }
    }

    #[derive(Debug)]
    struct FolderFailure(ApiError<FolderCode>);

    impl std::fmt::Display for FolderFailure {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            self.0.fmt(f)
        }
    }

    impl std::error::Error for FolderFailure {}

    impl TrackedError for FolderFailure {
        #[track_caller]
        fn track_hop(self) -> Self {
            Self(TrackedError::track_hop(self.0))
        }
    }

    impl From<AccessFailure> for FolderFailure {
        fn from(failure: AccessFailure) -> Self {
            Self(failure.0.map_code(FolderCode::from))
        }
    }

    #[track_caller]
    fn forbidden() -> AccessFailure {
        AccessFailure(ApiError::new(AccessCode::Forbidden, "no write access"))
    }

    const RAISED: u32 = line!() + 4;
    fn require_write(allowed: bool) -> Result<(), AccessFailure> {
        if !allowed {
            // Raised and passed on in one line: this `?` adds no hop.
            Err(forbidden())?
        }
        Ok(())
    }

    const STEP: u32 = line!() + 3;
    fn make_folder(allowed: bool, taken: bool) -> Result<&'static str, FolderFailure> {
        // A shared step of another group, with a plain `?`.
        require_write(allowed)?;
        if taken {
            return Err(FolderFailure(ApiError::new(
                FolderCode::NameTaken,
                "name taken",
            )));
        }
        Ok("made")
    }

    fn hop_lines<C>(error: &ApiError<C>) -> Vec<u32> {
        error.hops.iter().map(|hop| hop.line()).collect()
    }

    #[test]
    fn an_included_group_converts_with_its_code_mapped() {
        assert_eq!(make_folder(true, false).ok(), Some("made"));

        let FolderFailure(error) = make_folder(false, false).unwrap_err();
        assert_eq!(error.code, FolderCode::Forbidden);
        assert_eq!(error.message, "no write access");
        assert_eq!(error.location.line(), RAISED);
        // The `?` on the raise line adds nothing; the one in `make_folder` one hop.
        assert_eq!(hop_lines(&error), [STEP]);

        let FolderFailure(error) = make_folder(true, true).unwrap_err();
        assert_eq!(error.code, FolderCode::NameTaken);
    }

    #[test]
    fn a_failure_reaches_an_edge_over_the_whole_api_error() {
        /// The flat code set an operation's edge answers with.
        #[derive(Debug, PartialEq)]
        enum ErrorCode {
            Forbidden,
            NameTaken,
        }

        impl From<FolderFailure> for ApiError<ErrorCode> {
            fn from(failure: FolderFailure) -> Self {
                failure.0.map_code(|code| match code {
                    FolderCode::Forbidden => ErrorCode::Forbidden,
                    FolderCode::NameTaken => ErrorCode::NameTaken,
                })
            }
        }

        // The target of a conversion need not be a std error, only its source.
        const EDGE: u32 = line!() + 2;
        fn edge() -> Result<&'static str, ApiError<ErrorCode>> {
            let made = make_folder(false, false)?;
            Ok(made)
        }

        let error = edge().unwrap_err();
        assert_eq!(error.code, ErrorCode::Forbidden);
        assert_eq!(error.location.line(), RAISED);
        assert_eq!(hop_lines(&error), [STEP, EDGE]);
    }
}

/// Code generic over the error type: `E: PassOn<E>` gives a `?` into its own
/// type, for a `Report` and a typed std error alike, with the hop recorded.
mod generic {
    use super::*;
    use erris::tracked::PassOn;

    const PASS_HOP: u32 = line!() + 2;
    fn pass_on<T, E: PassOn<E>>(r: Result<T, E>) -> Result<T, E> {
        let t = r?;
        Ok(t)
    }

    #[test]
    fn a_report_passes_through_generic_code() {
        let report = pass_on::<u32, Report>(Err(erris::report!("gone"))).unwrap_err();
        let lines: Vec<u32> = report
            .chain()
            .filter_map(|link| link.location())
            .map(|location| location.line())
            .collect();
        assert!(lines.contains(&PASS_HOP), "{lines:?}");
    }

    #[test]
    fn a_typed_error_passes_through_generic_code() {
        let e = pass_on(require_write()).unwrap_err();
        assert_eq!(e.lines, [ACCESS_LEAF, PASS_HOP]);
        assert_eq!(pass_on(Result::<u32, AccessError>::Ok(3)).ok(), Some(3));
    }

    const INTO_HOP: u32 = line!() + 2;
    fn into<T, E: PassOn<E> + PassOn<F>, F: TrackedError>(r: Result<T, E>) -> Result<T, F> {
        let t = r?;
        Ok(t)
    }

    #[test]
    fn generic_code_converts_where_it_states_the_target() {
        let e: FolderError = into(require_write()).unwrap_err();
        assert_eq!(e.through, ["AccessError", "FolderError"]);
        assert_eq!(e.lines, [ACCESS_LEAF, INTO_HOP]);

        let report: Report = into(require_write()).unwrap_err();
        assert_eq!(report.to_string(), "forbidden");
    }
}
