//! 規則 `crt-handlers`: ゲストの C のランタイム (guest/crt/) の中の SEH のハンドラは、どれも DLL の SafeSEH の表に載る。
//!
//! lld-link は `.safeseh` の印のあるハンドラだけを表に載せ、読み込みの設定 (`_load_config_used`) の無い像には NO_SEH を立てる。
//! 印か設定を忘れると、Windows と同じく sake の配送もそのハンドラを拒み、catch の中の例外が処理されない例外になる
//! (`msvcrt.dll` の catch の本体の間の登録がこれで動かなかった。2026-12-22)。

use crate::{Repo, Report, Rule};

/// C のランタイムの置き場。
const CRT_DIR: &str = "guest/crt/";
/// SafeSEH の表に載せる印。
const LISTED: &str = ".safeseh _";
/// 読み込みの設定。
const LOAD_CONFIG: &str = "LoadConfig _load_config_used = {";
/// ハンドラの最後の引数 (配送の文脈)。C で書いたハンドラの定義の見分け。
const DISPATCHER: &str = ", void *dispatcher) {";
/// 登録がハンドラとして覚える代入。
const STORED: &str = ".handler = (void *)";
/// 組み立て命令で書いた公開のハンドラの名札。
const ENTRY: &str = ".globl ___CxxFrameHandler";

/// 行が定義するか登録するハンドラの名前。
fn handler(line: &str) -> Option<&str> {
    let named = |rest: &str| rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(rest.len());
    if let Some((_, name)) = line.split_once(STORED) {
        return name.get(..named(name));
    }
    if line.contains(ENTRY) {
        return Some("__CxxFrameHandler");
    }
    let (head, _) = line.split_once('(')?;
    line.contains(DISPATCHER).then(|| head.rsplit([' ', '*']).next()).flatten()
}

/// ハンドラには印があり、印のある DLL には読み込みの設定がある。
pub(crate) fn crt_handlers(repo: &Repo, report: &mut Report) {
    let sources: Vec<(&str, &str)> = repo.under(CRT_DIR, ".c").collect();
    let mut found = 0usize;
    for (path, text) in &sources {
        for (at, line) in text.lines().enumerate() {
            let Some(name) = handler(line) else { continue };
            found = found.saturating_add(1);
            let mark = format!("{LISTED}{name}\\n");
            if !sources.iter().any(|(_, text)| text.contains(&mark)) {
                report.add(path, at.saturating_add(1), format!("SEH のハンドラ {name} に .safeseh の印が無い (配送が拒む)"));
            }
        }
    }
    if found == 0 {
        report.add(CRT_DIR, 1, "SEH のハンドラが一つも読めない");
    }
    if !sources.iter().any(|(_, text)| text.contains(LOAD_CONFIG)) {
        report.add(CRT_DIR, 1, "SEH のハンドラがあるのに読み込みの設定 _load_config_used が無い (像に NO_SEH が立つ)");
    }
}

/// 規則と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "crt-handlers",
    kind: crate::Kind::Structure,
    about: "ゲストの C のランタイムの SEH のハンドラはどれも .safeseh の印を持ち、読み込みの設定から DLL の SafeSEH の表に載る",
    check: crt_handlers,
    breaks: &[
        |repo| repo.edit("guest/crt/msvcrt/cxx.c", |text| text.replacen(".safeseh _catching_handler", ".globl _catching_handler", 1)),
        |repo| repo.edit("guest/crt/msvcrt/cxx.c", |text| text.replacen(".safeseh ___CxxFrameHandler", ".globl ___CxxFrameHandler", 1)),
        |repo| repo.edit("guest/crt/msvcrt/except.c", |text| text.replacen(".safeseh __except_handler3", ".globl __except_handler3", 1)),
        |repo| repo.edit("guest/crt/msvcrt/except.c", |text| text.replacen("LoadConfig _load_config_used", "LoadConfig load_config", 1)),
    ],
};
