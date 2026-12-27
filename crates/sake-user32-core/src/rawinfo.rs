//! GetRawInputDeviceList・GetRawInputDeviceInfoA・W と GetRawInputBuffer。機器は [`crate::rawdata`] のマウスとキーボードの二つ (Windows 実機 guest/rawinfo.golden・guest/rawbuffer.golden)。
//!
//! 装置の名は Windows の仮想の入力装置 (ターミナル サーバーのマウスとキーボード) の名の形。

#[cfg(test)]
mod tests;

use sake_core::end::{Broken, Case};
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::{Handle, Number};
use sake_winapi::error::{Side, WinError};
use sake_winapi::guest::{Guest, OrFault, Ptr, Va};
use sake_winapi::step::{Answer, Halt};

use crate::ask::AskCase;
use crate::rawdata::{Raw, KEYBOARD_DEVICE, MOUSE_DEVICE, TYPE_KEYBOARD, TYPE_MOUSE};

/// 処理の関数に貸す状態。
pub struct View<'a> {
    /// x64 のプログラムか。
    pub wide_program: bool,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// 呼んだスレッドの列 (無ければ `None`)。
    pub queue: Option<&'a mut dyn Pending>,
}

/// 列で待っている生の入力一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Waiting {
    /// 列の中の通し番号。
    pub serial: u64,
    /// 中身。
    pub raw: Raw,
    /// WM_INPUT の wParam。
    pub wparam: u64,
}

/// GetRawInputBuffer の読む列。
pub trait Pending {
    /// 待っている生の入力 (届いた順)。
    fn pending(&self) -> Vec<Waiting>;

    /// 読んだ生の入力を外し、一つでもあれば QS_RAWINPUT を新しく入った印にする。
    fn read(&mut self, serials: &[u64]);
}

/// 失敗の答え ((UINT)-1)。
const FAILED: u32 = u32::MAX;
/// RIDI_PREPARSEDDATA。
const PREPARSED_DATA: u32 = 0x2000_0005;
/// RIDI_DEVICENAME。
const DEVICE_NAME: u32 = 0x2000_0007;
/// RIDI_DEVICEINFO。
const DEVICE_INFO: u32 = 0x2000_000B;
/// RID_DEVICE_INFO の大きさ。
const INFO_LEN: u32 = 32;

/// 書けない所へ書くのは、Windows で測っていないので止める。
fn written(guest: &mut Guest<'_>, at: Va, bytes: &[u8]) -> Result<(), Halt> {
    guest.write(at, bytes).or_fault()?.map_err(|_| Halt::Refused(Case::from(AskCase::UnwritableDeviceList)))
}

/// 並べる機器。
const LISTED: [(u32, u32); 2] = [(MOUSE_DEVICE, TYPE_MOUSE), (KEYBOARD_DEVICE, TYPE_KEYBOARD)];

/// GetRawInputDeviceList。RAWINPUTDEVICELIST はハンドルと種類で、x64 は各々 8 バイト。
///
/// # 契約
/// - 拒む: 書けない数か入れ物は `Halt`
/// - 後: 大きさの誤りは ERROR_INVALID_PARAMETER、読めない数は ERROR_NOACCESS、足りない数は機器の数を書いて ERROR_INSUFFICIENT_BUFFER で -1。NULL の入れ物は機器の数を書いて 0。他はマウスとキーボードを書いて 2 @test(sake::guests rawinput::the_default_host_matches_windows) @test(sake::guests rawinfo::the_default_host_matches_windows) @test(lists_keep_the_rules)
pub fn get_raw_input_device_list(mut view: View<'_>, (list, count, size): (Ptr, Va, Number)) -> Result<Answer, Halt> {
    let Some(list) = list.near() else { return Err(Halt::Refused(Case::from(AskCase::UnwritableDeviceList))) };
    let word: usize = if view.wide_program { 8 } else { 4 };
    let entry = word.wrapping_mul(2);
    if usize::try_from(size.0) != Ok(entry) {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FAILED));
    }
    let room = match view.guest.read(count).or_fault()? {
        Ok(room) => u32::from_le_bytes(room),
        Err(fault) => return Ok(Answer::fail(WinError::of_buffer(fault, Side::Caught), FAILED)),
    };
    let held = counted(LISTED.len())?;
    if list.get() == 0 || room < held {
        written(&mut view.guest, count, &held.to_le_bytes())?;
        return Ok(if list.get() == 0 { Answer::new(0) } else { Answer::fail(WinError::INSUFFICIENT_BUFFER, FAILED) });
    }
    let mut bytes = Vec::new();
    for (handle, kind) in LISTED {
        for value in [handle, kind] {
            let start = bytes.len();
            bytes.extend(value.to_le_bytes());
            bytes.resize(start.wrapping_add(word), 0);
        }
    }
    written(&mut view.guest, list, &bytes)?;
    Ok(Answer::new(held))
}

/// 機器。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Device {
    Mouse,
    Keyboard,
}

impl Device {
    const fn of(handle: u32) -> Option<Self> {
        match handle {
            MOUSE_DEVICE => Some(Self::Mouse),
            KEYBOARD_DEVICE => Some(Self::Keyboard),
            _ => None,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Mouse => r"\\?\Root#RDP_MOU#0000#{378de44c-56ef-11d1-bc8c-00a0c91405dd}",
            Self::Keyboard => r"\\?\Root#RDP_KBD#0000#{884b96c3-56ef-11d1-bc8c-00a0c91405dd}",
        }
    }

    /// RID_DEVICE_INFO の語。マウスは番号 2、ボタン 3 個、横のホイール無し。キーボードは GetKeyboardType と同じ種類 4、副種類 0、
    /// ファンクションキー 12 個。
    const fn info(self) -> [u32; 8] {
        match self {
            Self::Mouse => [INFO_LEN, TYPE_MOUSE, 2, 3, 0, 0, 0, 0],
            Self::Keyboard => [INFO_LEN, TYPE_KEYBOARD, 4, 0, 1, 12, 3, 101],
        }
    }
}

/// GetRawInputBuffer の見出しの大きさ (呼んだプログラムの RAWINPUTHEADER)。
const fn header_len(wide_program: bool) -> u32 {
    if wide_program { 24 } else { 16 }
}

/// GetRawInputBuffer。待っている生の入力を、入るだけ続けて書いて列から外す。
///
/// # 契約
/// - 拒む: 読み書きできない大きさか入れ物は access violation
/// - 後: 違う見出しの大きさは ERROR_INVALID_PARAMETER、NULL の大きさは ERROR_NOACCESS で -1。NULL の入れ物は先頭の一つの大きさ (無ければ 0) を書いて 0。待っているものが無ければ大きさに 0 を書いて 0、先頭も入らなければ大きさにその大きさを書いて ERROR_INSUFFICIENT_BUFFER で -1。他は入る分を書いて列から外し、その数 (大きさは変えない) @test(sake::guests rawbuffer::the_default_host_matches_windows) @test(buffers_keep_the_rules)
pub fn get_raw_input_buffer(mut view: View<'_>, (data, size, header): (Ptr, Va, Number)) -> Result<Answer, Halt> {
    let Some(data) = data.near() else { return Err(Halt::Refused(Case::from(AskCase::UnwritableDeviceList))) };
    if header.0 != header_len(view.wide_program) {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FAILED));
    }
    if size.get() == 0 {
        return Ok(Answer::fail(WinError::NULL_OUTPUT, FAILED));
    }
    let waiting = view.queue.as_ref().map(|queue| queue.pending()).absent(Absent::NotFound, Vec::new());
    let records: Vec<(u64, Vec<u8>)> = waiting.iter().map(|one| (one.serial, one.raw.wide_bytes(one.wparam))).collect();
    let first = match records.first() {
        Some((_, bytes)) => counted(bytes.len())?,
        None => 0,
    };
    if data.get() == 0 || records.is_empty() {
        view.guest.write(size, &first.to_le_bytes())?;
        return Ok(Answer::new(0));
    }
    let room = u32::from_le_bytes(view.guest.read(size)?);
    let mut written = Vec::new();
    let mut read = Vec::new();
    for (serial, bytes) in records {
        if counted(written.len().saturating_add(bytes.len()))? > room {
            break;
        }
        written.extend(bytes);
        read.push(serial);
    }
    if read.is_empty() {
        view.guest.write(size, &first.to_le_bytes())?;
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, FAILED));
    }
    view.guest.write(data, &written)?;
    if let Some(queue) = view.queue {
        queue.read(&read);
    }
    counted(read.len()).map(Answer::new)
}

/// 名前の文字の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Text {
    Narrow,
    Wide,
}

/// 問い合わせ一つ。
struct Query {
    text: Text,
    handle: u32,
    command: u32,
    data: Va,
    size: Va,
}

/// 指示への中身。
struct Held {
    /// 0 終わりを含むバイトの並び。
    bytes: Vec<u8>,
    /// 中身が入る大きさ。書いたときの返り値でもある。
    least: u32,
    /// 大きさの問い合わせと、足りないときに書く大きさ。
    needed: u32,
}

fn counted(units: usize) -> Result<u32, Halt> {
    u32::try_from(units).map_err(|_| Halt::Broken(Broken::State("生の入力の中身の長さが 32 ビットを超える")))
}

fn held(device: Device, text: Text, command: u32) -> Result<Option<Held>, Halt> {
    Ok(match command {
        DEVICE_NAME => {
            let units: Vec<u16> = device.name().encode_utf16().chain([0]).collect();
            let length = counted(units.len())?;
            Some(match text {
                Text::Wide => Held { bytes: units.iter().flat_map(|unit| unit.to_le_bytes()).collect(), least: length, needed: length },
                // ANSI 版の要る大きさは UTF-16 のバイト数 (中身はその半分で入る)。
                Text::Narrow => Held { bytes: device.name().bytes().chain([0]).collect(), least: length, needed: length.wrapping_mul(2) },
            })
        }
        DEVICE_INFO => Some(Held { bytes: device.info().iter().flat_map(|word| word.to_le_bytes()).collect(), least: INFO_LEN, needed: INFO_LEN }),
        // マウスとキーボードには解析済みの記述子が無い。
        PREPARSED_DATA => Some(Held { bytes: Vec::new(), least: 0, needed: 0 }),
        _ => None,
    })
}

fn query(mut view: View<'_>, asked: Query) -> Result<Answer, Halt> {
    let Query { text, handle, command, data, size } = asked;
    if size.get() == 0 {
        return Ok(Answer::fail(WinError::NULL_OUTPUT, FAILED));
    }
    let Some(device) = Device::of(handle) else {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, FAILED));
    };
    let Some(held) = held(device, text, command)? else {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FAILED));
    };
    if data.get() == 0 {
        view.guest.write(size, &held.needed.to_le_bytes())?;
        return Ok(Answer::new(0));
    }
    // 解析済みの記述子の無い機器は、入れ物を渡されたら大きさに触れない。
    if held.needed == 0 {
        return Ok(Answer::new(0));
    }
    let room = u32::from_le_bytes(view.guest.read(size)?);
    if room < held.least {
        view.guest.write(size, &held.needed.to_le_bytes())?;
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, FAILED));
    }
    view.guest.write(data, &held.bytes)?;
    Ok(Answer::new(held.least))
}

/// GetRawInputDeviceInfoA。
///
/// # 契約
/// - 拒む: 読み書きできない大きさか入れ物は access violation
/// - 後: NULL の大きさは ERROR_NOACCESS、知らないハンドルは ERROR_INVALID_HANDLE、知らない指示は ERROR_INVALID_PARAMETER で -1。NULL の入れ物は要る大きさ (名前は UTF-16 のバイト数) を書いて 0、足りない大きさは要る大きさを書いて ERROR_INSUFFICIENT_BUFFER で -1、他は中身を書いてその長さ (大きさは変えない) @test(sake::guests rawinfo::the_default_host_matches_windows) @test(queries_keep_the_rules)
pub fn get_raw_input_device_info_a(view: View<'_>, (device, command, data, size): (Handle, Number, Va, Va)) -> Result<Answer, Halt> {
    query(view, Query { text: Text::Narrow, handle: device.0, command: command.0, data, size })
}

/// GetRawInputDeviceInfoW。
///
/// # 契約
/// - 拒む: [`get_raw_input_device_info_a`] と同じ
/// - 後: 名前は UTF-16 で大きさは文字の数、他は [`get_raw_input_device_info_a`] と同じ @test(sake::guests rawinfo::the_default_host_matches_windows) @test(queries_keep_the_rules)
pub fn get_raw_input_device_info_w(view: View<'_>, (device, command, data, size): (Handle, Number, Va, Va)) -> Result<Answer, Halt> {
    query(view, Query { text: Text::Wide, handle: device.0, command: command.0, data, size })
}
