//! プロセスの状態 `Windows` の欄は、プロセスの核と DLL ごとの状態だけ (構造レビュー 86fb192 P0-1)。
//!
//! `Windows` に DLL の状態を一つずつ足すと、全ての処理の関数が全ての DLL の状態に触れられる神の構造体に
//! 戻る。DLL の状態は `win/<DLL>/` の struct (`kernel32::Kernel32` など) に置き、`Windows` はその欄を
//! 一つ持つだけにする。プロセスの核 (スレッド・ハンドル・記録・モジュール・イメージ) の欄は [`CORE`] に
//! 名前で書いたものだけで、核を増やすときはここを直して理由を残す。

use syn::{Fields, Item, Type};

use crate::{Repo, Report, Rule};

/// `Windows` を定義するファイル。
const WIN_MOD_RS: &str = "crates/sake/src/win/mod.rs";
/// DLL のディレクトリを探す場所。
const WIN: &str = "crates/sake/src/win/";

/// プロセスの核の欄 (DLL に属さない状態)。
const CORE: [&str; 21] = [
    "process", "gates", "handles", "files", "patched_pages", "threads", "records", "transfers", "peb", "default_stack", "exit",
    "exception", "image_base", "image_size", "image_exports", "image_resources", "image_handlers", "code_page", "tls", "libraries",
    "modules",
];

/// 欄の型の道筋の最初の部分 (`kernel32::Kernel32` なら `kernel32`)。
fn first_segment(ty: &Type) -> Option<String> {
    let Type::Path(path) = ty else { return None };
    path.path.segments.first().map(|segment| segment.ident.to_string())
}

/// `Windows` の欄は、核の欄か、名前が DLL のディレクトリで型がそのディレクトリの struct の欄。
fn windows_fields(repo: &Repo, report: &mut Report) {
    let file = match report.parsed(repo.text(WIN_MOD_RS)) {
        Ok(file) => file,
        Err(error) => {
            report.add(WIN_MOD_RS, 1, format!("読めない: {error}"));
            return;
        }
    };
    let Some(fields) = file.items.iter().find_map(|item| {
        let Item::Struct(item) = item else { return None };
        let Fields::Named(fields) = &item.fields else { return None };
        (item.ident == "Windows").then(|| fields.named.clone())
    }) else {
        report.add(WIN_MOD_RS, 1, "名前つきの欄を持つ struct Windows が無い");
        return;
    };
    for field in &fields {
        let Some(name) = field.ident.as_ref().map(ToString::to_string) else { continue };
        if CORE.contains(&name.as_str()) {
            continue;
        }
        let line = field.ident.as_ref().map_or(1, |ident| ident.span().start().line);
        let dll = repo.under(&format!("{WIN}{name}/"), "mod.rs").next().is_some();
        if !dll {
            report.add(WIN_MOD_RS, line, format!("Windows の欄 {name} は核でも DLL の状態でもない (DLL の状態は win/<DLL>/ の struct に置く)"));
        } else if first_segment(&field.ty).as_deref() != Some(name.as_str()) {
            report.add(WIN_MOD_RS, line, format!("Windows の欄 {name} の型が win/{name}/ の struct でない"));
        }
    }
}

/// 規則 windows-fields と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "windows-fields",
    kind: crate::Kind::Structure,
    about: "Windows の欄はプロセスの核と DLL ごとの状態の struct だけ (DLL の状態を Windows に直に足さない)",
    check: windows_fields,
    breaks: &[
        |repo| repo.edit(WIN_MOD_RS, |text| text.replacen("    dsound: dsound::Dsound,\n", "    dsound: dsound::Dsound,\n    error_mode: u32,\n", 1)),
        |repo| repo.edit(WIN_MOD_RS, |text| text.replacen("    dsound: dsound::Dsound,\n", "    dsound: winmm::Winmm,\n", 1)),
    ],
};
