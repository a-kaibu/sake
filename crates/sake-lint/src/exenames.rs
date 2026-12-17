//! 実行ファイルの名前は ASCII でない文字も受け、ゲストが見る ANSI のバイト (GetModuleFileNameA・GetCommandLineA・
//! STARTUPINFOA の lpTitle) は既定の ANSI コードページで作る。
//!
//! Windows 実機 (guest/exename.golden、名前 "naïve_é.exe"、1252) は三つとも 0xEF・0xE9 を返す。日本語の体験版の
//! 実行ファイルの名前も同じ道で 932 のバイトになる。UTF-8 のバイトをそのまま置くと、ASCII でない名前でゲストが
//! 違う名前を見る。表に無い文字は推し量らずに拒む (`ansi` が `None`)。
//!
//! 意味は試験 `sake::exename exename::the_default_host_matches_windows` が Windows 実機の結果と比べる。

use crate::accel::body;
use crate::{Repo, Report, Rule};

/// プロセスの名前とコマンド行。
const PROCESS: &str = "crates/sake/src/win/process.rs";
/// 実行ファイルの名前の型。
const OPTIONS: &str = "crates/sake/src/run/options.rs";
/// コマンド行をコードページで作る行。
const COMMAND: &str = "let mut text = to_ansi(&program.command_line())?;";
/// パスをコードページで作る行。
const PATH: &str = "let exe_ansi = to_ansi(&exe_path)?;";
/// 名前に使える文字。
const USABLE: &str = "let usable = |ch: char| !ch.is_ascii_control() && !\"\\\\/:*?\\\"<>|\".contains(ch);";

/// 名前は ASCII でなくてもよく、ゲストが見るバイトはコードページで作る。
pub fn exe_name_ansi(repo: &Repo, report: &mut Report) {
    let place = body(repo.text(PROCESS), "place_process_text");
    if !place.contains(COMMAND) || !place.contains(PATH) || !place.contains("ansi(&units, self.code_page)") {
        report.add(PROCESS, 1, "place_process_text がコマンド行と実行ファイルのパスを既定の ANSI コードページのバイトにしていない");
    }
    if place.contains("into_bytes()") || place.contains("exe_path.as_bytes()") {
        report.add(PROCESS, 1, "place_process_text が名前の UTF-8 のバイトをそのまま置いている");
    }
    if !body(repo.text(OPTIONS), "new").contains(USABLE) {
        report.add(OPTIONS, 1, "ExeName::new が ASCII でない名前を拒むか、パスに使えない文字を受ける");
    }
}

/// 自己試験: コマンド行を UTF-8 のまま置く。
pub(crate) fn utf8_command(repo: &mut Repo) {
    repo.edit(PROCESS, |text| text.replacen(COMMAND, "let mut text = program.command_line().into_bytes();", 1));
}

/// 自己試験: ASCII の名前だけを受ける。
pub(crate) fn ascii_only(repo: &mut Repo) {
    repo.edit(OPTIONS, |text| text.replacen(USABLE, "let usable = |ch: char| ch.is_ascii_graphic() || ch == ' ';", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "exe-name-ansi",
    kind: crate::Kind::Pin,
    about: "実行ファイルの名前は ASCII でない文字も受け、GetModuleFileNameA・GetCommandLineA・lpTitle のバイトは既定の ANSI コードページで作る (表に無い文字は拒む)",
    check: exe_name_ansi,
    breaks: &[utf8_command, ascii_only],
};
