//! 画面の装置の列挙: EnumDisplayDevicesA・EnumDisplayDevicesW。体験版 113f は装置の名を GetMonitorInfoA の szDevice と比べる。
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

use core::num::TryFromIntError;
use sake_num::{Absent, OrAbsent};
use sake::win::args::{Flags, Index};
use super::DEVICE;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{FALSE, TRUE, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::encoding::Encoding;
use crate::User;
use sake_guestmem::PAGE;

/// EDD_GET_DEVICE_INTERFACE_NAME。
const INTERFACE_NAME: u32 = 1;
/// 画面の装置の StateFlags を増やす旗 (Windows 実機 guest/enumdev.golden の flags.2)。
const MORE_STATE: u32 = 2;
/// [`MORE_STATE`] が足す StateFlags。
const EXTRA_STATE: u32 = 0x0090_0000;
/// 装置の名の欄の文字の数 (終わりの 0 を含む)。
pub(super) const NAME_ROOM: usize = 32;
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
const MONITOR_INTERFACE: &[u8] = b"\\\\?\\DISPLAY#MSH062E#5&1a097cd8&0&UID5527112#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";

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
///
/// 篩型で絞らない: 番号と旗はどの値でも (比べるだけ)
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
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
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
///
/// 篩型で絞らない: 欄は決まった二つの装置のものだけ (並べるだけ)
fn image(encoding: Encoding, device: Device) -> Vec<u8> {
    let unit = match encoding {
        Encoding::Ansi => 1,
        Encoding::Wide => 2,
    };
    let mut bytes = Vec::new();
    let text = |bytes: &mut Vec<u8>, text: &[u8], room: usize| {
        let end = bytes.len().saturating_add(room.saturating_mul(unit));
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

/// 装置の名の引数 `name` の尋ねる装置。読めなければ access violation の答え。
///
/// # 契約
/// - 拒む: [`NAME_ROOM`] 文字までに終わりの 0 が無ければ `End`
/// - 後: NULL は画面の装置、画面の名 (大文字と小文字は同じ) はモニター、他は知らない名 @test(sake::guests enumdev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, u32) -> Result<Result<Asked, Reply>, End>)]
fn asked(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, name: u32) -> Result<Result<Asked, Reply>, End> {
    if name == 0 {
        return Ok(Ok(Asked::Adapters));
    }
    let at = ctx.at();
    let process = ctx.core().process;
    let named = match encoding {
        Encoding::Ansi => abi::read_c_string(process, ctx.env(), Va::new(name), NAME_ROOM).or_raise(at)?.map(|text| text.map(|text| text.eq_ignore_ascii_case(DEVICE))),
        Encoding::Wide => abi::read_wide(process, ctx.env(), Va::new(name), NAME_ROOM).or_raise(at)?.map(|text| {
            text.map(|text| text.units().iter().map(|&unit| match u8::try_from(unit) {
            Ok(byte) => byte.to_ascii_uppercase(),
            Err(TryFromIntError { .. }) => 0,
        }).eq(DEVICE.iter().copied()))
        }),
    };
    match named {
        Ok(Some(true)) => Ok(Ok(Asked::Monitors)),
        Ok(Some(false)) => Ok(Ok(Asked::Unknown)),
        Ok(None) => Err(unsupported(api, User32Case::DeviceName)),
        Err(reply) => Ok(Err(reply)),
    }
}

/// `from` から `to` の前までを前から順に 0 にする。書けない番地に当たれば、その前までを 0 にして access violation の答え。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。書けないページに当たれば access violation の答え
/// - 後: 全て 0 @test(sake::guests enumdev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書けないページの前までを書いた
///
/// 篩型で絞らない: 番地はどの値でも (ページごとに書くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32) -> Result<Result<(), Reply>, End>)]
fn clear(ctx: &mut Ctx<'_, '_, User>, base: u32, size: u32) -> Result<Result<(), Reply>, End> {
    const ZEROS: [u8; 1 << sake_guestmem::PAGE_BITS] = [0; 1 << sake_guestmem::PAGE_BITS];
    let mut at = 4u32;
    while at < size {
        let start = base.wrapping_add(at);
        let room = PAGE.saturating_sub(start & PAGE.wrapping_sub(1)).min(size.saturating_sub(at));
        let zeros = usize::try_from(room).ok().and_then(|room| ZEROS.get(..room)).ok_or(sake::win::state("ページより長い書き込み"))?;
        if let Err(reply) = ctx.write_or_raise(Va::new(start), zeros)? {
            return Ok(Err(reply));
        }
        at = at.saturating_add(room);
    }
    Ok(Ok(()))
}

/// # 契約
/// - 拒む: [`enum_display_devices`] の拒む引数なら `End`
/// - 後: A 版の [`enum_display_devices`] @test(sake::guests enumdev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`enum_display_devices`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Index, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn enum_display_devices_a(ctx: &mut Ctx<'_, '_, User>, args: (Va, Index, Va, Flags)) -> Result<Reply, End> {
    enum_display_devices(ctx, "EnumDisplayDevicesA", Encoding::Ansi, args)
}

/// # 契約
/// - 拒む: [`enum_display_devices`] の拒む引数なら `End`
/// - 後: W 版の [`enum_display_devices`] @test(sake::guests enumdev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`enum_display_devices`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Index, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn enum_display_devices_w(ctx: &mut Ctx<'_, '_, User>, args: (Va, Index, Va, Flags)) -> Result<Reply, End> {
    enum_display_devices(ctx, "EnumDisplayDevicesW", Encoding::Wide, args)
}

/// # 契約
/// - 拒む: [`asked`] の拒む装置の名、見つかった W 版で cb が 844 を超える (Windows が初期化していないスタックを写す) なら `End`
/// - 後: このモジュールの始めに書いた順に読み書きし、装置があれば TRUE、無ければ欄を 0 にして FALSE。最後のエラーは変えない。読み書きできなければ access violation @test(sake::guests enumdev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
/// - 順序: 欄を 0 にしてから装置の名を読む
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, (Va, Index, Va, Flags)) -> Result<Reply, End>)]
fn enum_display_devices(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, (name, index, info, flags): (Va, Index, Va, Flags)) -> Result<Reply, End> {
    let size = match ctx.read_or_raise::<u32>(info)? {
        Ok(size) => size,
        Err(reply) => return Ok(reply),
    };
    if let Err(reply) = clear(ctx, info.get(), size)? {
        return Ok(reply);
    }
    let asked = match asked(ctx, api, encoding, name.get())? {
        Ok(asked) => asked,
        Err(reply) => return Ok(reply),
    };
    let Some(device) = device(asked, index.0, flags.0) else { return Ok(Reply::Return(FALSE)) };
    if encoding == Encoding::Wide && size > WIDE_TAIL {
        return Err(unsupported(api, User32Case::DisplayDeviceTail));
    }
    let image = image(encoding, device);
    let length = usize::try_from(filled(encoding, size).saturating_sub(4)).map_err(|_| sake::win::state("構造体の大きさ"))?;
    let bytes = image.get(..length).ok_or(sake::win::state("構造体より長い欄"))?;
    Ok(Reply::after(ctx.write_or_raise(info.wrapping_add(4), bytes)?, Reply::Return(TRUE)))
}
