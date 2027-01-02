//! `Shell_NotifyIcon` と `Shell_NotifyIconGetRect`。

#[cfg(test)]
mod tests;

use sake_winapi::args::{Hwnd, Number};
pub use sake_winapi::args::{Ansi, Wide};
use sake_winapi::encoding::{Encoding, Form};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Ptr, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};
use sake_winapi::word::Word;

use super::{Command, Key};
use crate::cases::Shell32Case;
use crate::shell::{Shell, Window, guest, refused};
use crate::store::{E_FAIL, E_INVALIDARG};

/// `NIF_GUID`。
const GUID: u32 = 0x20;
/// `E_POINTER`。
const E_POINTER: u32 = 0x8000_4003;

/// `NOTIFYICONDATA` の欄の位置。
struct Layout {
    window: u32,
    id: u32,
    flags: u32,
    version: u32,
    guid: u32,
}

impl Layout {
    const fn of(width: Word, encoding: Encoding) -> Layout {
        match (width, encoding) {
            (Word::Narrow, Encoding::Ansi) => Layout { window: 4, id: 8, flags: 12, version: 416, guid: 488 },
            (Word::Narrow, Encoding::Wide) => Layout { window: 4, id: 8, flags: 12, version: 800, guid: 936 },
            (Word::Wide, Encoding::Ansi) => Layout { window: 8, id: 16, flags: 20, version: 432, guid: 504 },
            (Word::Wide, Encoding::Wide) => Layout { window: 8, id: 16, flags: 20, version: 816, guid: 952 },
        }
    }
}

/// 4 GiB より下の番地。上は読めない。
fn near(pointer: Ptr) -> Result<Va, Halt> {
    pointer.near().ok_or_else(|| refused(Shell32Case::UnreadableIcon))
}

/// `data` の `offset` バイト目の `N` バイト。
fn field<const N: usize>(state: &mut dyn Shell, data: Va, offset: u32) -> Result<[u8; N], Halt> {
    let at = Va::new(data.get().wrapping_add(offset));
    refuse_fault(guest(state).read::<N>(at), Shell32Case::UnreadableIcon)
}

fn word_at(state: &mut dyn Shell, data: Va, offset: u32) -> Result<u32, Halt> {
    field::<4>(state, data, offset).map(u32::from_le_bytes)
}

/// `NOTIFYICONDATA` の指すアイコン。ウィンドウも返す。
fn key_of(state: &mut dyn Shell, data: Va, layout: &Layout) -> Result<(Key, u32), Halt> {
    let size = word_at(state, data, 0)?;
    let window = word_at(state, data, layout.window)?;
    if word_at(state, data, layout.flags)? & GUID == 0 {
        return Ok((Key::Window(window, word_at(state, data, layout.id)?), window));
    }
    if size < layout.guid.saturating_add(16) {
        return Err(refused(Shell32Case::ShortIconGuid));
    }
    Ok((Key::Guid(field::<16>(state, data, layout.guid)?), window))
}

/// `Shell_NotifyIcon(指図, データ)`。
///
/// # 契約
/// - 拒む: 1 と 2 の版、GUID まで届かない大きさの `NIF_GUID`、読めないデータ
/// - 後: NULL のデータは FALSE と `ERROR_INVALID_PARAMETER`。他は登録の表の答えで、成れば最後のエラー 0、失敗は `E_FAIL`
///   @test(prop_an_icon_is_added_once) @test(sake::guests trayicon::the_default_host_matches_windows)
fn notify(state: &mut dyn Shell, (message, data): (Number, Ptr), encoding: Encoding) -> Result<Answer, Halt> {
    if data == Ptr::new(0) {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let data = near(data)?;
    let layout = Layout::of(state.word(), encoding);
    let (key, window) = key_of(state, data, &layout)?;
    let command = match message.0 {
        0 => Some(Command::Add { window: state.window(Hwnd(window)) != Window::Absent }),
        1 | 3 => Some(Command::Touch),
        2 => Some(Command::Delete),
        4 => Some(Command::Version(word_at(state, data, layout.version)?)),
        _ => None,
    };
    let done = match command {
        Some(command) => state.known().icons.apply(command, key).map_err(refused)?,
        None => false,
    };
    Ok(if done { Answer::fail(WinError::SUCCESS, 1) } else { Answer::fail(WinError::FAILED, 0) })
}

/// `Shell_NotifyIconA` と `Shell_NotifyIconW`。
///
/// # Errors
/// 扱わない使い方と読めないデータ。
pub fn shell_notify_icon<F: Form>(state: &mut dyn Shell, args: (Number, Ptr)) -> Result<Answer, Halt> {
    notify(state, args, F::ENCODING)
}

/// `Shell_NotifyIconGetRect(識別子, 矩形)`。答えは HRESULT で、最後のエラーは変えない。
///
/// # 契約
/// - 拒む: 登録したアイコン、0 でも構造体の大きさでもない識別子
/// - 後: NULL の識別子は `E_POINTER`、大きさ 0 は `E_INVALIDARG`、登録の無いアイコンは `E_FAIL`
///   @test(prop_an_unregistered_icon_has_no_rect) @test(sake::guests trayicon::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方と読めない識別子。
pub fn shell_notify_icon_get_rect(state: &mut dyn Shell, (identifier, _): (Ptr, Va)) -> Result<Answer, Halt> {
    if identifier == Ptr::new(0) {
        return Ok(Answer::new(E_POINTER));
    }
    let identifier = near(identifier)?;
    let (expected, window_at, id_at, guid_at) = match state.word() {
        Word::Narrow => (28, 4, 8, 12),
        Word::Wide => (40, 8, 16, 20),
    };
    let size = word_at(state, identifier, 0)?;
    if size == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    if size != expected {
        return Err(refused(Shell32Case::IdentifierSize));
    }
    let guid = field::<16>(state, identifier, guid_at)?;
    let key = if guid == [0; 16] {
        Key::Window(word_at(state, identifier, window_at)?, word_at(state, identifier, id_at)?)
    } else {
        Key::Guid(guid)
    };
    if state.known().icons.contains(key) {
        return Err(refused(Shell32Case::IconPosition));
    }
    Ok(Answer::new(E_FAIL))
}
