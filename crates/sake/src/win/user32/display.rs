//! 画面の設定: EnumDisplaySettingsA と、装置の列挙 (`devices`) と、ChangeDisplaySettingsA (試しは `change`、画面を替えるのは `switch`)。
//!
//! 今の設定は画面の大きさの 32 ビット、64 Hz。番号の順の設定は 13 の大きさを 32・16・8 ビットの順に
//! 並べた 39 個 (guest/screen.golden の Windows 実機)。SDL 1.2 の DIB_VideoInit は今の設定と、番号の順の
//! 全ての設定を読む。0xFFFFFFFD 番は大きさと 64 Hz だけの設定である。装置名は画面の装置の名前だけが通り、登録の設定は始めの画面 (切り替えなければ今の設定と同じ) (guest/screendev.golden)。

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
use self::devices::{NAME_ROOM, enum_display_devices_a, enum_display_devices_w};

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
/// ENUM_REGISTRY_SETTINGS (始めの画面の設定)。
const ENUM_REGISTRY_SETTINGS: u32 = 0xFFFF_FFFE;
/// ENUM_REGISTRY_SETTINGS の一つ前の番号 (大きさと周波数だけの設定)。
const ENUM_BARE_SETTINGS: u32 = 0xFFFF_FFFD;
/// ただ一つの画面の装置の名 (EnumDisplayDevicesA の DeviceName、GetMonitorInfoA の szDevice、GetAdapterIdentifier の DeviceName)。
const DEVICE: &[u8] = b"\\\\.\\DISPLAY1";
/// Windows が書く dmSize (DEVMODEA の dmICMMethod より前の大きさ)。
const DEVMODE_SIZE: u32 = 124;
/// DEVMODEA の dmSize (と dmDriverExtra)・dmSpecVersion・dmBitsPerPel の位置。
const DM_SIZE: u32 = 36;
const DM_SPEC_VERSION: u32 = 32;
const DM_BITS: u32 = 104;
/// 画面のドライバの dmSpecVersion と dmDriverVersion (どちらも 0x0401)。
const VERSIONS: u32 = 0x0401_0401;
/// dmPosition から dmCollate までの 0 の語の数と、その後の dmFormName の終端の一バイト。
const ZEROS: usize = 27;
/// 今の設定の dmFields: DM_POSITION・DM_BITSPERPEL・DM_PELSWIDTH・DM_PELSHEIGHT・DM_DISPLAYFLAGS・
/// DM_DISPLAYFREQUENCY・DM_DISPLAYORIENTATION・DM_DISPLAYFIXEDOUTPUT。
const CURRENT_FIELDS: u32 = 0x207C_00A0;
/// 番号の順の設定の dmFields: DM_DISPLAYORIENTATION・DM_BITSPERPEL・DM_PELSWIDTH・DM_PELSHEIGHT・
/// DM_DISPLAYFLAGS・DM_DISPLAYFREQUENCY。
const MODE_FIELDS: u32 = 0x007C_0080;
/// ENUM_BARE_SETTINGS の dmFields: DM_PELSWIDTH・DM_PELSHEIGHT・DM_DISPLAYFREQUENCY。
const BARE_FIELDS: u32 = 0x0058_0000;
/// 画面のビット数と書き換えの周波数。
const BITS: u32 = 32;
pub(in crate::win) const FREQUENCY: u32 = 64;
/// 番号の順の設定の大きさ (ビット数ごとに同じ並び)。
pub(in crate::win) const SIZES: [(u32, u32); 13] = [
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

/// 一つの設定の、番号の種類で変わる欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Setting {
    /// dmDeviceName (終端の 0 まで書く)。
    name: &'static [u8],
    /// dmSpecVersion と dmDriverVersion。
    versions: u32,
    /// dmFields。
    fields: u32,
    /// dmBitsPerPel。
    bits: u32,
    /// dmPelsWidth と dmPelsHeight。
    size: (u32, u32),
}

/// 画面 `screen` の幅と高さ。
///
/// # 契約
/// - 後: [`Screen::size`] の二つの語 @kani(user_display_settings)
///
/// 篩型で絞らない: 画面の種類ごとに決まった値を写すだけ
#[flux_rs::spec(fn(Screen) -> (u32, u32))]
const fn pixels(screen: Screen) -> (u32, u32) {
    let (width, height) = screen.size();
    (width.cast_unsigned(), height.cast_unsigned())
}

/// `index` 番の設定。
///
/// # 契約
/// - 拒む: 番号の順の 39 個でも、0xFFFFFFFD 以上でもない番号なら `None`
/// - 後: 今の設定は今の画面 `now`、登録の設定は始めの画面 `home` (CDS_FULLSCREEN の切り替えは登録に書かない) で、他の欄は同じ (名前 CDD、版 0x0401、32 ビット)。その一つ前の番号は名前・版・ビット数の無い今の大きさ。番号の順の設定は名前 cdd と、その番号のビット数と大きさ @kani(user_display_settings)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, [Screen; 2]) -> Option<Setting>)]
fn setting(index: u32, [now, home]: [Screen; 2]) -> Option<Setting> {
    let current = |screen: Screen| Setting { name: b"CDD\0", versions: VERSIONS, fields: CURRENT_FIELDS, bits: BITS, size: pixels(screen) };
    match index {
        ENUM_CURRENT_SETTINGS => Some(current(now)),
        ENUM_REGISTRY_SETTINGS => Some(current(home)),
        ENUM_BARE_SETTINGS => Some(Setting { name: b"\0", versions: 0, fields: BARE_FIELDS, bits: 0, size: pixels(now) }),
        _ => {
            let (bits, size) = mode(index)?;
            Some(Setting { name: b"cdd\0", versions: VERSIONS, fields: MODE_FIELDS, bits, size })
        }
    }
}

/// 番号 `index` の画面の設定: dmFields とビット数と大きさ。
///
/// # 契約
/// - 拒む: 読めない装置名と、画面の大きさを替えた後の 0xFFFFFFFD 番なら `End`
/// - 後: まず dmSize (124) と dmDriverExtra (0) を書く (失敗しても残る)。画面の装置 (NULL か、大文字と小文字を区別しない `\\.\DISPLAY1`) でない装置名は FALSE。設定 ([`setting`]) のある番号は DEVMODEA の dmDeviceName (終端まで)・dmSpecVersion から dmCollate まで (dmSize は 124、dmDriverExtra と dmPosition から先は 0)・dmFormName の終端・dmBitsPerPel から dmDisplayFrequency まで (64 Hz) を書いて TRUE。他の番号は FALSE (最後のエラーは変えない)。書けなければ access violation @test(sake::guests screendev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn enum_display_settings_a(ctx: &mut Ctx<'_, '_, User>, (device, index, devmode): (u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "EnumDisplaySettingsA";
    let base = Va::new(devmode);
    if let Err(fault) = abi::write_bytes(ctx.core().process, ctx.env(), base.wrapping_add(DM_SIZE), &DEVMODE_SIZE.to_le_bytes()).or_raise(at)? {
        return Ok(fault);
    }
    if device != 0 {
        let name = abi::read_c_string(ctx.process(), ctx.env(), Va::new(device), NAME_ROOM).or_unsupported(API, User32Case::UnreadableName)?;
        if !name.is_some_and(|name| name.eq_ignore_ascii_case(DEVICE)) {
            return Ok(Reply::Return(FALSE));
        }
    }
    let screens = [ctx.dll().desktop.screen, ctx.dll().desktop.home];
    if index == ENUM_BARE_SETTINGS && screens[0] != screens[1] {
        return Err(unsupported(API, User32Case::DisplayBareAfterChange));
    }
    let Some(setting) = setting(index, screens) else {
        return Ok(Reply::Return(FALSE));
    };
    let mut head = crate::guest::le_bytes(&[setting.versions, DEVMODE_SIZE, setting.fields]);
    head.extend_from_slice(&[0; ZEROS]);
    let tail = crate::guest::le_bytes(&[setting.bits, setting.size.0, setting.size.1, 0, FREQUENCY]);
    let written = [(0, setting.name), (DM_SPEC_VERSION, head.as_slice()), (DM_BITS, tail.as_slice())]
        .into_iter()
        .try_for_each(|(offset, bytes)| abi::write_bytes(ctx.core().process, ctx.env(), base.wrapping_add(offset), bytes));
    Ok(written.or_raise(at)?.err().unwrap_or(Reply::Return(TRUE)))
}
