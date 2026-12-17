//! ファイルの名前は日本語版 Windows 実機の出力 (guest/*.ja-golden) に合わせて読み、照合する。
//!
//! - 名前のバイトは既定の ANSI コードページで読む (crates/sake/src/win/path.rs の `decode`)。932 の名前を
//!   ASCII だけに戻す近道 (`is_ascii` で拒む) を `resolve` に書かない。
//! - 大文字と小文字の照合は、全てのホストが同じ畳み方 (`fold_name`、Node は `foldName`) を使う。ASCII だけを
//!   畳む比べ方 (`eq_ignore_ascii_case`・`toLowerCase`) に戻さない。
//! - guest/*.ja-golden は CI の Windows 実機 (1252) では出し直せないので scripts/ci/windows.sh に載せず、
//!   sake-testkit が `JapaneseGolden` の型で持ち (sake を 932 で動かして比べる)、どれも試験が使う。

use crate::{Repo, Report, Rule};

/// 名前の解釈。
const PATH_RS: &str = "crates/sake/src/win/path.rs";
/// 実ホスト。
const NATIVE_RS: &str = "crates/sake/src/host/native.rs";
/// Node のホスト。
const NODE_MJS: &str = "node/sake.mjs";
/// 道筋の型と畳み方。
const HOST_RS: &str = "crates/sake/src/host/mod.rs";
/// 試験のゲスト。
const TESTKIT_RS: &str = "crates/sake-testkit/src/lib.rs";
/// CI の Windows 実機と比べるゲストの一覧。
const WINDOWS_SH: &str = "scripts/ci/windows.sh";

/// 名前の読み方と照合が日本語版 Windows 実機に合い、その出力が試験で使われる。
pub(crate) fn japanese_names(repo: &Repo, report: &mut Report) {
    for (path, needle, why) in [
        (PATH_RS, "let decoded = decode(name, code_page)?;", "resolve が名前を既定の ANSI コードページで読んでいない"),
        (HOST_RS, "HostPath(self.0.iter().map(|part| fold_name(part)).collect())", "HostPath::folded が fold_name で畳んでいない"),
        (NATIVE_RS, "fold_name(found) == wanted", "実ホストが名前を fold_name で照合していない"),
        (NODE_MJS, "if (foldName(entry) === wanted)", "Node のホストが名前を foldName で照合していない"),
    ] {
        if !repo.text(path).contains(needle) {
            report.add(path, 1, format!("{why} (日本語版 Windows 実機と違う名前の扱いになる)"));
        }
    }
    if let Some(at) = repo.text(PATH_RS).lines().position(|line| line.contains("!name.is_ascii()")) {
        report.add(PATH_RS, at.saturating_add(1), "名前を ASCII だけに戻している: 932 では Shift_JIS の名前を読む");
    }
    for (path, ascii) in [(NATIVE_RS, "eq_ignore_ascii_case(name)"), (NODE_MJS, "entry.toLowerCase()")] {
        if let Some(at) = repo.text(path).lines().position(|line| line.contains(ascii)) {
            report.add(path, at.saturating_add(1), "名前を ASCII だけ畳んで照合している: fold_name (foldName) を使う");
        }
    }
    let listed = repo.text(WINDOWS_SH).lines().find(|line| line.starts_with("guests=(")).unwrap_or("");
    let testkit = repo.text(TESTKIT_RS);
    for (path, _) in repo.under("guest/", ".ja-golden") {
        let name = path.trim_start_matches("guest/").trim_end_matches(".ja-golden");
        if listed.split([' ', '(', ')']).any(|guest| guest == name) {
            report.add(WINDOWS_SH, 1, format!("{path} は日本語版 Windows 実機の出力なので、CI の Windows 実機 (1252) と比べない"));
        }
        if !testkit.contains(&format!("JapaneseGolden(include_bytes!(\"../../../{path}\"))")) {
            report.add(TESTKIT_RS, 1, format!("{path} を JapaneseGolden の型で持っていない (932 で比べる)"));
        }
    }
}

/// 規則 japanese-names と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "japanese-names",
    kind: crate::Kind::Pin,
    about: "ファイルの名前は既定の ANSI コードページで読み、全てのホストが fold_name で照合し、日本語版 Windows 実機の出力 (guest/*.ja-golden) は 932 で比べて CI の Windows 実機とは比べない",
    check: japanese_names,
    breaks: &[
        |repo| repo.edit(PATH_RS, |text| text.replace("    let decoded = decode(name, code_page)?;", "    if !name.is_ascii() { return Err(PathError::Unsupported(\"x\")); }\n    let decoded = decode(name, code_page)?;")),
        |repo| repo.edit(HOST_RS, |text| text.replace("map(|part| fold_name(part))", "map(|part| part.to_ascii_lowercase())")),
        |repo| repo.edit(NATIVE_RS, |text| text.replace("fold_name(found) == wanted", "found.eq_ignore_ascii_case(name)")),
        |repo| repo.edit(NODE_MJS, |text| text.replace("if (foldName(entry) === wanted)", "if (entry.toLowerCase() === name.toLowerCase())")),
        |repo| repo.edit(WINDOWS_SH, |text| text.replacen("guests=(", "guests=(sjispath ", 1)),
        |repo| repo.edit(TESTKIT_RS, |text| text.replace("JapaneseGolden(include_bytes!(\"../../../guest/sjispath.ja-golden\"))", "JapaneseGolden(b\"\")")),
    ],
};
