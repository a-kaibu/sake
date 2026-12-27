//! 画面の設定の列挙: EnumDisplaySettingsA・W・ExA・ExW (guest/screendev.golden・dispex.golden)。
//!
//! 今の設定は画面の大きさの 32 ビット、64 Hz。番号の順の設定は 13 の大きさをビット数ごとに並べたもので、32 ビットの
//! プログラムは 32・16・8 ビットの 39 個、x64 のプログラムは 32 ビットの 13 個 (Windows が 8・16 ビットを写して見せるのは 32
//! ビットのプログラムだけ)。0xFFFFFFFD 番は大きさと 64 Hz だけの設定。装置名は画面の装置の名前だけが通り、登録の設定は
//! 始めの画面。
//!
//! Ex の関数は呼び出し元の dmSize まで書いて dmSize を変えず、失敗では何も書かない。他の二つは先に dmSize (124 か 188) を
//! 書き、失敗しても残る。

#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_winapi::args::{Flags, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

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
/// dmFields: 今と登録の設定、番号の順の設定、大きさと周波数だけの設定。
const CURRENT_FIELDS: u32 = 0x207C_00A0;
const MODE_FIELDS: u32 = 0x007C_0080;
const BARE_FIELDS: u32 = 0x0058_0000;
/// 画面のドライバの dmSpecVersion と dmDriverVersion (どちらも 0x0401)。
const VERSIONS: u32 = 0x0401_0401;
/// 画面の書き換えの周波数。
const FREQUENCY: u32 = 64;
/// 今の設定の dmLogPixels (W だけが書く)。
const LOG_PIXELS: u16 = 96;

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

/// 番号の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 今の設定。
    Current,
    /// 登録の設定 (W の dmLogPixels が 0 の他は今の設定と同じ形)。
    Registry,
    /// 大きさと周波数だけ。
    Bare,
    /// 番号の順の設定。
    Listed,
}

/// 一つの設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setting {
    /// 番号の種類。
    pub kind: Kind,
    /// dmBitsPerPel。
    pub bits: u32,
    /// dmPelsWidth と dmPelsHeight。
    pub size: (u32, u32),
}

/// 番号の順の設定のビット数と大きさ。
///
/// # 契約
/// - 拒む: 並びより後の番号なら `None`
/// - 後: 番号を大きさの数で割った商のビット数と、余りの大きさ。x64 のプログラムは 32 ビットだけ @test(listed_modes_by_program_width)
fn mode(index: u32, wide_program: bool) -> Option<(u32, (u32, u32))> {
    let depths: &[u32] = if wide_program { &[32] } else { &DEPTHS };
    let count = u32::try_from(SIZES.len()).ok()?;
    let depth = depths.get(usize::try_from(index.checked_div(count)?).ok()?)?;
    let size = SIZES.get(usize::try_from(index.checked_rem(count)?).ok()?)?;
    Some((*depth, *size))
}

/// `index` 番の設定。
///
/// # 契約
/// - 拒む: 番号の順の設定でも 0xFFFFFFFD 以上でもない番号なら `None`
/// - 後: 今の設定は今の画面、登録の設定は始めの画面の 32 ビット。その一つ前の番号はビット数の無い今の大きさ。番号の順の設定はその番号のビット数と大きさ @test(listed_modes_by_program_width)
#[must_use]
pub fn setting(index: u32, screens: Screens, wide_program: bool) -> Option<Setting> {
    let Screens { now, home } = screens;
    match index {
        CURRENT => Some(Setting { kind: Kind::Current, bits: 32, size: now }),
        REGISTRY => Some(Setting { kind: Kind::Registry, bits: 32, size: home }),
        BARE => Some(Setting { kind: Kind::Bare, bits: 0, size: now }),
        _ => {
            let (bits, size) = mode(index, wide_program)?;
            Some(Setting { kind: Kind::Listed, bits, size })
        }
    }
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

/// DEVMODE の先頭から `len` バイトのうちに書く欄 (位置とバイトの並び)。dmSize の欄には `len` を書く。
///
/// # 契約
/// - 後: 欄はどれも `len` の内側で、重ならず、位置の順 @test(pieces_stay_inside)
#[must_use]
pub fn pieces(setting: Setting, text: Text, len: u32) -> Vec<(u32, Vec<u8>)> {
    let (versions, fields, name, pixels) = match setting.kind {
        Kind::Current => (VERSIONS, CURRENT_FIELDS, &b"CDD"[..], LOG_PIXELS),
        Kind::Registry => (VERSIONS, CURRENT_FIELDS, &b"CDD"[..], 0),
        Kind::Bare => (0, BARE_FIELDS, &b""[..], 0),
        Kind::Listed => (VERSIONS, MODE_FIELDS, &b"cdd"[..], 0),
    };
    let head = words(&[versions, len, fields]);
    let tail = words(&[setting.bits, setting.size.0, setting.size.1, 0, FREQUENCY]);
    let mut all = match text {
        Text::Narrow => {
            let mut head = head;
            // dmPosition から dmCollate までと、dmFormName の終端。
            head.extend_from_slice(&[0; 27]);
            let mut name = name.to_vec();
            name.push(0);
            vec![(0, name), (32, head), (104, tail)]
        }
        Text::Wide => {
            let mut bytes: Vec<u8> = name.iter().flat_map(|&unit| [unit, 0]).collect();
            bytes.resize(64, 0);
            bytes.extend(head);
            // dmPosition から dmFormName の終わりまで。
            bytes.resize(166, 0);
            bytes.extend(pixels.to_le_bytes());
            bytes.extend(tail);
            vec![(0, bytes)]
        }
    };
    // dmICMMethod から後は 0。
    all.push((text.written(), (text.written()..len).map(|_| 0).collect()));
    for (at, bytes) in &mut all {
        *bytes = (*at..len).zip(bytes.iter()).map(|(_, &byte)| byte).collect();
    }
    all.retain(|(_, bytes)| !bytes.is_empty());
    all
}

/// 装置名が NULL か画面の装置の名か。
fn names_the_screen(guest: &mut Guest<'_>, device: Va, text: Text) -> Result<bool, Halt> {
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
