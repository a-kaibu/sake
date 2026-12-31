//! 画面の装置の列挙 (user32 の `EnumDisplayDevicesA`・`EnumDisplayDevicesW`)。体験版 113f は装置の名を GetMonitorInfoA の szDevice と比べる。
//!
//! Windows 実機 (guest/enumdev.golden) の決まり:
//! - DISPLAY_DEVICE の cb を読み、cb の後から cb バイト目までを前から 0 にし、装置の名を読み、見つかれば欄を埋める。cb と最後の
//!   エラーは変えない。cb が 4 以下なら何も書かずに答えだけを返す。
//! - A 版は cb に全部が収まる欄だけを埋める。W 版は 840 バイトの構造体を cb で切って写す。
//! - 装置が NULL なら画面の装置、`\\.\DISPLAY1` (大文字と小文字は同じ) ならそのモニター。どちらも番号 0 の一つだけで、他の番号と名は
//!   FALSE。
//! - EDD_GET_DEVICE_INTERFACE_NAME はモニターの DeviceID を装置の口の名にし、画面の装置のものは空にする。旗 2 は画面の装置の
//!   StateFlags に二つのビットを足す。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_kernel32_core::encoding::Encoding;
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::{Flags, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use crate::cases::User32Case;
use crate::paging::{Field, GUEST_PAGE, Within, field_end, run};

/// 画面の装置の名。
pub const DEVICE: &[u8] = b"\\\\.\\DISPLAY1";

/// 処理の関数に貸す状態。
pub struct View<'a> {
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// EDD_GET_DEVICE_INTERFACE_NAME。
const INTERFACE_NAME: u32 = 1;
/// 画面の装置の StateFlags を増やす旗 (Windows 実機 guest/enumdev.golden の flags.2)。
const MORE_STATE: u32 = 2;
/// [`MORE_STATE`] が足す StateFlags。
const EXTRA_STATE: u32 = 0x0090_0000;
/// 装置の名の欄の文字の数 (終わりの 0 を含む)。
pub const NAME_ROOM: usize = 32;
/// DISPLAY_DEVICEA の欄の終わり: cb・DeviceName・DeviceString・StateFlags・DeviceID・DeviceKey。
const ENDS: [u32; 6] = [4, 36, 164, 168, 296, 424];
/// DISPLAY_DEVICEW の大きさ。
const WIDE_SIZE: u32 = 840;
/// EnumDisplayDevicesW が、成功したときに 0 でないものを書き始める位置 (構造体の後ろの、自分のスタックの中身)。
const WIDE_TAIL: u32 = 844;

/// 見つかった装置の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Device {
    /// DeviceName。
    name: &'static [u8],
    /// DeviceString。
    string: &'static [u8],
    /// StateFlags。
    state: u32,
    /// DeviceID。
    id: &'static [u8],
    /// DeviceKey。
    key: &'static [u8],
}

/// 画面の装置 (DISPLAY_DEVICE_ATTACHED_TO_DESKTOP | DISPLAY_DEVICE_PRIMARY_DEVICE)。{…} の中は機械ごとに違う。
const ADAPTER: Device = Device {
    name: DEVICE,
    string: b"Microsoft Hyper-V Video",
    state: 0x0000_0005,
    id: b"VMBUS\\{da0a7802-e377-4aac-8e77-0558eb1073f8}",
    key: b"\\Registry\\Machine\\System\\CurrentControlSet\\Control\\Video\\{71BD8DFD-F413-11F1-8AB9-806E6F6E6963}\\0000",
};
/// 画面のモニター (DISPLAY_DEVICE_ACTIVE | DISPLAY_DEVICE_ATTACHED)。
const MONITOR: Device = Device {
    name: b"\\\\.\\DISPLAY1\\Monitor0",
    string: b"Generic PnP Monitor",
    state: 0x0000_0003,
    id: b"MONITOR\\MSH062E\\{4d36e96e-e325-11ce-bfc1-08002be10318}\\0000",
    key: b"\\Registry\\Machine\\System\\CurrentControlSet\\Control\\Class\\{4d36e96e-e325-11ce-bfc1-08002be10318}\\0000",
};
/// モニターの装置の口の名。
pub(crate) const MONITOR_INTERFACE: &[u8] = b"\\\\?\\DISPLAY#MSH062E#5&1a097cd8&0&UID5527112#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";

/// 尋ねる装置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    /// NULL: 画面の装置。
    Adapters,
    /// 画面の装置の名: そのモニター。
    Monitors,
    /// 他の名。
    Unknown,
}

/// `asked` の番号 `index` の装置。
///
/// # 契約
/// - 拒む: 番号が 0 でないか、知らない名なら `None` @kani(user_display_device)
/// - 後: 画面の装置かモニター。INTERFACE_NAME なら DeviceID は画面の装置では空、モニターでは装置の口の名。旗 2 は画面の装置の StateFlags だけに EXTRA_STATE を足す @kani(user_display_device) @test(sake::guests enumdev::the_default_host_matches_windows)
const fn device(asked: Asked, index: u32, flags: u32) -> Option<Device> {
    let interface = flags & INTERFACE_NAME != 0;
    match (asked, index) {
        (Asked::Adapters, 0) => {
            let extra = if flags & MORE_STATE == 0 { 0 } else { EXTRA_STATE };
            Some(Device { state: ADAPTER.state | extra, id: if interface { b"" } else { ADAPTER.id }, ..ADAPTER })
        }
        (Asked::Monitors, 0) => Some(Device { id: if interface { MONITOR_INTERFACE } else { MONITOR.id }, ..MONITOR }),
        (Asked::Adapters | Asked::Monitors | Asked::Unknown, _) => None,
    }
}

/// cb が `size` のとき、構造体の頭から何バイト目まで埋めるか。
///
/// # 契約
/// - 後: `size` を超えない。A 版は `size` に収まる最後の欄の終わり (cb の欄も収まらなければ 0)、W 版は `size` と構造体の大きさの小さい方 @kani(user_display_filled) @test(sake::guests enumdev::the_default_host_matches_windows)
fn filled(encoding: Encoding, size: u32) -> u32 {
    match encoding {
        Encoding::Ansi => ENDS.into_iter().rfind(|end| *end <= size).absent(Absent::NotFound, 0),
        Encoding::Wide => size.min(WIDE_SIZE),
    }
}

/// 装置の欄を並べた、cb の欄の後からの構造体のバイト。
///
/// # 契約
/// - 後: 名・説明 (128 文字)・StateFlags・番号・鍵 (128 文字) を、`encoding` の文字の大きさで並べ、余りを 0 にしたもの @test(sake::guests enumdev::the_default_host_matches_windows)
fn image(encoding: Encoding, device: Device) -> Vec<u8> {
    let unit = match encoding {
        Encoding::Ansi => 1,
        Encoding::Wide => 2,
    };
    let mut bytes = Vec::new();
    let text = |bytes: &mut Vec<u8>, text: &[u8], room: usize| {
        let end = field_end(bytes.len(), Field { room, unit });
        bytes.extend(text.iter().flat_map(|&byte| u16::from(byte).to_le_bytes().into_iter().take(unit)));
        bytes.resize(end, 0);
    };
    text(&mut bytes, device.name, NAME_ROOM);
    text(&mut bytes, device.string, 128);
    bytes.extend_from_slice(&device.state.to_le_bytes());
    text(&mut bytes, device.id, 128);
    text(&mut bytes, device.key, 128);
    bytes
}

/// 装置の名の引数 `name` の尋ねる装置。
///
/// # 契約
/// - 拒む: [`NAME_ROOM`] 文字までに終わりの 0 が無ければ扱わない
/// - 後: NULL は画面の装置、画面の名 (大文字と小文字は同じ) はモニター、他は知らない名 @test(a_device_is_named_or_not) @test(sake::guests enumdev::the_default_host_matches_windows)
fn asked(guest: &mut Guest<'_>, encoding: Encoding, name: Va) -> Result<Asked, Halt> {
    if name.get() == 0 {
        return Ok(Asked::Adapters);
    }
    let named = match encoding {
        Encoding::Ansi => guest.c_string(name, NAME_ROOM)?.map(|text| text.eq_ignore_ascii_case(DEVICE)),
        Encoding::Wide => guest.wide_string(name, NAME_ROOM)?.map(|units| {
            units.iter().map(|&unit| match u8::try_from(unit) {
                Ok(byte) => byte.to_ascii_uppercase(),
                Err(core::num::TryFromIntError { .. }) => 0,
            }).eq(DEVICE.iter().copied())
        }),
    };
    match named {
        Some(true) => Ok(Asked::Monitors),
        Some(false) => Ok(Asked::Unknown),
        None => Err(Halt::Refused(Case::from(User32Case::DeviceName))),
    }
}

/// `from` から `to` の前までを前から順に 0 にする。書けない番地に当たれば、その前までを 0 にして access violation。
///
/// # 契約
/// - 後: 4 バイト目から `size` の前まで全て 0 @test(a_found_device_fills_what_fits) @test(sake::guests enumdev::the_default_host_matches_windows)
fn clear(guest: &mut Guest<'_>, base: u32, size: u32) -> Result<(), Halt> {
    const ZEROS: [u8; 4096] = [0; 4096];
    let mut at = 4u32;
    while at < size {
        let (start, room) = run(Within { base, at }, size, GUEST_PAGE);
        let zeros = usize::try_from(room).ok().and_then(|room| ZEROS.get(..room)).ok_or(Halt::Broken(sake_core::end::Broken::State("ページより長い書き込み")))?;
        guest.write(Va::new(start), zeros)?;
        at = at.saturating_add(room);
    }
    Ok(())
}

/// `EnumDisplayDevicesA`。
///
/// # Errors
///
/// 読み書きできなければ access violation。終わりの無い装置の名は扱わない。
///
/// # 契約
/// - 後: このモジュールの始めに書いた順に読み書きし、装置があれば TRUE、無ければ欄を 0 にして FALSE。最後のエラーは変えない @test(a_found_device_fills_what_fits) @test(sake::guests enumdev::the_default_host_matches_windows)
pub fn enum_display_devices_a(view: View<'_>, args: (Va, Index, Va, Flags)) -> Result<Answer, Halt> {
    enumerate(view, Encoding::Ansi, args)
}

/// `EnumDisplayDevicesW`。
///
/// # Errors
///
/// [`enum_display_devices_a`] と同じで、見つかった装置の cb が 844 を超えるもの (Windows が初期化していないスタックを写す) は扱わない。
///
/// # 契約
/// - 後: [`enum_display_devices_a`] と同じで、欄は 2 バイトの文字 @test(a_found_device_fills_what_fits) @test(sake::guests enumdev::the_default_host_matches_windows)
pub fn enum_display_devices_w(view: View<'_>, args: (Va, Index, Va, Flags)) -> Result<Answer, Halt> {
    enumerate(view, Encoding::Wide, args)
}

fn enumerate(mut view: View<'_>, encoding: Encoding, (name, index, info, flags): (Va, Index, Va, Flags)) -> Result<Answer, Halt> {
    let [size] = view.guest.words::<1>(info)?;
    clear(&mut view.guest, info.get(), size)?;
    let asked = asked(&mut view.guest, encoding, name)?;
    let Some(device) = device(asked, index.0, flags.0) else { return Ok(Answer::new(FALSE)) };
    if encoding == Encoding::Wide && size > WIDE_TAIL {
        return Err(Halt::Refused(Case::from(User32Case::DisplayDeviceTail)));
    }
    let image = image(encoding, device);
    let length = sake_num::host_len(filled(encoding, size).saturating_sub(4));
    let bytes = image.get(..length).ok_or(Halt::Broken(sake_core::end::Broken::State("構造体より長い欄")))?;
    view.guest.write(info.wrapping_add(4), bytes)?;
    Ok(Answer::new(TRUE))
}
