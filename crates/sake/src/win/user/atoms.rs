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

use super::api::{name, window_or_fail};
use super::{Hwnd, class_key};
use crate::end::End;
use crate::win::api::{Api, At, TRUE, api, unsupported};
use crate::win::atoms::{Named, read_atom_name};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows};

/// プロパティと登録したメッセージ。
pub static APIS: [Api; 5] = [
    api!("user32", "SetPropA", set_prop_a, 3),
    api!("user32", "GetPropA", get_prop_a, 2),
    api!("user32", "RemovePropA", remove_prop_a, 2),
    api!("user32", "RegisterWindowMessageA", register_window_message_a, 1),
    api!("user32", "RegisterClipboardFormatA", register_clipboard_format_a, 1),
];

/// 測った最も長い登録したメッセージの名前。
const MESSAGE_NAME_MAX: usize = 255;

/// ウィンドウの一つのプロパティ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prop {
    /// 区別するアトム。
    pub atom: u16,
    /// データ。
    pub data: u32,
    /// 名前で付けたことがある (壊すときにグローバルのアトムの参照の数を一つ減らす)。
    pub named: bool,
}

/// プロパティの名前の引数の読み方。
enum Key {
    /// MAKEINTATOM で渡したアトム。
    Atom(u16),
    /// 名前。
    Text(Vec<u8>),
    /// 名前を読めなかったときの access violation の答え。
    Raise(Reply),
}

/// # 契約
/// - 前: なし
/// - 拒む: MAKEINTATOM(0)、整数のアトムの形の名前、名前の誤り、[`read_atom_name`] の拒む名前なら `api` の `Unsupported`
/// - 後: MAKEINTATOM はアトム、他は名前 @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読む途中で止まる
fn key(win: &Windows, env: &mut Env<'_>, at: At, api: &'static str, addr: u32) -> Result<Key, End> {
    if let Ok(atom) = u16::try_from(addr) {
        if atom == 0 {
            return Err(unsupported(api, "MAKEINTATOM(0) のプロパティ"));
        }
        return Ok(Key::Atom(atom));
    }
    match read_atom_name(win, env, at, api, addr)? {
        Named::Text(text) => Ok(Key::Text(text)),
        Named::Raise(reply) => Ok(Key::Raise(reply)),
        Named::Null | Named::Integer(_) | Named::Fail(_) => Err(unsupported(api, "整数のアトムの形か誤りのあるプロパティの名前")),
    }
}

/// SetPropA。
///
/// # 契約
/// - 前: なし
/// - 拒む: [`key`] の拒む名前、アトムの番号が尽きれば `End`
/// - 後: 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。名前ならグローバルのアトムを足し、そのアトムのプロパティのデータを置き換えるか足して TRUE (最後のエラーは変えない) @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: env, win.atoms, win.user
/// - 失敗: 変えうる env — 名前を読むか最後のエラーを書く途中で止まる
fn set_prop_a(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, name, data]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "SetPropA";
    if let Err(reply) = window_or_fail(win, env, at, hwnd, 0)? {
        return Ok(reply);
    }
    let (atom, named) = match key(win, env, at, API, name)? {
        Key::Atom(atom) => (atom, false),
        Key::Text(text) => (win.atoms.add(&text).ok_or(unsupported(API, "アトムの番号か参照の数が尽きた"))?, true),
        Key::Raise(reply) => return Ok(reply),
    };
    if !win.user.windows.contains_key(&Hwnd(hwnd)) {
        return Ok(win.fail(env, at.thread, WinError::INVALID_WINDOW_HANDLE, 0)?);
    }
    let window = win.user.windows.get_mut(&Hwnd(hwnd)).ok_or(crate::win::state("ウィンドウが無い"))?;
    match window.props.iter_mut().find(|prop| prop.atom == atom) {
        Some(prop) => {
            prop.data = data;
            prop.named |= named;
        }
        None => window.props.push(Prop { atom, data, named }),
    }
    Ok(Reply::Return(TRUE))
}

/// GetPropA。
///
/// # 契約
/// - 前: なし
/// - 拒む: [`key`] の拒む名前なら `End`
/// - 後: 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。表に無い名前は ERROR_FILE_NOT_FOUND で 0。他はそのアトムのプロパティのデータ (無ければ 0。最後のエラーは変えない) @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読むか最後のエラーを書く途中で止まる
fn get_prop_a(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, name]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "GetPropA";
    let props = match window_or_fail(win, env, at, hwnd, 0)? {
        Ok(window) => window.props.clone(),
        Err(reply) => return Ok(reply),
    };
    let atom = match key(win, env, at, API, name)? {
        Key::Atom(atom) => atom,
        Key::Text(text) => match win.atoms.find(&text) {
            Some(atom) => atom,
            None => return win.fail(env, at.thread, WinError::FILE_NOT_FOUND, 0),
        },
        Key::Raise(reply) => return Ok(reply),
    };
    let data = props.iter().find(|prop| prop.atom == atom).map_or(0, |prop| prop.data);
    Ok(Reply::Return(data))
}

/// RemovePropA。
///
/// # 契約
/// - 前: なし
/// - 拒む: 無いウィンドウ、[`key`] の拒む名前、表に無い名前、アトムで付けたプロパティを名前で外すこと、名前で付けたプロパティをアトムで外すことなら `End`
/// - 後: そのアトムのプロパティを外してデータを返す (無ければ 0。最後のエラーは変えない)。名前で外したならグローバルのアトムの参照の数を一つ減らす @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: env, win.atoms, win.user
/// - 失敗: 変えうる env — 名前を読む途中で止まる
fn remove_prop_a(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, name]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "RemovePropA";
    if win.user.window(hwnd).is_none() {
        return Ok(win.fail(env, at.thread, WinError::INVALID_WINDOW_HANDLE, 0)?);
    }
    let (atom, by_name) = match key(win, env, at, API, name)? {
        Key::Atom(atom) => (atom, false),
        Key::Text(text) => (win.atoms.find(&text).ok_or(unsupported(API, "表に無い名前"))?, true),
        Key::Raise(reply) => return Ok(reply),
    };
    let window = win.user.windows.get_mut(&Hwnd(hwnd)).ok_or(crate::win::state("確かめた後でウィンドウが無い"))?;
    let Some(index) = window.props.iter().position(|prop| prop.atom == atom) else {
        return Ok(Reply::Return(0));
    };
    let removed = window.props.remove(index);
    if removed.named != by_name {
        return Err(unsupported(API, "付けたときと違う形の名前で外すプロパティ"));
    }
    if by_name {
        win.atoms.delete(atom);
    }
    Ok(Reply::Return(removed.data))
}

/// 壊したウィンドウのプロパティのうち、名前で付けたものの分だけグローバルのアトムの参照の数を減らす。
///
/// # 契約
/// - 前: なし
/// - 後: 名前で付けたプロパティごとに、そのアトムの参照の数を一つ減らす @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: win.atoms
pub(crate) fn release_props(win: &mut Windows, props: &[Prop]) {
    for prop in props {
        if prop.named {
            win.atoms.delete(prop.atom);
        }
    }
}

/// RegisterWindowMessageA。
///
/// # 契約
/// - 前: なし
/// - 拒む: MAKEINTATOM、256 バイトを超えるか ASCII でない名前、クラスと同じ名前なら `End`。番号が尽きれば `Limit`
/// - 後: 空の名前は 0 (最後のエラーは変えない)。大文字と小文字を区別しない同じ名前には同じ番号、新しい名前には user32 の表の新しい番号 @test(the_atoms_scenario_translated_matches_windows)
/// - 変える: env, win.user
/// - 失敗: 変えうる env — 名前を読む途中で止まる
fn register_window_message_a(win: &mut Windows, env: &mut Env<'_>, at: At, [text]: [u32; 1]) -> Result<Reply, End> {
    register_name("RegisterWindowMessageA", win, env, at, text)
}

/// RegisterClipboardFormatA。実機 (guest/delphiapp.golden) では RegisterWindowMessageA と同じ表で、同じ名前には同じ番号、
/// 空の名前は最後のエラーを変えずに 0。
///
/// # 契約
/// - 前: なし
/// - 拒む: RegisterWindowMessageA と同じ
/// - 後: RegisterWindowMessageA と同じ番号 @test(the_delphiapp_scenario_translated_matches_windows)
/// - 変える: env, win.user
/// - 失敗: 変えうる env — 名前を読む途中で止まる
fn register_clipboard_format_a(win: &mut Windows, env: &mut Env<'_>, at: At, [text]: [u32; 1]) -> Result<Reply, End> {
    register_name("RegisterClipboardFormatA", win, env, at, text)
}

/// RegisterWindowMessageA と RegisterClipboardFormatA の共通の登録。
///
/// # 契約
/// - 前: なし
/// - 拒む: MAKEINTATOM、256 バイトを超えるか ASCII でない名前、クラスと同じ名前なら `End`。番号が尽きれば `Limit`
/// - 後: 空の名前は 0 (最後のエラーは変えない)。大文字と小文字を区別しない同じ名前には同じ番号、新しい名前には user32 の表の新しい番号 @test(the_atoms_scenario_translated_matches_windows) @test(the_delphiapp_scenario_translated_matches_windows)
/// - 変える: env, win.user
/// - 失敗: 変えうる env — 名前を読む途中で止まる
fn register_name(api: &'static str, win: &mut Windows, env: &mut Env<'_>, at: At, text: u32) -> Result<Reply, End> {
    let text = match name(win, env, at, api, text)? {
        Ok(Ok(text)) => text,
        Ok(Err(_)) => return Err(unsupported(api, "MAKEINTATOM の名前")),
        Err(reply) => return Ok(reply),
    };
    if text.is_empty() {
        return Ok(Reply::Return(0));
    }
    // 実機は長い名前を ERROR_MORE_DATA で 0 とし、ASCII 外の名前も通す (membad プローブの regmsg.*)。
    if text.len() > MESSAGE_NAME_MAX {
        return Ok(win.fail(env, at.thread, WinError::MORE_DATA, 0)?);
    }
    let key = class_key(&text);
    if let Some(&atom) = win.user.messages.get(&key) {
        return Ok(Reply::Return(u32::from(atom)));
    }
    if win.user.classes.values().any(|class| class.key == key) {
        return Err(unsupported(api, "クラスと同じ名前"));
    }
    let atom = win.user.take_atom().ok_or(End::Limit(kome::Resource::HostMemory))?;
    win.user.messages.insert(key, atom);
    Ok(Reply::Return(u32::from(atom)))
}
