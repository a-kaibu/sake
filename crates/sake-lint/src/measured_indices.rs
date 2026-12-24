//! 番号ごとの値の表 (GetSystemMetrics と GetDeviceCaps)、標準のパレットの項目と標準のオブジェクトは、Windows 実機の出力から build.rs が作る。
//! 実機で測った個々の振る舞い (枠より小さいクライアント・終わったスレッドの ResumeThread など) は、ゴールデンの試験が守る
//! (docs/guards.toml の measured-indices:*)。
//!
//! 手で書いた表は推測と測った値の写し間違いを混ぜる (前の GetSystemMetrics の表は 26 個の番号を手で写し、
//! 「スレッドの最初の呼び出しが最後のエラーを 0 にする」と思い込んでいた。実機ではプロセスで最初の一度だけ)。
//!
//! - crates/sake/build.rs が guest/metrics.golden・guest/metricfirst.golden・guest/devcaps.golden・guest/palette.golden
//!   ・guest/stock.golden から表を作る。palette.rs は標準のパレットの 20 個の項目を自分で書かない (`const DEFAULT_ENTRIES`
//!   が無い)。gdi32/mod.rs は標準のオブジェクトを作った表 (`stock_objects`) から作り、手で書いた灰色の表 (`STOCK_GRAYS`)
//!   を持たない (前は 6 個のブラシだけを手で書き、ペンとフォントが無かった)。user32/icons.rs は LoadIconA・LoadCursorA の
//!   結果を guest/icons.golden から作った表で引く。user32/spi.rs は SystemParametersInfoA の結果と構造の中身を
//!   guest/spi.golden から作った表で引き、一度だけの準備は GetSystemMetrics と共にする (guest/spifirst.golden、`SpiOnce` が無い)。
//!   user32/monitors.rs は GetMonitorInfoA の作業の領域を同じ表の SPI_GETWORKAREA から引き (`spi::work_area`)、手で書かない。
//!   user32/bytemap.rs は OemToCharA・CharToOemA の写しを guest/oemchar.golden から作った表で引き、日本語の設定 (OEM も 932)
//!   はそのまま写すと思い込まずに測った 932 の表で読んで戻す。CharLowerA・CharLowerW は LCMapStringW の測った小文字の
//!   写し (`ctype::lower`) で引き、ASCII だけの写しを書かない。
//! - frame.rs と device.rs は作った表を include! し、番号の表を自分で書かない (`const METRICS`、`const LAST_METRIC`、
//!   スレッドごとの `metrics_threads` が無い)。frame.rs の定数は build.rs が書き出す名前 (`SM_CXFRAME` など) から引く。

use crate::{Repo, Report, Rule};

const FRAME_RS: &str = "crates/sake/src/win/user32/frame.rs";
const DEVICE_RS: &str = "crates/sake/src/win/gdi32/device.rs";
const CALLS_RS: &str = "crates/sake/src/win/calls.rs";
const PALETTE_RS: &str = "crates/sake/src/win/gdi32/palette.rs";
const GDI_RS: &str = "crates/sake/src/win/gdi32/mod.rs";
const ICONS_RS: &str = "crates/sake/src/win/user32/icons.rs";
const SPI_RS: &str = "crates/sake/src/win/user32/spi.rs";
const MONITORS_RS: &str = "crates/sake/src/win/user32/monitors.rs";
const OEM_RS: &str = "crates/sake/src/win/user32/bytemap.rs";
const FONTLIST_RS: &str = "crates/sake/src/win/gdi32/text/fontlist.rs";

/// 在ってはならない断片 (手で書いた表と、スレッドごとの思い込み)。
const FORBIDS: [(&str, &str, &str); 17] = [
    (FONTLIST_RS, "FONT_ROWS:", "書体の列挙の表を手で書いた表"),
    (FRAME_RS, "const METRICS:", "GetSystemMetrics の値を手で書いた表"),
    (FRAME_RS, "const LAST_METRIC", "GetSystemMetrics の番号の範囲を手で書いた"),
    (FRAME_RS, "metrics_threads", "GetSystemMetrics の準備をスレッドごとにする (実機はプロセスで一度だけ)"),
    (DEVICE_RS, "const DEVICE_CAPS:", "GetDeviceCaps の値を手で書いた表"),
    (PALETTE_RS, "const DEFAULT_ENTRIES:", "標準のパレットの項目を手で書いた表"),
    (GDI_RS, "STOCK_GRAYS", "標準のブラシの色を手で書いた表"),
    (ICONS_RS, "const LOADED_ICONS:", "LoadIconA の結果を手で書いた表"),
    (ICONS_RS, "const LOADED_CURSORS:", "LoadCursorA の結果を手で書いた表"),
    (SPI_RS, "const SPI_SIMPLE:", "SystemParametersInfoA の結果を手で書いた表"),
    (SPI_RS, "const NONCLIENT_METRICS:", "NONCLIENTMETRICSA の中身を手で書いた表"),
    (SPI_RS, "SpiOnce", "SystemParametersInfoA だけの一度だけの準備 (実機は GetSystemMetrics と共にする)"),
    (MONITORS_RS, "const WORK", "作業の領域を手で書いた (SPI_GETWORKAREA の測った表と食い違いうる)"),
    (OEM_RS, "TO_CHAR: [u8", "OEM と ANSI の写しを手で書いた表"),
    (OEM_RS, "TO_OEM: [u8", "OEM と ANSI の写しを手で書いた表"),
    (OEM_RS, "to_ascii_lowercase", "小文字を ASCII だけと思い込む (1252 の Š・À なども実機は写す)"),
    (OEM_RS, "to_ascii_uppercase", "大文字を ASCII だけと思い込む (1252 の š・à なども実機は写す)"),
];

/// 表は測った出力から作り (build.rs が golden を読み、作った表を include! する。外せばビルドか試験が落ちる)、手で書いた表を置かない。
pub fn measured_indices(repo: &Repo, report: &mut Report) {
    for (path, needle, problem) in FORBIDS {
        for (at, line) in repo.text(path).lines().enumerate() {
            if line.contains(needle) && !line.trim_start().starts_with("//") {
                report.add(path, at.saturating_add(1), problem);
            }
        }
    }
    prefixes_measured(repo, report);
    if repo.text("crates/sake/src/win/user32/mod.rs").contains("metrics_threads") {
        report.add("crates/sake/src/win/user32/mod.rs", 1, "GetSystemMetrics の準備をスレッドごとにする (実機はプロセスで一度だけ)");
    }
}

/// 一度だけの準備を測ったゲスト (guest/*.c)。前置きとして測ったと表の行 (`FirstUse` の BOTH・CALLED・SIZED) に書く
/// user32 の関数は、どれもこのどれかが準備の前に呼ぶ (測らずに足さない)。
const PREFIX_GUESTS: [&str; 39] = [
    "oncerect", "onceclassex", "metricfirst", "spi", "spikrkr", "createerr", "oncemenu", "onceinfo", "oncemisc", "oncesetitem", "onceinput", "oncedraw", "oncepeek",
    "iconerr", "iconfirst", "onceadjust", "onceadjustex", "oncemetrics", "oncepopup", "frame", "desktopwin", "oncedesk", "oncereg", "oncesetcursor", "oncecharupper", "swapbutton", "oncecharprev", "oncecharlower", "onceoemtochar", "childdlgerr", "oncemenutext", "dlgfirst", "oncekeys", "onceaccel", "oncemenuitems", "oncemark", "loadiconw", "widewin", "wsprintfw",
];
/// ゲストが名前で呼ばず、別の関数が必ず呼ぶ手続き (手続き、それを呼ぶ関数)。
const CALLED_THROUGH: [(&str, &str); 1] = [("DefDlgProcA", "DialogBoxParamA")];
/// 前置きとして測ったことを表す表の行の属性。
const MEASURED_ATTRS: [&str; 3] = ["FirstUse::BOTH)", "FirstUse::CALLED)", "FirstUse::SIZED)"];

/// 前置きとして測ったと書く user32 の行の関数は、測ったゲストが呼ぶ。
fn prefixes_measured(repo: &Repo, report: &mut Report) {
    let guests: Vec<&str> = PREFIX_GUESTS.iter().map(|name| repo.text(&format!("guest/{name}.c"))).collect();
    let mut rows = 0usize;
    for (path, text) in repo.under("crates/sake/src/win/", ".rs") {
        for (at, line) in text.lines().enumerate() {
            let row = line.trim_start();
            if !row.starts_with("api!(User32, ") || !MEASURED_ATTRS.iter().any(|attr| row.trim_end_matches(',').ends_with(attr)) {
                continue;
            }
            rows = rows.saturating_add(1);
            let Some(name) = row.split('"').nth(1) else { continue };
            let caller = CALLED_THROUGH.iter().find(|(procedure, _)| *procedure == name).map_or(name, |&(_, caller)| caller);
            let call = format!("{caller}(");
            if !guests.iter().any(|guest| guest.contains(&call)) {
                report.add(path, at.saturating_add(1), format!("前置きの {name} を一度だけの準備の前に呼ぶゲストで測っていない"));
            }
        }
    }
    if rows == 0 {
        report.add(CALLS_RS, 1, "前置きとして測った user32 の行 (FirstUse::BOTH・CALLED・SIZED) が無い");
    }
}

/// 自己試験: 測っていない関数を前置きに足す。
fn guessed_prefix(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user32/api.rs", |text| text.replacen("api!(User32, \"GetCursorPos\", typed get_cursor_pos),", "api!(User32, \"GetCursorPos\", typed get_cursor_pos, crate::win::api::FirstUse::CALLED),", 1));
}

/// 自己試験: 手で書いた GetSystemMetrics の表を戻す。
fn hand_table(repo: &mut Repo) {
    repo.append(FRAME_RS, "\nconst METRICS: [(u32, i32); 1] = [(0, 1024)];\n");
}

/// 自己試験: 準備をスレッドごとに戻す。
fn per_thread(repo: &mut Repo) {
    repo.append("crates/sake/src/win/user32/mod.rs", "\npub struct _Old { pub metrics_threads: u32 }\n");
}

/// 自己試験: 標準のパレットの項目を手で書く。
fn hand_palette(repo: &mut Repo) {
    repo.edit(PALETTE_RS, |text| text.replace("include!(concat!(env!(\"OUT_DIR\"), \"/palette_table.rs\"));", "pub const DEFAULT_ENTRIES: [u32; 1] = [0];"));
}

/// 自己試験: 標準のオブジェクトを手で書いた表に戻す。
fn hand_stock(repo: &mut Repo) {
    repo.edit(GDI_RS, |text| text.replace("include!(concat!(env!(\"OUT_DIR\"), \"/stock_table.rs\"));", "const STOCK_GRAYS: [u8; 5] = [0xFF, 0xC0, 0x80, 0x40, 0x00];"));
}

/// 自己試験: LoadCursorA の結果を手で書く。
fn hand_icons(repo: &mut Repo) {
    repo.edit(ICONS_RS, |text| text.replace("include!(concat!(env!(\"OUT_DIR\"), \"/icons_table.rs\"));", "const LOADED_CURSORS: [(u32, Loaded); 1] = [(32512, Loaded::Shared)];"));
}

/// 自己試験: SystemParametersInfoA の結果を手で書く。
fn hand_spi(repo: &mut Repo) {
    repo.edit(SPI_RS, |text| text.replace("include!(concat!(env!(\"OUT_DIR\"), \"/spi_table.rs\"));", "const SPI_SIMPLE: [Simple; 0] = [];"));
}

/// 自己試験: SystemParametersInfoA だけの準備の状態を戻す。
fn own_spi_once(repo: &mut Repo) {
    repo.append(SPI_RS, "\npub struct SpiOnce;\n");
}

/// 自己試験: GetMonitorInfoA の作業の領域を手で書く。
fn hand_work_area(repo: &mut Repo) {
    repo.edit(MONITORS_RS, |text| text.replace("super::spi::work_area()", "Some(WORK_AREA)"));
    repo.append(MONITORS_RS, "\nconst WORK_AREA: Rect = Rect { left: 0, top: 0, right: 1024, bottom: 720 };\n");
}

/// 自己試験: OEM の写しを手で書く。
fn hand_oem(repo: &mut Repo) {
    repo.edit(OEM_RS, |text| text.replace("include!(concat!(env!(\"OUT_DIR\"), \"/oem_table.rs\"));", "static OEM_TO_CHAR: [u8; 256] = [0; 256];"));
}

/// 自己試験: 小文字を ASCII だけにする。
fn ascii_lower(repo: &mut Repo) {
    repo.edit(OEM_RS, |text| text.replace("use crate::win::kernel32::ctype::{lower, upper};", "use crate::win::kernel32::ctype::upper;\nfn lower(unit: u16) -> u16 { u8::try_from(unit).map_or(unit, |byte| u16::from(byte.to_ascii_lowercase())) }"));
}

/// 自己試験: 大文字の写しを ASCII だけにする (CharUpperA の 1252 の š・à なども実機は写す)。
fn ascii_upper(repo: &mut Repo) {
    repo.edit(OEM_RS, |text| text.replace("use crate::win::kernel32::ctype::{lower, upper};", "use crate::win::kernel32::ctype::lower;\nfn upper(unit: u16) -> u16 { u8::try_from(unit).map_or(unit, |byte| u16::from(byte.to_ascii_uppercase())) }"));
}

/// 自己試験: 書体の列挙の表を手で書く。
fn hand_fonts(repo: &mut Repo) {
    repo.edit(FONTLIST_RS, |text| text.replace("include!(concat!(env!(\"OUT_DIR\"), \"/fontlist_table.rs\"));", "static FONT_ROWS: [Listed; 0] = [];\nstatic FONT_LISTS: [(u8, &str, &[u16]); 0] = [];"));
}

pub(crate) const BREAKS: [fn(&mut Repo); 13] = [hand_fonts, hand_table, per_thread, hand_palette, hand_stock, hand_icons, hand_spi, own_spi_once, hand_work_area, guessed_prefix, hand_oem, ascii_lower, ascii_upper];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "measured-tables",
    kind: crate::Kind::Structure,
    about: "番号ごとの値の表 (GetSystemMetrics・GetDeviceCaps・標準のパレットとオブジェクト・アイコン・SystemParametersInfoA・OEM の写し・書体の列挙) は Windows 実機の出力から build.rs が作り、手で書いた表を置かない。一度だけの準備はプロセスごとで、前置きは測ったゲストが呼ぶ",
    check: measured_indices,
    breaks: &BREAKS,
};
