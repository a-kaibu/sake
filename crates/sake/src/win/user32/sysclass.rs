//! システムのクラスの登録の中身 (GetClassInfoA)。
//!
//! Windows 実機 (guest/sysclass.golden) で測った決まり: user32 のクラスはいつも、comctl32 のクラスは InitCommonControlsEx で種類を登録した後に在る。
//! どのモジュールで問うても見つかり、WNDCLASSA のモジュールは問うたもの、名前は問うた番地になる。名前は大文字と小文字を区別しない。
//! アイコンとメニューとクラスの追加のバイトは無い。

use crate::end::End;
use crate::win::api::{Dll, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use super::control::{COMBO_PROC, CONTROL_PROC, SystemClass};

/// タブの手続きの名前 (sake.dll の表の行、win/crt/userland.rs)。
const TAB_PROC: &str = "TabProc";
/// IDC_ARROW・IDC_IBEAM。
const IDC_ARROW: u32 = 32512;
const IDC_IBEAM: u32 = 32513;
/// COLOR_BTNFACE + 1 (背景のブラシの番号)。
const BTNFACE_BACKGROUND: u32 = 0x10;
/// InitCommonControlsEx の種類 (ICC_BAR_CLASSES・ICC_TAB_CLASSES・ICC_UPDOWN_CLASS)。
const ICC_BAR_CLASSES: u32 = 0x0004;
const ICC_TAB_CLASSES: u32 = 0x0008;
const ICC_UPDOWN_CLASS: u32 = 0x0010;

/// GetClassInfoA で問えるシステムのクラスの登録の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SystemInfo {
    /// アトム (GetClassInfoA の答え)。
    atom: u16,
    /// CS_* の様式。
    style: u32,
    /// ウィンドウごとの追加のバイト数。
    window_extra: u32,
    /// クラスのカーソルの番号。
    cursor: u32,
    /// 背景のブラシ。
    background: u32,
    /// 手続きの名前 (sake.dll の表の行)。
    proc: &'static str,
    /// クラスを登録する InitCommonControlsEx の種類 (0 は user32 のクラス)。
    control: u32,
}

/// 名前 `key` (大文字にした名前) のシステムのクラスの登録の中身。
///
/// # 契約
/// - 拒む: 測ったクラスの名前でなければ `None`
/// - 後: 測った様式・追加のバイト数・カーソル・背景 @test(sake::guests sysclass::the_default_host_matches_windows) @kani(user_system_class_info)
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<SystemInfo>)]
pub(super) const fn system_info(key: &[u8]) -> Option<SystemInfo> {
    let plain = SystemInfo { atom: 0, style: 0x88, window_extra: 8, cursor: IDC_ARROW, background: 0, proc: CONTROL_PROC, control: 0 };
    let common = SystemInfo { atom: 0, style: 0x4000, window_extra: 4, cursor: IDC_ARROW, background: BTNFACE_BACKGROUND, proc: CONTROL_PROC, control: 0 };
    Some(match key {
        b"BUTTON" => SystemInfo { atom: known(SystemClass::Button), style: 0x8B, ..plain },
        b"COMBOBOX" => SystemInfo { atom: known(SystemClass::ComboBox), style: 0x8B, proc: COMBO_PROC, ..plain },
        b"EDIT" => SystemInfo { atom: known(SystemClass::Edit), cursor: IDC_IBEAM, ..plain },
        b"LISTBOX" => SystemInfo { atom: 0x8083, ..plain },
        b"SCROLLBAR" => SystemInfo { atom: 0x8084, window_extra: 0x50, ..plain },
        b"STATIC" => SystemInfo { atom: known(SystemClass::Static), ..plain },
        b"SYSTABCONTROL32" => SystemInfo { atom: 0x80A1, style: 0x400B, proc: TAB_PROC, control: ICC_TAB_CLASSES, ..common },
        b"MSCTLS_TRACKBAR32" => SystemInfo { atom: 0x80A2, control: ICC_BAR_CLASSES, ..common },
        b"MSCTLS_UPDOWN32" => SystemInfo { atom: 0x80A3, style: 0x4003, control: ICC_UPDOWN_CLASS, ..common },
        _ => return None,
    })
}

/// 決まったアトムのあるシステムのクラスのアトム。
///
/// # 契約
/// - 後: [`SystemClass::atom`] の値、決まったアトムの無いクラスは 0 @kani(user_system_class_info)
///
/// 篩型で絞らない: アトムはどの値でも (写すだけ)
#[flux_rs::spec(fn(SystemClass) -> u16)]
const fn known(class: SystemClass) -> u16 {
    match class.atom() {
        Some(atom) => atom,
        None => 0,
    }
}

/// Windows に在るが、登録の中身を測っていないクラス (大文字にした名前)。
const UNMEASURED: [&[u8]; 20] = [
    b"MDICLIENT", b"COMBOLBOX", b"#32770", b"#32768", b"IME", b"SYSLISTVIEW32", b"SYSTREEVIEW32", b"SYSHEADER32", b"TOOLBARWINDOW32", b"MSCTLS_STATUSBAR32",
    b"MSCTLS_PROGRESS32", b"MSCTLS_HOTKEY32", b"TOOLTIPS_CLASS32", b"SYSANIMATE32", b"SYSDATETIMEPICK32", b"SYSMONTHCAL32", b"SYSIPADDRESS32", b"SYSPAGER",
    b"REBARWINDOW32", b"COMBOBOXEX32",
];

/// 名前 `key` (大文字にした名前) のシステムのクラスの、GetClassInfoA の答えと WNDCLASSA の 10 語 (モジュール `instance`、名前の番地 `name`)。
///
/// # 契約
/// - 拒む: Windows に在るのに登録の中身を測っていないクラスと、まだ InitCommonControlsEx で登録していない comctl32 のクラスは `End`。手続きの入口が尽きれば内部の不変条件の違反
/// - 後: 在ればアトムと 10 語、システムのクラスでなければ `None` @test(sake::guests sysclass::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 手続きの入口を足した後で止まる
///
/// 篩型で絞らない: 番号はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, &[u8], u32, u32) -> Result<Option<(u16, [u32; 10])>, End>)]
pub(super) fn fields(ctx: &mut Ctx<'_, '_, User>, api: &'static str, key: &[u8], instance: u32, name: u32) -> Result<Option<(u16, [u32; 10])>, End> {
    let Some(info) = system_info(key) else {
        return if UNMEASURED.contains(&key) { Err(unsupported(api, User32Case::UnmeasuredSystemClassInfo)) } else { Ok(None) };
    };
    if info.control & super::needs::common_controls(ctx) != info.control {
        return Err(unsupported(api, User32Case::UnmeasuredSystemClassInfo));
    }
    let proc_addr = super::needs::api_gate(ctx, Dll::Sake, info.proc)?;
    Ok(Some((info.atom, [info.style, proc_addr, 0, info.window_extra, instance, 0, super::icons::system_cursor(info.cursor), info.background, 0, name])))
}

#[cfg(kani)]
mod proofs;
