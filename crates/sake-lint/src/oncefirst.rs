//! プロセスで最初の GetSystemMetrics の一度だけの準備 (最後のエラーを 0 にする) は、CreateWindowExA (重なるウィンドウも
//! ポップアップも)・AdjustWindowRect・AdjustWindowRectEx も共にする。準備を共にする関数は `MetricsOnce::first` を通り、
//! IDI_APPLICATION のクラスの重なるウィンドウは準備の前に ERROR_INVALID_HANDLE にする。
//!
//! Windows 実機 (guest/onceadjust・onceadjustex・oncemetrics・oncepopup・createerr・frame・iconerr・iconfirst・
//! iconadjust.golden): どれかを先に呼ぶと、後の CreateWindowExA は 0 にしない。準備を済ませないと測った関数だけが
//! 前置き (`MEASURED_PREFIX`) に入る。
//!
//! 意味は上の縦断シナリオの試験が Windows 実機の結果と比べる。

use crate::accel::body;
use crate::{Repo, Report, Rule};

/// 一度だけの準備。
const FRAME: &str = "crates/sake/src/win/user/frame.rs";
/// 作成。
const API: &str = "crates/sake/src/win/user/api.rs";
/// 準備を共にする関数の表。
const SHARING: &str = r#"const CALLED_SHARING: [&str; 3] = ["AdjustWindowRect", "AdjustWindowRectEx", "CreateWindowExA"];"#;
/// 準備を通る行。
const FIRST: &str = "win.user.metrics.first(api)?";
/// 作成が書く最後のエラーを決める行。
const ENTRY: &str = "let entry_error = entry_error(win, API, icon, placement.overlapped)?;";
/// IDI_APPLICATION のクラスの重なるウィンドウの行。
const ICON: &str = "Ok((overlapped && system.is_some()).then_some(WinError::INVALID_HANDLE))";

/// 準備を共にする関数が `MetricsOnce::first` を通り、作成がアイコンの最後のエラーを書く。
pub fn once_first(repo: &Repo, report: &mut Report) {
    let frame = repo.text(FRAME);
    if !frame.contains(SHARING) {
        report.add(FRAME, 1, "CALLED_SHARING が AdjustWindowRect・AdjustWindowRectEx・CreateWindowExA でない (実機はどれも最初の GetSystemMetrics の準備を共にする)");
    }
    if !body(frame, "adjust").contains(FIRST) {
        report.add(FRAME, 1, "AdjustWindowRect(Ex) が一度だけの準備 (MetricsOnce::first) を通らない");
    }
    let api = repo.text(API);
    if !body(api, "create_window_ex_a").contains(ENTRY) {
        report.add(API, 1, "create_window_ex_a が最初のメッセージの前の最後のエラー (entry_error) を決めない");
    }
    let entry = body(api, "entry_error");
    if !entry.contains(FIRST) {
        report.add(API, 1, "entry_error が一度だけの準備 (MetricsOnce::first) を通らない");
    }
    if !entry.contains(ICON) {
        report.add(API, 1, "entry_error が IDI_APPLICATION のクラスの重なるウィンドウを ERROR_INVALID_HANDLE にしない");
    }
}

/// 自己試験: AdjustWindowRectEx を準備から外す。
pub(crate) fn drop_adjust_ex(repo: &mut Repo) {
    repo.edit(FRAME, |text| text.replacen(SHARING, r#"const CALLED_SHARING: [&str; 2] = ["AdjustWindowRect", "CreateWindowExA"];"#, 1));
}

/// 自己試験: AdjustWindowRect が準備を通らない。
pub(crate) fn adjust_skips(repo: &mut Repo) {
    repo.edit(FRAME, |text| text.replacen("    if win.user.metrics.first(api)? {\n        win.set_last_error(env, at.thread, WinError::SUCCESS)?;\n    }\n    grow(", "    grow(", 1));
}

/// 自己試験: 作成が準備を通らない。
pub(crate) fn create_skips(repo: &mut Repo) {
    repo.edit(API, |text| text.replacen("    if win.user.metrics.first(api)? {\n        return Ok(Some(WinError::SUCCESS));\n    }\n", "", 1));
}

/// 自己試験: アイコンの最後のエラーを書かない。
pub(crate) fn icon_kept(repo: &mut Repo) {
    repo.edit(API, |text| text.replacen(ICON, "Ok(None)", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "once-first",
    kind: crate::Kind::Pin,
    about: "CreateWindowExA・AdjustWindowRect・AdjustWindowRectEx はプロセスで最初の GetSystemMetrics の一度だけの準備 (最後のエラーを 0 にする) を共にし、IDI_APPLICATION のクラスの重なるウィンドウはその前に ERROR_INVALID_HANDLE にする (Windows 実機 guest/once*・icon*)",
    check: once_first,
    breaks: &[drop_adjust_ex, adjust_skips, create_skips, icon_kept],
};
