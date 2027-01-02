//! クリップボードを尋ねる関数と、知らせる窓の出し入れ。
//!
//! user32 の `IsClipboardFormatAvailable`・`CountClipboardFormats`・
//! `EnumClipboardFormats`・`GetPriorityClipboardFormat`・`GetClipboardFormatNameA`・`GetClipboardSequenceNumber`・
//! `GetClipboardOwner`・`GetOpenClipboardWindow`・`GetClipboardViewer`・`AddClipboardFormatListener`・
//! `RemoveClipboardFormatListener`)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
pub mod wide;

use kome::ThreadId;
use sake_core::end::{Broken, Case};
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::{ClipboardFormat, DataLength, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use crate::atoms::Atoms;
use crate::cases::User32Case;
use crate::clipboard::{Board, Format};
use crate::stray::{Strays, missing};
use crate::windows::Windows;

/// ERROR_CLIPBOARD_NOT_OPEN
const NOT_OPEN: WinError = WinError::code::<1418>();
/// 登録した形式の番号の始まり (アトム)。
const FIRST_REGISTERED: u32 = 0xC000;

/// クリップボードを読む処理の関数に貸す状態。
pub struct View<'a> {
    /// クリップボード。
    pub board: &'a Board<ThreadId, Hwnd>,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

/// 形式の名前を尋ねる処理の関数に貸す状態。
pub struct NameView<'a> {
    /// 登録した名前。
    pub atoms: &'a Atoms,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 一覧を読む処理の関数に貸す状態。
pub struct ListView<'a> {
    /// クリップボード。
    pub board: &'a Board<ThreadId, Hwnd>,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 知らせる窓を出し入れする処理の関数に貸す状態。
pub struct ListenerView<'a> {
    /// クリップボード。
    pub board: &'a mut Board<ThreadId, Hwnd>,
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
}

/// 窓を語にする (無ければ 0)。
fn number(hwnd: Option<Hwnd>) -> u32 {
    hwnd.map(|hwnd| hwnd.0).absent(Absent::Unset, 0)
}

/// `OpenClipboard` が借りる状態。
pub struct Opening<'a> {
    /// クリップボード。
    pub board: &'a mut Board<ThreadId, Hwnd>,
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

/// `OpenClipboard(ウィンドウ)`。
///
/// # Errors
///
/// 別のスレッドのウィンドウと、扱いを測っていない無いハンドル。
///
/// # 契約
/// - 後: 無い窓は ERROR_INVALID_WINDOW_HANDLE、別のスレッドか別の窓が開いていれば ERROR_ACCESS_DENIED で FALSE。他は開いて TRUE (最後のエラーは変えない) @test(only_one_thread_opens_the_clipboard) @test(sake::guests clipboard::the_default_host_matches_windows)
pub fn open(view: Opening<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    let window = if hwnd.0 == 0 {
        None
    } else {
        let Some(window) = view.windows.get(&hwnd) else { return missing(&view.strays, hwnd, 0) };
        if window.thread != view.thread {
            return Err(Halt::Refused(Case::from(User32Case::OtherThreadsWindow)));
        }
        Some(hwnd)
    };
    Ok(if view.board.open(view.thread, window) { Answer::new(TRUE) } else { Answer::fail(WinError::ACCESS_DENIED, FALSE) })
}

/// `IsClipboardFormatAvailable`。開かなくても問え、最後のエラーは変えない。
///
/// # Errors
///
/// 無し。
///
/// # 契約
/// - 後: 形式が在れば TRUE @test(the_queries_follow_the_board) @test(sake::guests clipboard::the_default_host_matches_windows)
pub fn is_format_available(view: View<'_>, (format,): (ClipboardFormat,)) -> Result<Answer, Halt> {
    Ok(Answer::new(u32::from(view.board.data(Format(format.0)).is_some())))
}

/// `CountClipboardFormats`。
///
/// # Errors
///
/// 無し。
///
/// # 契約
/// - 後: 開かなくても形式の数。最後のエラーは変えない @test(the_queries_follow_the_board) @test(sake::guests clipboard::the_default_host_matches_windows)
pub fn count_formats(view: View<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(view.board.count()))
}

/// `EnumClipboardFormats`。
///
/// # Errors
///
/// 無し。
///
/// # 契約
/// - 後: 開いていなければ ERROR_CLIPBOARD_NOT_OPEN で 0。他は置いた順の次の形式 (0 なら最初)。終わりと無い形式の次は最後のエラーを 0 にして 0 @test(the_enumeration_visits_every_format_once) @test(sake::guests clipboard::the_default_host_matches_windows)
pub fn enum_formats(view: View<'_>, (after,): (ClipboardFormat,)) -> Result<Answer, Halt> {
    if !view.board.opened_by(view.thread) {
        return Ok(Answer::fail(NOT_OPEN, 0));
    }
    Ok(match view.board.following(Format(after.0)) {
        Some(format) => Answer::new(format.0),
        None => Answer::fail(WinError::SUCCESS, 0),
    })
}

/// `GetClipboardSequenceNumber`。
///
/// # Errors
///
/// 無し。
///
/// # 契約
/// - 後: 通し番号。最後のエラーは変えない @test(the_queries_follow_the_board) @test(sake::guests clipboard2::the_default_host_matches_windows)
pub const fn sequence_number(view: View<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(view.board.sequence()))
}

/// `GetClipboardOwner`。
///
/// # Errors
///
/// 無し。
///
/// # 契約
/// - 後: 最後に空にした窓 (無ければ NULL)。最後のエラーは変えない @test(the_queries_follow_the_board) @test(sake::guests clipboard::the_default_host_matches_windows)
pub fn owner(view: View<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(number(view.board.owner())))
}

/// `GetOpenClipboardWindow`。
///
/// # Errors
///
/// 無し。
///
/// # 契約
/// - 後: 開いた窓 (開いていないか NULL で開いたなら NULL)。最後のエラーは変えない @test(the_queries_follow_the_board) @test(sake::guests clipboard::the_default_host_matches_windows)
pub fn open_window(view: View<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(number(view.board.open_window())))
}

/// `GetClipboardViewer`。
///
/// # Errors
///
/// 無し。
///
/// # 契約
/// - 後: 鎖の頭の見る窓 (無ければ NULL)。最後のエラーは変えない @test(the_queries_follow_the_board) @test(sake::guests clipboard::the_default_host_matches_windows)
pub fn viewer(view: View<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(number(view.board.viewer())))
}

/// `GetPriorityClipboardFormat`。一覧の最初の在る形式。
///
/// # Errors
///
/// 読めない一覧は access violation。
///
/// # 契約
/// - 後: クリップボードが空なら一覧を読まずに 0。他は一覧の最初の在る形式、無ければ (数が 0 以下でも) -1。最後のエラーは変えない @test(the_priority_is_the_first_present) @test(sake::guests clipboard2::the_default_host_matches_windows)
pub fn priority_format(mut view: ListView<'_>, (list, count): (Va, DataLength)) -> Result<Answer, Halt> {
    if view.board.count() == 0 {
        return Ok(Answer::new(0));
    }
    let mut at = list;
    for _ in 0..count.0.cast_signed() {
        let [format] = view.guest.words::<1>(at)?;
        if view.board.data(Format(format)).is_some() {
            return Ok(Answer::new(format));
        }
        at = at.wrapping_add(4);
    }
    Ok(Answer::new(u32::MAX))
}

/// 名前を、終わりの 0 を付けて `room` バイトに収まるだけ取る。
///
/// # 契約
/// - 拒む: 一字も入らない大きさ (2 より小さい) なら `None`
/// - 後: 名前の先頭から `room - 1` バイトまでと 0 @kani(clipboard_names_fit_the_buffer) @test(a_format_name_is_cut_to_the_buffer)
fn fitted_name(name: &[u8], room: usize) -> Option<Vec<u8>> {
    if room < 2 {
        return None;
    }
    let mut bytes = name.to_vec();
    bytes.truncate(room.saturating_sub(1));
    bytes.push(0);
    Some(bytes)
}

/// 登録した形式 `format` の名前。登録した形式の番号でなければ ERROR_INVALID_PARAMETER、登録していなければ ERROR_INVALID_HANDLE で 0 の答え。
fn registered(atoms: &Atoms, format: u32) -> Result<&[u8], Answer> {
    if format < FIRST_REGISTERED {
        return Err(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    atoms.name_of(format).ok_or(Answer::fail(WinError::INVALID_HANDLE, 0))
}

/// `GetClipboardFormatNameA`。
///
/// # Errors
///
/// 負の大きさは測っていないので扱わない。書けなければ access violation。
///
/// # 契約
/// - 後: 登録した形式でない番号は ERROR_INVALID_PARAMETER、登録していない番号は ERROR_INVALID_HANDLE、2 より小さい大きさは ERROR_INSUFFICIENT_BUFFER で 0 (何も書かない)。他は登録したときの名前を大きさに収まるだけ 0 を付けて書き、書いた字の数を返す (最後のエラーは変えない) @test(a_format_name_is_cut_to_the_buffer) @test(sake::guests clipboard::the_default_host_matches_windows)
pub fn format_name_a(mut view: NameView<'_>, (format, buffer, size): (ClipboardFormat, Va, DataLength)) -> Result<Answer, Halt> {
    let name = match registered(view.atoms, format.0) {
        Ok(name) => name,
        Err(answer) => return Ok(answer),
    };
    let room = usize::try_from(size.0.cast_signed()).map_err(|_| Halt::Refused(Case::from(User32Case::BufferNonPositiveCount)))?;
    let Some(bytes) = fitted_name(name, room) else { return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0)) };
    let written = sake_num::len32(bytes.len().saturating_sub(1)).ok_or(Halt::Broken(Broken::State("形式の名前の長さが 32 ビットを超えた")))?;
    view.guest.write(buffer, &bytes)?;
    Ok(Answer::new(written))
}

/// `AddClipboardFormatListener`。
///
/// # Errors
///
/// 無いハンドルのうち、扱いを測っていないもの。
///
/// # 契約
/// - 後: 無い窓 (NULL を含む) は ERROR_INVALID_WINDOW_HANDLE、もう足した窓は ERROR_INVALID_PARAMETER で FALSE。他は足して TRUE @test(a_window_listens_once) @test(sake::guests clipboard::the_default_host_matches_windows)
pub fn add_listener(view: ListenerView<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    if !view.windows.contains_key(&hwnd) {
        return missing(&view.strays, hwnd, FALSE);
    }
    Ok(if view.board.listen(hwnd) { Answer::new(TRUE) } else { Answer::fail(WinError::INVALID_PARAMETER, FALSE) })
}

/// `RemoveClipboardFormatListener`。
///
/// # Errors
///
/// 無いハンドルのうち、扱いを測っていないもの。
///
/// # 契約
/// - 後: 無い窓は ERROR_INVALID_WINDOW_HANDLE、足していない窓は ERROR_INVALID_PARAMETER で FALSE。他は外して TRUE @test(a_window_listens_once) @test(sake::guests clipboard::the_default_host_matches_windows)
pub fn remove_listener(view: ListenerView<'_>, (hwnd,): (Hwnd,)) -> Result<Answer, Halt> {
    if !view.windows.contains_key(&hwnd) {
        return missing(&view.strays, hwnd, FALSE);
    }
    Ok(if view.board.ignore(hwnd) { Answer::new(TRUE) } else { Answer::fail(WinError::INVALID_PARAMETER, FALSE) })
}
