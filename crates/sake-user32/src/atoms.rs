//! user32 の表の番号を使う関数: RegisterWindowMessageA・W と RegisterClipboardFormatA・W。ウィンドウのプロパティは [`super::props`]。
//!
//! 全て Windows 実機 (guest/atoms.golden) で測った規則:
//! - RegisterWindowMessageA は 0xC000 以上の、同じ名前のグローバルのアトムとは違う番号を返し、大文字と小文字を区別
//!   しない名前に同じ番号を返す。空の名前は最後のエラーを変えずに 0。番号は user32 の表 (クラスのアトムと同じ表) から取る。

use crate::User;
use crate::cases::User32Case;
use sake::win::abi::{self, Guest};
use sake::win::ctx::Ctx;
use sake::guest::Va;
use super::{Encoding, class_key};
use sake::end::End;
use sake::win::api::{Api, At, unsupported};
use sake::win::{Reply, access_violation};

/// 登録したメッセージとクリップボードの形式。
pub static APIS: [Api; 4] = [
    row!(User32, "RegisterWindowMessageA", register_window_message_a, crate::frame::FirstUse::BOTH),
    row!(User32, "RegisterWindowMessageW", portable register_window_message_w, crate::frame::FirstUse::BOTH),
    row!(User32, "RegisterClipboardFormatA", register_clipboard_format_a),
    row!(User32, "RegisterClipboardFormatW", portable register_clipboard_format_w, crate::frame::FirstUse::SIZED),
];

/// 測った最も長い登録したメッセージの名前。
const MESSAGE_NAME_MAX: usize = 255;

/// RegisterWindowMessageA。
///
/// # 契約
/// - 拒む: MAKEINTATOM、256 バイトを超えるか ASCII でない名前、クラスと同じ名前なら `End`。番号が尽きれば `Limit`
/// - 後: 空の名前は 0 (最後のエラーは変えない)。大文字と小文字を区別しない同じ名前には同じ番号、新しい名前には user32 の表の新しい番号 @test(sake::translated guest::atoms::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn register_window_message_a(ctx: &mut Ctx<'_, '_, User>, (text,): (Va,)) -> Result<Reply, End> {
    let at = ctx.at();
    register_name("RegisterWindowMessageA", Encoding::Ansi, ctx, at, text.get())
}

/// RegisterWindowMessageW。
///
/// # 契約
/// - 拒む: [`register_name`] の拒むもの
/// - 後: 名前の表は RegisterWindowMessageA と同じで、同じ名前には同じ番号。空の名前は最後のエラーを変えずに 0 @test(sake::guests msgwide::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn register_window_message_w(ctx: &mut Ctx<'_, '_, User>, (text,): (Va,)) -> Result<Reply, End> {
    let at = ctx.at();
    register_name("RegisterWindowMessageW", Encoding::Wide, ctx, at, text.get())
}

/// RegisterClipboardFormatA。実機 (guest/delphiapp.golden) では RegisterWindowMessageA と同じ表で、同じ名前には同じ番号、
/// 空の名前は最後のエラーを変えずに 0。
///
/// # 契約
/// - 拒む: RegisterWindowMessageA と同じ
/// - 後: RegisterWindowMessageA と同じ番号 @test(sake::translated guest::delphiapp::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn register_clipboard_format_a(ctx: &mut Ctx<'_, '_, User>, (text,): (Va,)) -> Result<Reply, End> {
    let at = ctx.at();
    register_name("RegisterClipboardFormatA", Encoding::Ansi, ctx, at, text.get())
}

/// RegisterWindowMessageA・RegisterWindowMessageW・RegisterClipboardFormatA の共通の登録。
///
/// # 契約
/// - 拒む: MAKEINTATOM、256 バイトを超えるか ASCII でない名前、クラスと同じ名前なら `End`。番号が尽きれば `Limit`
/// - 後: 空の名前は 0 (最後のエラーは変えない)。大文字と小文字を区別しない同じ名前には同じ番号、新しい名前には user32 の表の新しい番号 @test(sake::translated guest::atoms::the_translated_run_matches_windows) @test(sake::translated guest::delphiapp::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&str, Encoding, &mut Ctx<User>, At, u32) -> Result<Reply, End>)]
fn register_name(api: &'static str, encoding: Encoding, ctx: &mut Ctx<'_, '_, User>, _at: At, text: u32) -> Result<Reply, End> {
    let text = match super::class::class_name(ctx, api, encoding, text)? {
        Ok(Ok(text)) => text,
        Ok(Err(_)) => return Err(unsupported(api, User32Case::IntAtomName)),
        Err(reply) => return Ok(reply),
    };
    register_text(api, ctx, text)
}

/// RegisterClipboardFormatW。RegisterClipboardFormatA と同じ表で、同じ名前には同じ番号。
///
/// # 契約
/// - 拒む: MAKEINTATOM、終わりの 0 を含めて 256 語を超えるか ASCII でない名前、クラスと同じ名前なら `End`。番号が尽きれば `Limit`
/// - 後: 名前を ASCII のバイトにした [`register_text`]。読めなければ access violation @test(sake::guests clipboard::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn register_clipboard_format_w(ctx: &mut Ctx<'_, '_, User>, (text,): (Va,)) -> Result<Reply, End> {
    const API: &str = "RegisterClipboardFormatW";
    if text.get() >> 16 == 0 {
        return Err(unsupported(API, User32Case::IntAtomName));
    }
    let at = ctx.at();
    let name = match abi::read_wide(ctx.process(), ctx.env(), text, MESSAGE_NAME_MAX.saturating_add(1)).or_fault()? {
        Ok(name) => name.and_then(|name| name.ascii()).ok_or(unsupported(API, User32Case::NameOver255BytesOrNonAscii))?,
        Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
    };
    register_text(API, ctx, name)
}

/// 読んだ名前の登録。
///
/// # 契約
/// - 拒む: 255 バイトを超えるか ASCII でない名前、クラスと同じ名前なら `End`。番号が尽きれば `Limit`
/// - 後: 空の名前は 0 (最後のエラーは変えない)。大文字と小文字を区別しない同じ名前には同じ番号、新しい名前には user32 の表の新しい番号 @test(sake::translated guest::atoms::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&str, &mut Ctx<User>, Vec<u8>) -> Result<Reply, End>)]
fn register_text(api: &'static str, ctx: &mut Ctx<'_, '_, User>, text: Vec<u8>) -> Result<Reply, End> {
    if text.is_empty() {
        return Ok(Reply::Return(0));
    }
    message_number(api, ctx, text).map(Reply::Return)
}

/// 名前 `text` の、user32 の表の番号。
///
/// # 契約
/// - 拒む: 255 バイトを超えるか ASCII でない名前、クラスと同じ名前なら `End`。番号が尽きれば `Limit`
/// - 後: 大文字と小文字を区別しない同じ名前には同じ番号、新しい名前には user32 の表の新しい番号 @test(sake::translated guest::atoms::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&str, &mut Ctx<User>, Vec<u8>) -> Result<u32, End>)]
pub(super) fn message_number(api: &'static str, ctx: &mut Ctx<'_, '_, User>, text: Vec<u8>) -> Result<u32, End> {
    if text.len() > MESSAGE_NAME_MAX || !text.is_ascii() {
        return Err(unsupported(api, User32Case::NameOver255BytesOrNonAscii));
    }
    let key = class_key(text.clone());
    if let Some(atom) = ctx.dll().atoms.message(&key) {
        return Ok(u32::from(atom));
    }
    if ctx.dll().local.classes.values().any(|class| *class.key == *key) {
        return Err(unsupported(api, User32Case::ClassNameSameAsWindow));
    }
    let atom = ctx.dll_mut().atoms.register(key, text).ok_or(End::Limit(kome::Resource::HostMemory))?;
    Ok(u32::from(atom))
}
