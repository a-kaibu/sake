//! 画面の装置 (user32 の `EnumDisplayDevicesA`)。Windows 実機 (808、guest/deskname.golden) で測った:
//!
//! - NULL の名前の番号 0 は画面の出る装置 `\\.\DISPLAY1` (旗は 5: デスクトップの一部で、主)、その名前 (大文字と小文字を区別しない) の番号 0 は
//!   つながるモニター `\\.\DISPLAY1\Monitor0` (旗は 2: つながっている)。
//! - 無い番号と無い名前は、大きさの欄の他を全て 0 にして FALSE。どの答えも最後のエラーを変えない。
//!
//! 装置の説明と識別は参照機のグラフィックボードのもの (IDirectDraw7::GetDeviceIdentifier と同じ)。モニターは型番を持たない汎用のもの。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;

/// 関数の表。
pub static APIS: [Api; 1] = [
    api!(User32, "EnumDisplayDevicesA", enum_display_devices_a),
];

/// DISPLAY_DEVICEA の大きさ (cb)。
const SIZE: u32 = 424;
/// cb の後の欄の大きさ。
const BODY: usize = 420;
/// 画面の出る装置の名前。
pub(super) const ADAPTER_NAME: &[u8] = br"\\.\DISPLAY1";
/// 装置の名前の引数を読む上限 (これより長い名前の装置は無い)。
pub(super) const NAME_LIMIT: usize = 32;

/// DISPLAY_DEVICEA の中身 (どの文字列も欄に終わりの 0 を含めて収まる)。
struct Device {
    /// DeviceName (32 バイト)。
    name: &'static [u8],
    /// DeviceString (128 バイト)。
    text: &'static [u8],
    /// StateFlags。
    flags: u32,
    /// DeviceID (128 バイト)。
    id: &'static [u8],
    /// DeviceKey (128 バイト)。
    key: &'static [u8],
}

/// 画面の出る装置。
const ADAPTER: Device = Device {
    name: ADAPTER_NAME,
    text: b"NVIDIA GeForce RTX 2080 Ti",
    flags: 5,
    id: br"PCI\VEN_10DE&DEV_1E07&SUBSYS_37C41458&REV_A1",
    key: br"\Registry\Machine\System\CurrentControlSet\Control\Video\{73616B65-0000-0000-0000-000000000000}\0000",
};

/// つながるモニター。
const MONITOR: Device = Device {
    name: br"\\.\DISPLAY1\Monitor0",
    text: b"Generic PnP Monitor",
    flags: 2,
    id: br"MONITOR\Default_Monitor\{4d36e96e-e325-11ce-bfc1-08002be10318}\0000",
    key: br"\Registry\Machine\System\CurrentControlSet\Control\Class\{4d36e96e-e325-11ce-bfc1-08002be10318}\0000",
};

/// cb の後の欄 (`device` が無ければ全て 0)。
///
/// # 契約
/// - 後: 各番地の [`field_byte`] @test(sake::guests deskname::the_default_host_matches_windows)
///
/// 篩型で絞らない: 装置の表は定数 (写すだけ)
#[flux_rs::spec(fn(Option<&Device>) -> [u8; _])]
fn body(device: Option<&Device>) -> [u8; BODY] {
    let mut bytes = [0; BODY];
    if let Some(device) = device {
        for (at, slot) in bytes.iter_mut().enumerate() {
            *slot = field_byte(device, at);
        }
    }
    bytes
}

/// `device` の、cb の後の `at` バイト目。
///
/// # 契約
/// - 後: 名前・説明・旗・識別・鍵を欄の頭に置いたときのバイト。欄の残りは 0 @kani(display_device_fields)
///
/// 篩型で絞らない: 位置はどの値でも (欄の外は 0)
#[flux_rs::spec(fn(&Device, usize) -> u8)]
fn field_byte(device: &Device, at: usize) -> u8 {
    let flags = device.flags.to_le_bytes();
    let (start, field) = match at {
        ..32 => (0, device.name),
        32..160 => (32, device.text),
        160..164 => (160, &flags[..]),
        164..292 => (164, device.id),
        _ => (292, device.key),
    };
    field.get(at.saturating_sub(start)).copied().unwrap_or(0)
}

/// `EnumDisplayDevicesA(装置の名前, 番号, 受け取り先, 旗)`。
///
/// # 契約
/// - 拒む: 0 でない旗、424 でない cb (どちらも Windows で測っていない)、読めない名前、読み書きできない受け取り先は `Unsupported`
/// - 後: 名前と番号の装置を書いて TRUE、無ければ大きさの欄の他を 0 にして FALSE (最後のエラーは変えない) @test(sake::guests deskname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn enum_display_devices_a(ctx: &mut Ctx<'_, '_, User>, (name, index, out, flags): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "EnumDisplayDevicesA";
    if flags != 0 {
        return Err(unsupported(API, User32Case::DisplayDeviceFlags));
    }
    if abi::read_value::<u32>(ctx.process(), ctx.env(), Va::new(out)).or_unsupported(API, User32Case::UnreadableStructOut)? != SIZE {
        return Err(unsupported(API, User32Case::DisplayDeviceSize));
    }
    let listed = if name == 0 {
        Some(&ADAPTER)
    } else {
        let name = abi::read_c_string(ctx.process(), ctx.env(), Va::new(name), NAME_LIMIT).or_unsupported(API, User32Case::UnreadableName)?;
        name.is_some_and(|name| name.eq_ignore_ascii_case(ADAPTER_NAME)).then_some(&MONITOR)
    };
    let found = listed.filter(|_| index == 0);
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(out.wrapping_add(4)), &body(found)).or_unsupported(API, User32Case::UnwritableReceiver)?;
    Ok(Reply::Return(if found.is_some() { TRUE } else { FALSE }))
}
