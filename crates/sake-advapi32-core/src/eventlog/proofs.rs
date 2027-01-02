//! 報告の確かめの順。

use sake_winapi::error::WinError;

use super::Report;

#[kani::proof]
#[kani::unwind(1)]
fn report_checks_in_order() {
    let report = Report {
        open: kani::any(),
        missing_data: kani::any(),
        strings: kani::any(),
        size: kani::any(),
        kind: kani::any(),
        overflowing: kani::any(),
        too_large: kani::any(),
    };
    let known = matches!(report.kind, 0 | 1 | 2 | 4 | 8 | 16);
    let expected = if !report.open {
        Some(WinError::INVALID_HANDLE)
    } else if report.missing_data {
        Some(WinError::BAD_STUB_DATA)
    } else if report.strings > 256 || report.size > 61440 || report.overflowing {
        Some(WinError::INVALID_BOUND)
    } else if report.too_large {
        Some(WinError::INVALID_PARAMETER)
    } else if !known {
        Some(WinError::CRC)
    } else {
        None
    };
    assert_eq!(report.refusal(), expected);
}
