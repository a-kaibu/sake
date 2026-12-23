//! 規則 `late-loads`: 遅れて読み込まれる DLL の初期化が残す最後のエラーを、関数の側で書かない。
//!
//! shlwapi の A の関数は「プロセスで初めの呼び出しだけが ERROR_SXS_KEY_NOT_FOUND にする」と実装していたが、正体は user32 を遅れて
//! 読み込むことで、user32 が先に読み込まれているプロセスでは変わらない (guest/delaymods.c、2026-12-22)。この値は
//! `Windows::load_late` が、先に読み込まれている DLL から決める。測って別の決まりと分かっている所だけを [`MEASURED`] に並べる。

use crate::{Repo, Report, Rule};

/// user32 の初期化が残す値。
const LEFT: &str = "WinError::SXS_KEY_NOT_FOUND";

/// 値を決める所と、読み込みそのもの・その関数の決まりとして実機で測った所。
const MEASURED: [&str; 13] = [
    "crates/sake/src/win/companions/left.rs",
    "crates/sake/src/win/dsound/api.rs",
    "crates/sake/src/win/dsound/buffer.rs",
    "crates/sake/src/win/dsound/device.rs",
    "crates/sake/src/win/kernel32/dynamic/forwarding.rs",
    "crates/sake/src/win/kernel32/dynamic/fullname.rs",
    "crates/sake/src/win/kernel32/dynamic/routes.rs",
    "crates/sake/src/win/ole32/activate.rs",
    "crates/sake/src/win/ole32/wmi/mod.rs",
    "crates/sake/src/win/winmm/mcimovie.rs",
    "crates/sake/src/win/winmm/mmio.rs",
    "crates/sake/src/win/winmm/wasapi/device.rs",
    "crates/sake/src/win/winmm/waveinfo.rs",
];

/// 試験か証明のファイルか。
fn checks(path: &str) -> bool {
    path.ends_with("/proofs.rs") || path.ends_with("/tests.rs")
}

/// user32 の初期化が残す値は、[`MEASURED`] の外で書かない。一覧の所はどれも今も書いている。
pub(crate) fn late_loads(repo: &Repo, report: &mut Report) {
    let mut seen = Vec::new();
    for (path, text) in repo.under("crates/sake/src/win/", ".rs").filter(|(path, _)| !checks(path)) {
        for (at, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("//") || !line.contains(LEFT) {
                continue;
            }
            seen.push(path);
            if !MEASURED.contains(&path) {
                report.add(path, at.saturating_add(1), "user32 の読み込みが残す最後のエラーを関数の側で書いている: Windows::load_late の答えを書く (初めての呼び出しかどうかでは決まらない)");
            }
        }
    }
    for path in MEASURED.into_iter().filter(|path| !seen.contains(path)) {
        report.add("crates/sake-lint/src/late_loads.rs", 1, format!("{path} はもう {LEFT} を書かない: MEASURED から外す"));
    }
}

/// 規則と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "late-loads",
    kind: crate::Kind::Structure,
    about: "遅れて読み込まれる user32 の初期化が残す最後のエラー (ERROR_SXS_KEY_NOT_FOUND) は、読み込まれている DLL から決める load_late だけが答える",
    check: late_loads,
    breaks: &[
        |repo| repo.edit("crates/sake/src/win/shlwapi/path.rs", |text| text.replacen("super::needs::walk_characters(ctx, api)", "Ok(Some(WinError::SXS_KEY_NOT_FOUND))", 1)),
        |repo| repo.edit("crates/sake/src/win/winmm/mmio.rs", |text| text.replace("WinError::SXS_KEY_NOT_FOUND", "WinError::SUCCESS")),
    ],
};
