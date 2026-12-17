//! mciSendStringA は開いていない別名にだけ MCIERR_INVALID_DEVICE_NAME を返し、装置の種類の名前 (cdaudio など、
//! Windows は開かずに使う) と all は拒む。初めての呼び出しだけが最後のエラーを 0 にする。
//!
//! 装置の種類の名前に 263 を返すと、Windows では CD などが動くのに sake では無いことになる。毎回最後のエラーを 0 に
//! すると、Windows 実機 (guest/mcistring.golden の close 以降は 1234 のまま) と違う。
//!
//! 意味は試験 `sake::mcistring mcistring::the_default_host_matches_windows` が Windows 実機の結果と比べる。

use crate::accel::body;
use crate::{Repo, Report, Rule};

/// MCI の実装。
const MCI: &str = "crates/sake/src/win/winmm/mci.rs";
/// 装置の種類の名前を拒む行。
const REFUSE: &str = "if DEVICE_TYPES.contains(name) || name.is_empty() {";
/// 初めての呼び出しだけで最後のエラーを書く行。
const ONCE: &str = "if !win.winmm.mci.used {";

/// 装置の種類の名前を拒み、初めての呼び出しだけが最後のエラーを 0 にする。
pub fn mci_names(repo: &Repo, report: &mut Report) {
    let text = repo.text(MCI);
    if !text.contains("\"cdaudio\"") || !text.contains("\"all\"") {
        report.add(MCI, 1, "DEVICE_TYPES に cdaudio か all が無い (開かずに使える装置の名前を開いていない別名として扱ってはいけない)");
    }
    let send = body(text, "mci_send_string_a");
    let refused = send.find(REFUSE);
    let answered = send.find("Ok(Reply::Return(MCIERR_INVALID_DEVICE_NAME))");
    if refused.is_none() || answered.is_none() || refused > answered {
        report.add(MCI, 1, "mci_send_string_a が装置の種類の名前を拒む前に MCIERR_INVALID_DEVICE_NAME を返す");
    }
    let once = send.find(ONCE);
    let error = send.find("WinError::SUCCESS");
    if once.is_none() || error.is_none() || once > error {
        report.add(MCI, 1, "mci_send_string_a が初めての呼び出しでなくても最後のエラーを 0 にする (Windows 実機は初めの一回だけ)");
    }
}

/// 自己試験: 装置の種類の名前も開いていない別名にする。
pub(crate) fn device_types_answered(repo: &mut Repo) {
    repo.edit(MCI, |text| text.replacen(REFUSE, "if name.is_empty() {", 1));
}

/// 自己試験: 毎回最後のエラーを 0 にする。
pub(crate) fn every_call_clears(repo: &mut Repo) {
    repo.edit(MCI, |text| text.replacen(ONCE, "if true {", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "mci-names",
    kind: crate::Kind::Pin,
    about: "mciSendStringA は装置の種類の名前 (cdaudio・all など) を拒み、開いていない別名にだけ MCIERR_INVALID_DEVICE_NAME を返し、初めての呼び出しだけが最後のエラーを 0 にする",
    check: mci_names,
    breaks: &[device_types_answered, every_call_clears],
};
