//! user32 のアトムを使う関数: ウィンドウのプロパティ (SetPropA・GetPropA・RemovePropA) と RegisterWindowMessageA。
//!
//! 全て Windows 実機 (guest/atoms.golden) で測った規則:
//! - プロパティはグローバルのアトム (kernel32 の表) で区別する。名前で付けると、名前のアトムを足し (呼ぶたびに参照の数が
//!   増える)、名前で外すと (在ったときだけ) 一つ減らす。名前で付けたプロパティのあるウィンドウを壊すと、プロパティ
//!   ごとに一つ減らす。アトム (MAKEINTATOM) で付けても参照の数は変えない。
//! - GetPropA は大文字と小文字を区別しない。表に無い名前は ERROR_FILE_NOT_FOUND で 0、表に在ってプロパティの無い
//!   名前と 0 のデータは最後のエラーを変えずに 0。RemovePropA は外したデータ (無ければ 0) を返す。
//! - 無いウィンドウの SetPropA・GetPropA は ERROR_INVALID_WINDOW_HANDLE で 0 (アトムは足さない)。
//! - RegisterWindowMessageA は 0xC000 以上の、同じ名前のグローバルのアトムとは違う番号を返し、大文字と小文字を区別
//!   しない名前に同じ番号を返す。空の名前は最後のエラーを変えずに 0。番号は user32 の表 (クラスのアトムと同じ表) から取る。

use sake_save::Save;
use crate::win::cases::User32Case;
use crate::win::abi::{self, Guest};
use crate::win::ctx::Ctx;
use crate::guest::Va;
use crate::win::handles::Handle as KernelHandle;
use crate::win::user32::User;
use super::api::window_or_fail;
use super::{Encoding, Hwnd, class_key};
use crate::end::End;
use crate::win::api::{Api, At, TRUE, unsupported};
use crate::win::kernel32::atoms::{Named, read_atom_name};
use crate::win::kernel32::folders::Chars;
use crate::win::error::WinError;
use crate::win::{Reply, access_violation};

/// プロパティと登録したメッセージ。
pub static APIS: [Api; 7] = [
    row!(User32, "SetPropA", set_prop_a),
    row!(User32, "GetPropA", get_prop_a),
    row!(User32, "RemovePropA", remove_prop_a),
    row!(User32, "RegisterWindowMessageA", register_window_message_a, crate::win::user32::frame::FirstUse::BOTH),
    row!(User32, "RegisterWindowMessageW", register_window_message_w),
    row!(User32, "RegisterClipboardFormatA", register_clipboard_format_a),
    row!(User32, "RegisterClipboardFormatW", register_clipboard_format_w),
];

/// 測った最も長い登録したメッセージの名前。
const MESSAGE_NAME_MAX: usize = 255;

/// ウィンドウの一つのプロパティ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Prop {
    /// 区別するアトム。
    #[save(1)]
    pub atom: u16,
    /// データ。
    #[save(2)]
    pub data: u32,
    /// 名前で付けたことがある (壊すときにグローバルのアトムの参照の数を一つ減らす)。
    #[save(3)]
    pub named: bool,
}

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

/// プロパティの名前の引数の読み方。
enum Key {
    /// MAKEINTATOM で渡したアトム。
    Atom(u16),
    /// 名前。
    Text(Vec<u16>),
    /// 名前を読めなかったときの access violation の答え。
    Raise(Reply),
}

/// # 契約
/// - 拒む: MAKEINTATOM(0)、整数のアトムの形の名前、名前の誤り、[`read_atom_name`] の拒む名前なら `api` の `Unsupported`
/// - 後: MAKEINTATOM はアトム、他は名前 @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Key, End>)]
fn key(ctx: &mut Ctx<'_, '_, User>, api: &'static str, addr: u32) -> Result<Key, End> {
    if let Ok(atom) = u16::try_from(addr) {
        if atom == 0 {
            return Err(unsupported(api, User32Case::PropertyAtomZero));
        }
        return Ok(Key::Atom(atom));
    }
    let at = ctx.at();
    let code_page = ctx.core().code_page;
    match read_atom_name(ctx.process(), ctx.env(), api, addr, (Chars::Ansi, code_page))? {
        Err(fault) => Ok(Key::Raise(Reply::Raise(access_violation(at.eip, fault)))),
        Ok(Named::Text(text)) => Ok(Key::Text(text)),
        Ok(Named::Null | Named::Integer(_) | Named::Reserved | Named::ReservedText | Named::Empty | Named::Long) => Err(unsupported(api, User32Case::IntAtomOrInvalidPropName)),
    }
}

/// SetPropA。
///
/// # 契約
/// - 拒む: [`key`] の拒む名前、アトムの番号が尽きれば `End`
/// - 後: 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。名前ならグローバルのアトムを足し、そのアトムのプロパティのデータを置き換えるか足して TRUE (最後のエラーは変えない) @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va, KernelHandle)) -> Result<Reply, End>)]
fn set_prop_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, name, data): (Hwnd, Va, KernelHandle)) -> Result<Reply, End> {
    const API: &str = "SetPropA";
    if let Err(reply) = window_or_fail(ctx, hwnd.0, 0)? {
        return Ok(reply);
    }
    let (atom, named) = match key(ctx, API, name.get())? {
        Key::Atom(atom) => (atom, false),
        Key::Text(text) => (super::needs::add_atom(ctx, &text).ok_or(unsupported(API, User32Case::AtomsExhausted))?, true),
        Key::Raise(reply) => return Ok(reply),
    };
    let window = ctx.dll_mut().windows.get_mut(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?;
    match window.props.iter_mut().find(|prop| prop.atom == atom) {
        Some(prop) => {
            prop.data = data.0;
            prop.named |= named;
        }
        None => window.props.push(Prop { atom, data: data.0, named }),
    }
    Ok(Reply::Return(TRUE))
}

/// GetPropA。
///
/// # 契約
/// - 拒む: [`key`] の拒む名前なら `End`
/// - 後: 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。表に無い名前は ERROR_FILE_NOT_FOUND で 0。他はそのアトムのプロパティのデータ (無ければ 0。最後のエラーは変えない)。コンボボックスの開く一覧はプロパティの無いウィンドウ @test(the_atoms_scenario_translated_matches_windows) @test(sake::guests qlieconf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va)) -> Result<Reply, End>)]
fn get_prop_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, name): (Hwnd, Va)) -> Result<Reply, End> {
    const API: &str = "GetPropA";
    // コンボボックスの開く一覧は本当のウィンドウで、ゲストの付けたプロパティを持たない。
    let props = if super::inherited::is_list(ctx.dll(), hwnd) { Vec::new() } else {
        match window_or_fail(ctx, hwnd.0, 0)? {
            Ok(window) => window.props.clone(),
            Err(reply) => return Ok(reply),
        }
    };
    let atom = match key(ctx, API, name.get())? {
        Key::Atom(atom) => atom,
        Key::Text(text) => match super::needs::find_atom(ctx, &text) {
            Some(atom) => atom,
            None => return ctx.fail(WinError::FILE_NOT_FOUND, 0),
        },
        Key::Raise(reply) => return Ok(reply),
    };
    let data = props.iter().find(|prop| prop.atom == atom).map_or(0, |prop| prop.data);
    Ok(Reply::Return(data))
}

/// RemovePropA。
///
/// # 契約
/// - 拒む: 無いウィンドウ、[`key`] の拒む名前、表に無い名前、アトムで付けたプロパティを名前で外すこと、名前で付けたプロパティをアトムで外すことなら `End`
/// - 後: そのアトムのプロパティを外してデータを返す (無ければ 0。最後のエラーは変えない)。名前で外したならグローバルのアトムの参照の数を一つ減らす @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va)) -> Result<Reply, End>)]
fn remove_prop_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, name): (Hwnd, Va)) -> Result<Reply, End> {
    const API: &str = "RemovePropA";
    if ctx.dll().window(hwnd.0).is_none() {
        return Err(unsupported(API, User32Case::MissingWindow));
    }
    let (atom, by_name) = match key(ctx, API, name.get())? {
        Key::Atom(atom) => (atom, false),
        Key::Text(text) => (super::needs::find_atom(ctx, &text).ok_or(unsupported(API, User32Case::NameNotInTable))?, true),
        Key::Raise(reply) => return Ok(reply),
    };
    let window = ctx.dll_mut().windows.get_mut(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?;
    let Some(index) = window.props.iter().position(|prop| prop.atom == atom) else {
        return Ok(Reply::Return(0));
    };
    let removed = window.props.remove(index);
    if removed.named != by_name {
        return Err(unsupported(API, User32Case::RemovePropOtherNameForm));
    }
    if by_name {
        super::needs::delete_atom(ctx, atom);
    }
    Ok(Reply::Return(removed.data))
}

/// 壊したウィンドウのプロパティのうち、名前で付けたものの分だけグローバルのアトムの参照の数を減らす。
///
/// # 契約
/// - 後: 名前で付けたプロパティごとに、そのアトムの参照の数を一つ減らす @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: atoms
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&mut crate::win::kernel32::atoms::Atoms, &[Prop]))]
pub(crate) fn release_props(atoms: &mut crate::win::kernel32::atoms::Atoms, props: &[Prop]) {
    for prop in props {
        if prop.named {
            atoms.delete(prop.atom);
        }
    }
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
