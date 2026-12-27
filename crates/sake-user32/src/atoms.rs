//! user32 の表の番号を使う関数: RegisterWindowMessageA・W と RegisterClipboardFormatA・W。ウィンドウのプロパティは [`super::props`]。
//!
//! 全て Windows 実機 (guest/atoms.golden) で測った規則:
//! - RegisterWindowMessageA は 0xC000 以上の、同じ名前のグローバルのアトムとは違う番号を返し、大文字と小文字を区別
//!   しない名前に同じ番号を返す。空の名前は最後のエラーを変えずに 0。番号は user32 の表 (クラスのアトムと同じ表) から取る。

use sake_save::Save;
use crate::cases::User32Case;
use sake::win::abi::{self, Guest};
use sake::win::ctx::Ctx;
use sake::guest::Va;
use crate::User;
use super::{Encoding, class_key};
use sake::end::End;
use sake::win::api::{Api, At, unsupported};
use sake::win::{Reply, access_violation};

/// 登録したメッセージとクリップボードの形式。
pub static APIS: [Api; 4] = [
    row!(User32, "RegisterWindowMessageA", register_window_message_a, crate::frame::FirstUse::BOTH),
    row!(User32, "RegisterWindowMessageW", portable register_window_message_w, crate::frame::FirstUse::BOTH),
    row!(User32, "RegisterClipboardFormatA", register_clipboard_format_a),
    row!(User32, "RegisterClipboardFormatW", portable register_clipboard_format_w),
];

/// 測った最も長い登録したメッセージの名前。
const MESSAGE_NAME_MAX: usize = 255;

/// 登録したメッセージかクリップボードの形式。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Registered {
    /// 番号。
    #[save(1)]
    atom: u16,
    /// 最初に登録したときの名前。
    #[save(2)]
    name: Vec<u8>,
}

/// 登録した番号 `atom` の名前。
///
/// # 契約
/// - 拒む: 登録していない番号なら `None`
/// - 後: 最初に登録したときの名前 @test(sake::guests clipboard::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(super) fn registered_name(user: &User, atom: u32) -> Option<&[u8]> {
    for registered in user.messages.values() {
        if u32::from(registered.atom) == atom {
            return Some(&registered.name);
        }
    }
    None
}

/// user32 の表 (クラスと登録したメッセージの番号) の次の番号と、その次に覚える値。`next` は覚えた値 (0 はまだ一つも取っていない)。
///
/// # 契約
/// - 前: `next` は 0 か [`super::FIRST_ATOM`] 以上 @caller
/// - 拒む: 0xFFFF まで取り終えれば `None` @kani(user_next_atom)
/// - 後: 最初は [`super::FIRST_ATOM`]、次からは前の番号の次。覚える値はその番号の次 @kani(user_next_atom) @test(sake::guests msgwide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (あふれは `None`)
pub(super) const fn next_atom(next: u16) -> Option<(u16, u16)> {
    let atom = if next == 0 { super::FIRST_ATOM } else { next };
    match atom.checked_add(1) {
        Some(following) => Some((atom, following)),
        None => None,
    }
}

/// RegisterWindowMessageA。
///
/// # 契約
/// - 拒む: MAKEINTATOM、256 バイトを超えるか ASCII でない名前、クラスと同じ名前なら `End`。番号が尽きれば `Limit`
/// - 後: 空の名前は 0 (最後のエラーは変えない)。大文字と小文字を区別しない同じ名前には同じ番号、新しい名前には user32 の表の新しい番号 @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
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
/// - 後: RegisterWindowMessageA と同じ番号 @test(the_delphiapp_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn register_clipboard_format_a(ctx: &mut Ctx<'_, '_, User>, (text,): (Va,)) -> Result<Reply, End> {
    let at = ctx.at();
    register_name("RegisterClipboardFormatA", Encoding::Ansi, ctx, at, text.get())
}

/// RegisterWindowMessageA・RegisterWindowMessageW・RegisterClipboardFormatA の共通の登録。
///
/// # 契約
/// - 拒む: MAKEINTATOM、256 バイトを超えるか ASCII でない名前、クラスと同じ名前なら `End`。番号が尽きれば `Limit`
/// - 後: 空の名前は 0 (最後のエラーは変えない)。大文字と小文字を区別しない同じ名前には同じ番号、新しい名前には user32 の表の新しい番号 @test(the_atoms_scenario_translated_matches_windows) @test(the_delphiapp_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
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
/// - 後: 空の名前は 0 (最後のエラーは変えない)。大文字と小文字を区別しない同じ名前には同じ番号、新しい名前には user32 の表の新しい番号 @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 名前はどの長さでも (長さは中で確かめる)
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
/// - 後: 大文字と小文字を区別しない同じ名前には同じ番号、新しい名前には user32 の表の新しい番号 @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 名前はどの長さでも (長さは中で確かめる)
#[flux_rs::spec(fn(&str, &mut Ctx<User>, Vec<u8>) -> Result<u32, End>)]
pub(super) fn message_number(api: &'static str, ctx: &mut Ctx<'_, '_, User>, text: Vec<u8>) -> Result<u32, End> {
    if text.len() > MESSAGE_NAME_MAX || !text.is_ascii() {
        return Err(unsupported(api, User32Case::NameOver255BytesOrNonAscii));
    }
    let key = class_key(text.clone());
    if let Some(registered) = ctx.dll().messages.get(&key) {
        return Ok(u32::from(registered.atom));
    }
    if ctx.dll().local.classes.values().any(|class| *class.key == *key) {
        return Err(unsupported(api, User32Case::ClassNameSameAsWindow));
    }
    let atom = ctx.dll_mut().take_atom().ok_or(End::Limit(kome::Resource::HostMemory))?;
    ctx.dll_mut().messages.insert(key, Registered { atom, name: text });
    Ok(u32::from(atom))
}
