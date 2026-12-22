//! 画面の設定: EnumDisplaySettingsA と、装置の列挙 (`devices`) と、ChangeDisplaySettingsA (試しは `change`、画面を替えるのは `switch`)。
//!
//! 今の設定は画面の大きさの 32 ビット、64 Hz。番号の順の設定は 13 の大きさを 32・16・8 ビットの順に
//! 並べた 39 個 (guest/screen.golden の Windows 実機)。SDL 1.2 の DIB_VideoInit は今の設定と、番号の順の
//! 全ての設定を読む。装置の名は NULL か `\\.\DISPLAY1` で、レジストリの設定は始めの画面 (切り替えなければ今の設定と同じ)。

pub(in crate::win::user32) mod change;
mod devices;
pub(in crate::win::user32) mod switch;

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::run::Screen;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::Reply;
use self::change::change_display_settings_a;
use self::devices::{enum_display_devices_a, enum_display_devices_w};

#[cfg(kani)]
mod proofs;

/// 画面の設定の関数。
pub static APIS: [Api; 4] = [
    api!(User32, "ChangeDisplaySettingsA", change_display_settings_a),
    api!(User32, "EnumDisplayDevicesA", enum_display_devices_a),
    api!(User32, "EnumDisplayDevicesW", enum_display_devices_w),
    api!(User32, "EnumDisplaySettingsA", enum_display_settings_a),
];

/// ENUM_CURRENT_SETTINGS。
const ENUM_CURRENT_SETTINGS: u32 = 0xFFFF_FFFF;
/// ENUM_REGISTRY_SETTINGS。
const ENUM_REGISTRY_SETTINGS: u32 = 0xFFFF_FFFE;
/// ただ一つの画面の装置の名 (EnumDisplayDevicesA の DeviceName、GetMonitorInfoA の szDevice、GetAdapterIdentifier の DeviceName)。
const DEVICE: &[u8] = b"\\\\.\\DISPLAY1";
/// Windows が書く dmSize (DEVMODEA の dmICMMethod より前の大きさ)。
const DEVMODE_SIZE: u32 = 124;
/// DEVMODEA の dmSize・dmPosition・dmBitsPerPel の位置。
const DM_SIZE: u32 = 36;
const DM_POSITION: u32 = 44;
const DM_BITS: u32 = 104;
/// 今の設定の dmFields: DM_POSITION・DM_BITSPERPEL・DM_PELSWIDTH・DM_PELSHEIGHT・DM_DISPLAYFLAGS・
/// DM_DISPLAYFREQUENCY・DM_DISPLAYORIENTATION・DM_DISPLAYFIXEDOUTPUT。
const CURRENT_FIELDS: u32 = 0x207C_00A0;
/// 番号の順の設定の dmFields: DM_DISPLAYORIENTATION・DM_BITSPERPEL・DM_PELSWIDTH・DM_PELSHEIGHT・
/// DM_DISPLAYFLAGS・DM_DISPLAYFREQUENCY。
const MODE_FIELDS: u32 = 0x007C_0080;
/// 画面のビット数と書き換えの周波数。
const BITS: u32 = 32;
pub(super) const FREQUENCY: u32 = 64;
/// 番号の順の設定の大きさ (ビット数ごとに同じ並び)。
const SIZES: [(u32, u32); 13] = [
    (640, 480),
    (800, 600),
    (1024, 768),
    (1152, 864),
    (1280, 720),
    (1280, 800),
    (1280, 1024),
    (1366, 768),
    (1440, 900),
    (1600, 900),
    (1600, 1200),
    (1680, 1050),
    (1920, 1080),
];
/// 番号の順の設定のビット数の並び。
const DEPTHS: [u32; 3] = [32, 16, 8];

/// 番号の順の設定のビット数と大きさ。
///
/// # 契約
/// - 拒む: 39 個より後の番号なら `None`
/// - 後: 番号を大きさの数で割った商のビット数と、余りの大きさ @test(the_screen_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> Option<(u32, (u32, u32))>)]
fn mode(index: u32) -> Option<(u32, (u32, u32))> {
    let count = u32::try_from(SIZES.len()).ok()?;
    let depth = DEPTHS.get(usize::try_from(index.checked_div(count)?).ok()?)?;
    let size = SIZES.get(usize::try_from(index.checked_rem(count)?).ok()?)?;
    Some((*depth, *size))
}

/// 番号 `index` の画面の設定: dmFields とビット数と大きさ。
///
/// # 契約
/// - 拒む: 今の設定でもレジストリの設定でもなく、[`mode`] に無い番号なら `None`
/// - 後: 今の設定は今の画面 `now`、レジストリの設定は始めの画面 `home` (CDS_FULLSCREEN の切り替えはレジストリに書かない)、他は [`mode`] の設定 @kani(user_display_settings) @test(sake::guests screen::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32, [Screen; 2]) -> Option<(u32, u32, (u32, u32))>)]
fn settings(index: u32, [now, home]: [Screen; 2]) -> Option<(u32, u32, (u32, u32))> {
    let screen = match index {
        ENUM_CURRENT_SETTINGS => now,
        ENUM_REGISTRY_SETTINGS => home,
        _ => return mode(index).map(|(bits, size)| (MODE_FIELDS, bits, size)),
    };
    let (width, height) = screen.size();
    Some((CURRENT_FIELDS, BITS, (width.cast_unsigned(), height.cast_unsigned())))
}

/// # 契約
/// - 拒む: 読めないか、ただ一つの画面の名より長い装置名なら `End`
/// - 後: 今の設定 (ENUM_CURRENT_SETTINGS) なら DEVMODEA の dmSize (124)・dmDriverExtra (0)・dmFields と、dmPosition (0, 0)・dmDisplayOrientation (0)・dmDisplayFixedOutput (0)、dmBitsPerPel から dmDisplayFrequency まで (32 ビット、画面の大きさ、64 Hz) を書いて TRUE。39 個の番号の順の設定は dmSize・dmDriverExtra・dmFields と、dmPosition から dmDisplayFixedOutput まで (0)、dmBitsPerPel から dmDisplayFrequency までを書いて TRUE。その後の番号と、画面の名 (大文字と小文字は同じ) でない装置名は、dmSize と dmDriverExtra だけを書いて FALSE (最後のエラーは変えない)。書けなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn enum_display_settings_a(ctx: &mut Ctx<'_, '_, User>, (device, index, devmode): (u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "EnumDisplaySettingsA";
    let named = if device == 0 {
        true
    } else {
        let name = abi::read_c_string(ctx.core().process, ctx.env(), Va::new(device), DEVICE.len().saturating_add(1)).or_fault()?.map_err(|_| unsupported(API, User32Case::DeviceName))?;
        name.ok_or(unsupported(API, User32Case::DeviceName))?.eq_ignore_ascii_case(DEVICE)
    };
    let base = Va::new(devmode);
    let screens = [ctx.dll().desktop.screen, ctx.dll().desktop.home];
    let found = if named { settings(index, screens) } else { None };
    let Some((fields, bits, (width, height))) = found else {
        let written = abi::write_bytes(ctx.core().process, ctx.env(), base.wrapping_add(DM_SIZE), &DEVMODE_SIZE.to_le_bytes());
        return Ok(written.or_raise(at)?.err().unwrap_or(Reply::Return(FALSE)));
    };
    let bytes = |words: &[u32]| -> Vec<u8> { crate::guest::le_bytes(words) };
    let head = bytes(&[DEVMODE_SIZE, fields]);
    let union = bytes(&[0, 0, 0, 0]);
    let tail = bytes(&[bits, width, height, 0, FREQUENCY]);
    let written = [(DM_SIZE, &head), (DM_POSITION, &union), (DM_BITS, &tail)]
        .into_iter()
        .try_for_each(|(offset, bytes)| abi::write_bytes(ctx.core().process, ctx.env(), base.wrapping_add(offset), bytes));
    Ok(written.or_raise(at)?.err().unwrap_or(Reply::Return(TRUE)))
}
