//! SetPropA・SetPropW・GetPropA・GetPropW・RemovePropA・RemovePropW。
//!
//! Windows 実機 (guest/atoms.golden・guest/propwide.golden) で測った規則。A 版と W 版は、名前の文字の形のほかは同じ:
//! - プロパティはグローバルのアトム (kernel32 の表) で区別する。名前で付けると名前のアトムを足し (呼ぶたびに参照の数が増える)、
//!   外すときは、名前で指したか、名前で付けたプロパティなら一つ減らす (在ったときだけ)。名前で付けたプロパティのあるウィンドウを
//!   壊すと、プロパティごとに一つ減らす。アトム (MAKEINTATOM。表に無い番号でもよい) で付けても参照の数は変えない。"#4660" の形の
//!   名前は、その数のアトムと同じ。
//! - 名前は大文字と小文字を区別しない。データの無いプロパティは 0 で、0 のデータと区別できない。どちらも最後のエラーを変えない。
//! - 表に無い名前を読むと ERROR_FILE_NOT_FOUND、空の名前は ERROR_INVALID_NAME、255 文字を超える名前と "#0" の形は
//!   ERROR_INVALID_PARAMETER で 0。
//! - NULL の名前は、付けると ERROR_INVALID_PARAMETER で 0、読むか外すと最後のエラーを変えずに 0。
//! - 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 (アトムは足さない)。

#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_kernel32_core::atoms::calls::read_name;
use sake_kernel32_core::atoms::{Atoms, Named};
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::encoding::Encoding;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Handle, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::TRUE;

use super::{Prop, WindowProps};
use crate::cases::User32Case;
use crate::stray::{self, Handles as _, Strays};
use crate::windows::Windows;

/// プロパティの関数の借りる状態。
pub struct Properties<'a> {
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// ANSI コードページ。
    pub code_page: CodePage,
    /// 大域のアトムの表。
    pub atoms: &'a mut Atoms,
    /// ウィンドウごとのプロパティ。
    pub props: &'a mut WindowProps,
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いが本当のウィンドウである番号。
    pub strays: Strays<'a>,
}

/// プロパティの名前の引数の読み方。
enum Key {
    /// NULL。
    Null,
    /// 番号 (MAKEINTATOM か "#10 進")。
    Atom(u16),
    /// 名前。
    Text(Vec<u16>),
    /// アトムにならない名前。最後のエラー。
    Wrong(WinError),
}

/// 扱わない使い方の止まり方。
pub(super) fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

impl Properties<'_> {
    /// ウィンドウ `hwnd` が無ければ、`value` を返す答え。
    pub(super) fn lost(&self, hwnd: Hwnd, value: u32) -> Result<Option<Answer>, Halt> {
        if self.windows.get(&hwnd).is_some() {
            return Ok(None);
        }
        stray::missing(&self.strays, hwnd, value).map(Some)
    }

    /// 名前の引数 `name` を `encoding` の文字の形で読む。
    fn key(&mut self, encoding: Encoding, name: Va) -> Result<Key, Halt> {
        if let Ok(number) = u16::try_from(name.get()) {
            return Ok(if number == 0 { Key::Null } else { Key::Atom(number) });
        }
        Ok(match read_name(self.guest.reborrow(), name, (encoding, self.code_page))? {
            Named::Null => Key::Null,
            Named::Integer(atom) => Key::Atom(atom),
            Named::Text(text) => Key::Text(text),
            Named::Empty => Key::Wrong(WinError::INVALID_NAME),
            Named::Reserved | Named::ReservedText | Named::Long => Key::Wrong(WinError::INVALID_PARAMETER),
        })
    }

    /// 読むか外すプロパティのアトムと、名前で指したか。指せなければ 0 を返す答え。
    fn found(&mut self, encoding: Encoding, name: Va) -> Result<Result<(u16, bool), Answer>, Halt> {
        Ok(match self.key(encoding, name)? {
            Key::Atom(atom) => Ok((atom, false)),
            Key::Text(text) => match self.atoms.find(&text) {
                Some(atom) => Ok((atom, true)),
                None => Err(Answer::fail(WinError::FILE_NOT_FOUND, 0)),
            },
            Key::Null => Err(Answer::new(0)),
            Key::Wrong(error) => Err(Answer::fail(error, 0)),
        })
    }
}

fn set_prop(mut state: Properties<'_>, encoding: Encoding, (hwnd, name, data): (Hwnd, Va, Handle)) -> Result<Answer, Halt> {
    if let Some(answer) = state.lost(hwnd, 0)? {
        return Ok(answer);
    }
    let (atom, named) = match state.key(encoding, name)? {
        Key::Atom(atom) => (atom, false),
        Key::Text(text) => (state.atoms.add(&text).ok_or_else(|| refused(User32Case::AtomsExhausted))?, true),
        Key::Null => return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)),
        Key::Wrong(error) => return Ok(Answer::fail(error, 0)),
    };
    state.props.set(hwnd, Prop { atom, data: data.0, named });
    Ok(Answer::new(TRUE))
}

fn get_prop(mut state: Properties<'_>, encoding: Encoding, (hwnd, name): (Hwnd, Va)) -> Result<Answer, Halt> {
    // コンボボックスの開く一覧は本当のウィンドウで、ゲストの付けたプロパティを持たない。
    if !state.strays.combo_list(hwnd)
        && let Some(answer) = state.lost(hwnd, 0)?
    {
        return Ok(answer);
    }
    let atom = match state.found(encoding, name)? {
        Ok((atom, _)) => atom,
        Err(answer) => return Ok(answer),
    };
    let data = state.props.find(hwnd, atom).map(|prop| prop.data).absent(Absent::NotFound, 0);
    Ok(Answer::new(data))
}

fn remove_prop(mut state: Properties<'_>, encoding: Encoding, (hwnd, name): (Hwnd, Va)) -> Result<Answer, Halt> {
    if let Some(answer) = state.lost(hwnd, 0)? {
        return Ok(answer);
    }
    let (atom, by_name) = match state.found(encoding, name)? {
        Ok(found) => found,
        Err(answer) => return Ok(answer),
    };
    let Some(removed) = state.props.remove(hwnd, atom) else {
        return Ok(Answer::new(0));
    };
    if by_name || removed.named {
        state.atoms.delete(atom);
    }
    Ok(Answer::new(removed.data))
}

/// SetPropA。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Halt`
/// - 後: モジュールの説明の規則 @test(sake::guests propwide::the_default_host_matches_windows) @test(props_are_set_read_and_removed_by_name_and_atom)
pub fn set_prop_a(state: Properties<'_>, args: (Hwnd, Va, Handle)) -> Result<Answer, Halt> {
    set_prop(state, Encoding::Ansi, args)
}

/// SetPropW。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Halt`
/// - 後: モジュールの説明の規則 @test(sake::guests propwide::the_default_host_matches_windows) @test(props_are_set_read_and_removed_by_name_and_atom)
pub fn set_prop_w(state: Properties<'_>, args: (Hwnd, Va, Handle)) -> Result<Answer, Halt> {
    set_prop(state, Encoding::Wide, args)
}

/// GetPropA。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Halt`
/// - 後: モジュールの説明の規則 @test(sake::guests propwide::the_default_host_matches_windows) @test(props_are_set_read_and_removed_by_name_and_atom)
pub fn get_prop_a(state: Properties<'_>, args: (Hwnd, Va)) -> Result<Answer, Halt> {
    get_prop(state, Encoding::Ansi, args)
}

/// GetPropW。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Halt`
/// - 後: モジュールの説明の規則 @test(sake::guests propwide::the_default_host_matches_windows) @test(props_are_set_read_and_removed_by_name_and_atom)
pub fn get_prop_w(state: Properties<'_>, args: (Hwnd, Va)) -> Result<Answer, Halt> {
    get_prop(state, Encoding::Wide, args)
}

/// RemovePropA。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Halt`
/// - 後: モジュールの説明の規則 @test(sake::guests propwide::the_default_host_matches_windows) @test(props_are_set_read_and_removed_by_name_and_atom)
pub fn remove_prop_a(state: Properties<'_>, args: (Hwnd, Va)) -> Result<Answer, Halt> {
    remove_prop(state, Encoding::Ansi, args)
}

/// RemovePropW。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Halt`
/// - 後: モジュールの説明の規則 @test(sake::guests propwide::the_default_host_matches_windows) @test(props_are_set_read_and_removed_by_name_and_atom)
pub fn remove_prop_w(state: Properties<'_>, args: (Hwnd, Va)) -> Result<Answer, Halt> {
    remove_prop(state, Encoding::Wide, args)
}
