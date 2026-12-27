//! 画面の設定の列挙: EnumDisplaySettingsA・W・ExA・ExW (guest/screendev.golden・dispex.golden)。
//!
//! 今の設定は画面の大きさの 32 ビット、64 Hz。番号の順の設定は 13 の大きさをビット数ごとに並べたもので、32 ビットの
//! プログラムは 32・16・8 ビットの 39 個、x64 のプログラムは 32 ビットの 13 個 (Windows が 8・16 ビットを写して見せるのは 32
//! ビットのプログラムだけ)。0xFFFFFFFD 番は大きさと 64 Hz だけの設定。装置名は画面の装置の名前だけが通り、登録の設定は
//! 始めの画面。
//!
//! Ex の関数は呼び出し元の dmSize まで書いて dmSize を変えず、失敗では何も書かない。他の二つは先に dmSize (124 か 188) を
//! 書き、失敗しても残る。

mod devmode;
#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_winapi::args::{Flags, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

pub use devmode::{FREQUENCY, Kind, Setting, pieces, setting};

/// ENUM_CURRENT_SETTINGS。
pub const CURRENT: u32 = 0xFFFF_FFFF;
/// ENUM_REGISTRY_SETTINGS (始めの画面の設定)。
pub const REGISTRY: u32 = 0xFFFF_FFFE;
/// ENUM_REGISTRY_SETTINGS の一つ前の番号 (大きさと周波数だけの設定)。
pub const BARE: u32 = 0xFFFF_FFFD;
/// 番号の順の設定の大きさ (ビット数ごとに同じ並び)。
pub const SIZES: [(u32, u32); 13] = [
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
/// 32 ビットのプログラムの番号の順の設定のビット数の並び。
pub const DEPTHS: [u32; 3] = [32, 16, 8];
/// 画面の装置の名。
const DEVICE: &[u8] = b"\\\\.\\DISPLAY1";
/// 装置の名の欄の文字の数 (終わりの 0 を含む)。
const NAME_ROOM: usize = 32;
sake_core::cases! {
    /// 画面の設定の列挙の扱わない使い方。
    ScreenModeCase {
        UnreadableName = "読めないか 31 文字より長い装置名",
        ExFlags = "0・2・4 でない旗の EnumDisplaySettingsEx",
        ExSize = "欄の全てより小さいか構造体より大きい dmSize、0 でない dmDriverExtra の EnumDisplaySettingsEx",
        BareAfterChange = "画面の大きさを替えた後の 0xFFFFFFFD 番",
    }
}

fn refused(case: ScreenModeCase) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 文字の幅ごとの DEVMODE の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    /// DEVMODEA。
    Narrow,
    /// DEVMODEW。
    Wide,
}

impl Text {
    /// dmSize の欄の位置。
    const fn size_at(self) -> u32 {
        match self {
            Text::Narrow => 36,
            Text::Wide => 68,
        }
    }

    /// Ex でない関数が書く dmSize (dmICMMethod より前)。
    const fn written(self) -> u32 {
        match self {
            Text::Narrow => 124,
            Text::Wide => 188,
        }
    }

    /// DEVMODE の大きさ。
    const fn whole(self) -> u32 {
        match self {
            Text::Narrow => 156,
            Text::Wide => 220,
        }
    }
}

/// 今の画面と始めの画面の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screens {
    /// 今の画面の大きさ。
    pub now: (u32, u32),
    /// 始めの画面の大きさ。
    pub home: (u32, u32),
}

/// 列挙が読むもの。
pub struct View<'a> {
    /// 画面の大きさ。
    pub screens: Screens,
    /// x64 のプログラムか。
    pub wide_program: bool,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 装置名が NULL か画面の装置の名か。
pub(crate) fn names_the_screen(guest: &mut Guest<'_>, device: Va, text: Text) -> Result<bool, Halt> {
    if device.get() == 0 {
        return Ok(true);
    }
    let name: Option<Vec<u16>> = match text {
        Text::Narrow => guest.c_string(device, NAME_ROOM)?.map(|bytes| bytes.into_iter().map(u16::from).collect()),
        Text::Wide => guest.wide_string(device, NAME_ROOM)?,
    };
    let name = name.ok_or_else(|| refused(ScreenModeCase::UnreadableName))?;
    Ok(name.len() == DEVICE.len() && name.iter().zip(DEVICE).all(|(&unit, &byte)| u8::try_from(unit).is_ok_and(|unit| unit.eq_ignore_ascii_case(&byte))))
}

fn found(view: &mut View<'_>, text: Text, device: Va, index: Index) -> Result<Option<Setting>, Halt> {
    if !names_the_screen(&mut view.guest, device, text)? {
        return Ok(None);
    }
    if index.0 == BARE && view.screens.now != view.screens.home {
        return Err(refused(ScreenModeCase::BareAfterChange));
    }
    Ok(setting(index.0, view.screens, view.wide_program))
}

fn write(guest: &mut Guest<'_>, devmode: Va, pieces: &[(u32, Vec<u8>)]) -> Result<(), Halt> {
    pieces.iter().try_for_each(|(offset, bytes)| guest.write(devmode.wrapping_add(*offset), bytes))
}

/// Ex でない列挙。
fn enumerate(mut view: View<'_>, text: Text, device: Va, index: Index, devmode: Va) -> Result<Answer, Halt> {
    view.guest.write(devmode.wrapping_add(text.size_at()), &text.written().to_le_bytes())?;
    let Some(setting) = found(&mut view, text, device, index)? else { return Ok(Answer::new(FALSE)) };
    write(&mut view.guest, devmode, &pieces(setting, text, text.written()))?;
    Ok(Answer::new(TRUE))
}

/// Ex の列挙。
fn enumerate_ex(mut view: View<'_>, text: Text, device: Va, index: Index, devmode: Va, flags: Flags) -> Result<Answer, Halt> {
    if !matches!(flags.0, 0 | 2 | 4) {
        return Err(refused(ScreenModeCase::ExFlags));
    }
    let word = u32::from_le_bytes(view.guest.read(devmode.wrapping_add(text.size_at()))?);
    // 上の半分は dmDriverExtra。
    if !(Text::Narrow.written()..=text.whole()).contains(&word) {
        return Err(refused(ScreenModeCase::ExSize));
    }
    let Some(setting) = found(&mut view, text, device, index)? else { return Ok(Answer::new(FALSE)) };
    write(&mut view.guest, devmode, &pieces(setting, text, word))?;
    Ok(Answer::new(TRUE))
}

/// EnumDisplaySettingsA。
///
/// # 契約
/// - 拒む: 読めないか長い装置名、画面の大きさを替えた後の 0xFFFFFFFD 番は `Halt`。書けなければ access violation
/// - 後: 先に dmSize (124) と dmDriverExtra (0) を書く。画面の装置の設定 ([`setting`]) のある番号は [`pieces`] を書いて TRUE、他は FALSE (最後のエラーは変えない) @test(sake::guests screendev::the_default_host_matches_windows) @test(answers_and_failures)
pub fn enum_display_settings_a(view: View<'_>, (device, index, devmode): (Va, Index, Va)) -> Result<Answer, Halt> {
    enumerate(view, Text::Narrow, device, index, devmode)
}

/// EnumDisplaySettingsW。
///
/// # 契約
/// - 拒む: [`enum_display_settings_a`] と同じ
/// - 後: dmSize が 188 の DEVMODEW で、他は [`enum_display_settings_a`] と同じ @test(sake::guests dispex::the_default_host_matches_windows) @test(answers_and_failures)
pub fn enum_display_settings_w(view: View<'_>, (device, index, devmode): (Va, Index, Va)) -> Result<Answer, Halt> {
    enumerate(view, Text::Wide, device, index, devmode)
}

/// EnumDisplaySettingsExA。
///
/// # 契約
/// - 拒む: 0・2・4 でない旗、124 から 156 の外の dmSize と 0 でない dmDriverExtra、[`enum_display_settings_a`] の拒むものは `Halt`
/// - 後: 設定のある番号は dmSize まで書いて TRUE (dmSize は変えない)、他は何も書かずに FALSE @test(sake::guests dispex::the_default_host_matches_windows) @test(answers_and_failures)
pub fn enum_display_settings_ex_a(view: View<'_>, (device, index, devmode, flags): (Va, Index, Va, Flags)) -> Result<Answer, Halt> {
    enumerate_ex(view, Text::Narrow, device, index, devmode, flags)
}

/// EnumDisplaySettingsExW。
///
/// # 契約
/// - 拒む: 0・2・4 でない旗、124 から 220 の外の dmSize と 0 でない dmDriverExtra、[`enum_display_settings_a`] の拒むものは `Halt`
/// - 後: [`enum_display_settings_ex_a`] と同じ @test(sake::guests dispex::the_default_host_matches_windows) @test(answers_and_failures)
pub fn enum_display_settings_ex_w(view: View<'_>, (device, index, devmode, flags): (Va, Index, Va, Flags)) -> Result<Answer, Halt> {
    enumerate_ex(view, Text::Wide, device, index, devmode, flags)
}
