//! プロセスの状態 `Windows` の欄は、プロセスの核と DLL ごとの状態だけ (構造レビュー 86fb192 P0-1)。
//!
//! `Windows` に DLL の状態を一つずつ足すと、全ての処理の関数が全ての DLL の状態に触れられる神の構造体に
//! 戻る。DLL の状態は `win/<DLL>/` の struct (`kernel32::Kernel32` など) に置き、`Windows` はその欄を
//! 一つ持つだけにする。プロセスの核 (スレッド・ハンドル・記録・モジュール・イメージ) は `Windows` の欄
//! `core` の struct `Core` にまとめ、その欄は [`CORE`] に名前で書いたものだけ。核を増やすときはここを直して
//! 理由を残す。

use syn::{Fields, Item, Type};

use crate::{Repo, Report, Rule};

/// `Windows` を定義するファイル。
const WIN_MOD_RS: &str = "crates/sake/src/win/mod.rs";
/// DLL のディレクトリを探す場所。
const WIN: &str = "crates/sake/src/win/";

/// プロセスの核の欄 (DLL に属さない状態)。`message_filter` は user32 の状態だが、user32 の `User` (窓とメッセージの列) が
/// プロセスをまたいで一つなのに対し、ChangeWindowMessageFilter の表は Windows でプロセスごとなので、プロセスとともに
/// 切り替わる核に置く。`start` (管理者に上げたか) は advapi32 のトークンが使う値だが、プロセスを起こすとき (kernel32 の CreateProcessA・shell32 の
/// ShellExecuteExA) に決まってプロセスとともに切り替わるので核に置く。`deeds` (DLL を読み込む動作) は user32・ole32・dxgi・d3d11・ws2_32 が書き、
/// kernel32 と psapi が読む。`clock_shown` は、GetTickCount (kernel32) と timeGetTime (winmm) の値を
/// 最後に置いたスレッドで、スレッドの表とともに切り替わる。`cycles` (周期のタイマ) は kernel32 が動かし、winmm の timeBeginPeriod が予約し直し、
/// プロセスをまたいで一つ。`asyncs` (FILE_FLAG_OVERLAPPED で開いたファイルの合図) は、ハンドルを待つ kernel32 と user32
/// (MsgWaitForMultipleObjects) の両方が、ハンドルの表とファイルの表と一緒に引く。`leaves` は関数の表を外から渡す葉の DLL の一覧 (win/leaf.rs)。
const CORE: [&str; 33] = [
    "process", "pid", "parent_pid", "gates", "handles", "files", "patched_pages", "threads", "records", "transfers", "peb", "stack", "exit",
    "exception", "image_base", "image_size", "subsystem_version", "image_exports", "image_resources", "image_handlers", "code_page", "tls", "libraries",
    "modules", "periods", "clock_shown", "watches", "asyncs", "message_filter", "start", "deeds", "cycles", "leaves",
];

/// 欄の型の道筋の最初の部分 (`kernel32::Kernel32` なら `kernel32`)。
fn first_segment(ty: &Type) -> Option<String> {
    let Type::Path(path) = ty else { return None };
    path.path.segments.first().map(|segment| segment.ident.to_string())
}

/// `WIN_MOD_RS` の名前つきの欄の struct `name` の欄。
fn fields_of(file: &syn::File, name: &str) -> Option<syn::punctuated::Punctuated<syn::Field, syn::token::Comma>> {
    file.items.iter().find_map(|item| {
        let Item::Struct(item) = item else { return None };
        let Fields::Named(fields) = &item.fields else { return None };
        (item.ident == name).then(|| fields.named.clone())
    })
}

/// `Windows` の欄は、核の `core` か、名前が DLL のディレクトリで型がそのディレクトリの struct の欄。`Core` の欄は [`CORE`] だけ。
fn windows_fields(repo: &Repo, report: &mut Report) {
    let file = match report.parsed(repo.text(WIN_MOD_RS)) {
        Ok(file) => file,
        Err(error) => {
            report.add(WIN_MOD_RS, 1, format!("読めない: {error}"));
            return;
        }
    };
    let (Some(fields), Some(core)) = (fields_of(&file, "Windows"), fields_of(&file, "Core")) else {
        report.add(WIN_MOD_RS, 1, "名前つきの欄を持つ struct Windows と Core が無い");
        return;
    };
    for field in &core {
        let Some(name) = field.ident.as_ref().map(ToString::to_string) else { continue };
        if !CORE.contains(&name.as_str()) {
            let line = field.ident.as_ref().map_or(1, |ident| ident.span().start().line);
            report.add(WIN_MOD_RS, line, format!("核の欄 {name} は sake-lint の CORE に無い (DLL の状態は win/<DLL>/ の struct に置く)"));
        }
    }
    for field in &fields {
        let Some(name) = field.ident.as_ref().map(ToString::to_string) else { continue };
        let line = field.ident.as_ref().map_or(1, |ident| ident.span().start().line);
        if name == "core" {
            if first_segment(&field.ty).as_deref() != Some("Core") {
                report.add(WIN_MOD_RS, line, "Windows の欄 core の型が Core でない");
            }
            continue;
        }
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
    about: "Windows の欄は核の Core と DLL ごとの状態の struct だけで、Core の欄は決めた 21 個だけ (DLL の状態を Windows や Core に直に足さない)",
    check: windows_fields,
    breaks: &[
        |repo| repo.edit(WIN_MOD_RS, |text| text.replacen("    dsound: dsound::Dsound,\n", "    dsound: dsound::Dsound,\n    error_mode: u32,\n", 1)),
        |repo| repo.edit(WIN_MOD_RS, |text| text.replacen("    dsound: dsound::Dsound,\n", "    dsound: winmm::Winmm,\n", 1)),
        |repo| repo.edit(WIN_MOD_RS, |text| text.replacen("    pub(in crate::win) modules: Vec<modules::Module>,\n", "    pub(in crate::win) modules: Vec<modules::Module>,\n    pub(in crate::win) error_mode: u32,\n", 1)),
    ],
};
