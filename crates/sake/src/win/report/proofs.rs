//! 結果の伝え方の証明 ([`Report`])。

use super::{HFILE_ERROR, Report};
use crate::guest::Va;

/// 真偽の形は転送量に依らず 1 と 0、転送量の形は転送量と -1 で、済んだ転送は 4 GiB - 1 バイトでない限り失敗と見分けられる。
#[kani::proof]
#[kani::unwind(1)]
fn report_values() {
    let done: u32 = kani::any();
    for_flag(Report::Flag, done);
    for_flag(Report::Counted(Va::new(kani::any())), done);
    assert_eq!(Report::Returned.finished(done), done);
    assert_eq!(Report::Returned.failed(), HFILE_ERROR);
    assert_eq!(Report::Returned.finished(done) == Report::Returned.failed(), done == u32::MAX);
}

/// 真偽を返す形 `report` の値。
///
/// # 契約
/// - 後: 済めば 1、失敗は 0
fn for_flag(report: Report, done: u32) {
    assert_eq!(report.finished(done), 1);
    assert_eq!(report.failed(), 0);
}
