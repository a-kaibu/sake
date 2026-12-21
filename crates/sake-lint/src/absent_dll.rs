//! 規則 `absent-dll`: 名前で DLL を読み込む関数は、互換層が作らない DLL を自分で ERROR_MOD_NOT_FOUND にしない。
//!
//! sake は表に無い DLL を全て「無い」と答えていて、Windows では読める riched32.dll なども見つからないことにしていた
//! (体験版 2061 が RichEdit をあきらめて Edit に戻る、Windows と違う道)。ERROR_MOD_NOT_FOUND は
//! `unserved_or_missing` が Windows 実機の一覧 (crates/sake/src/win/system_dlls.txt) に無い名前だけに返し、
//! 一覧にある名前は Unsupported で止める。無いことの証 `AbsentDll` は modules.rs の外で作れない (型)。ここは、読み込みの
//! 関数がその道を通らずに ERROR_MOD_NOT_FOUND を書くことを探す。

use crate::{Repo, Report, Rule};

/// 名前で読み込む関数 (ファイルと関数の名前)。
const LOADERS: [(&str, &str); 3] = [
    ("crates/sake/src/win/kernel32/dynamic.rs", "load"),
    ("crates/sake/src/win/kernel32/dynamic.rs", "load_library_ex_w"),
    ("crates/sake/src/win/kernel32/dynamic/fullname.rs", "load_full_name"),
];

/// `text` の関数 `name` の本体 (宣言の行から、行頭の `}` まで) と、その最初の行の番号。
fn body<'a>(text: &'a str, name: &str) -> Option<(usize, Vec<&'a str>)> {
    let lines: Vec<&str> = text.lines().collect();
    let head = format!("fn {name}(");
    let start = lines.iter().position(|line| line.contains(&head) && !line.trim_start().starts_with("//"))?;
    let end = lines.iter().skip(start).position(|line| *line == "}")?;
    Some((start.saturating_add(1), lines.get(start..start.saturating_add(end))?.to_vec()))
}

/// 読み込みの関数が ERROR_MOD_NOT_FOUND を直に書かない。
fn absent_dll(repo: &Repo, report: &mut Report) {
    for (path, name) in LOADERS {
        if !repo.has(path) {
            report.add(path, 1, format!("読み込みの関数 {name} のファイルが無い (規則 absent-dll の LOADERS を直す)"));
            continue;
        }
        let text = repo.text(path);
        let Some((first, lines)) = body(text, name) else {
            report.add(path, 1, format!("読み込みの関数 {name} が無い (規則 absent-dll の LOADERS を直す)"));
            continue;
        };
        for (line, content) in (first..).zip(lines) {
            if content.split("//").next().unwrap_or("").contains("MOD_NOT_FOUND") {
                report.add(path, line, format!("{name} が ERROR_MOD_NOT_FOUND を直に返す: Windows では読める DLL を無いと答えうる。unserved_or_missing を通す"));
            }
        }
    }
}

/// 規則 absent-dll と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "absent-dll",
    kind: crate::Kind::Structure,
    about: "名前で DLL を読み込む関数は ERROR_MOD_NOT_FOUND を直に返さず unserved_or_missing を通す (Windows 実機にある DLL は Unsupported で止め、無いと答えない)",
    check: absent_dll,
    breaks: &[
        |repo| repo.edit(LOADERS[0].0, |text| text.replacen("return absent::unserved_or_missing(ctx, api, &wanted);", "return ctx.fail(WinError::MOD_NOT_FOUND, 0);", 1)),
        |repo| repo.edit(LOADERS[1].0, |text| text.replacen("    absent::unserved_or_missing(ctx, API, &wanted)\n}", "    ctx.fail(WinError::MOD_NOT_FOUND, 0)\n}", 1)),
        |repo| repo.edit(LOADERS[2].0, |text| text.replacen("return super::absent::unserved_or_missing(ctx, api, &compared(file));", "return ctx.fail(WinError::MOD_NOT_FOUND, 0);", 1)),
        |repo| repo.edit(LOADERS[2].0, |text| text.replacen("fn load_full_name(", "fn load_by_full_name(", 1)),
    ],
};
