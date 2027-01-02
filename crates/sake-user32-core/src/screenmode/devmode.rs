//! 番号ごとの設定と、DEVMODE の並び。

use sake_geom::Size;
use sake_winapi::encoding::Encoding;
use super::{written, BARE, CURRENT, DEPTHS, REGISTRY, SIZES, Screens};

/// dmFields: 今と登録の設定、番号の順の設定、大きさと周波数だけの設定。
const CURRENT_FIELDS: u32 = 0x207C_00A0;
const MODE_FIELDS: u32 = 0x007C_0080;
const BARE_FIELDS: u32 = 0x0058_0000;
/// 画面のドライバの dmSpecVersion と dmDriverVersion (どちらも 0x0401)。
const VERSIONS: u32 = 0x0401_0401;
/// 画面の書き換えの周波数。
pub const FREQUENCY: u32 = 64;
/// 今の設定の dmLogPixels (W だけが書く)。
const LOG_PIXELS: u16 = 96;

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
    pub size: Size<u32>,
}

/// 番号の順の設定のビット数と大きさ。
///
/// # 契約
/// - 拒む: 並びより後の番号なら `None`
/// - 後: 番号を大きさの数で割った商のビット数と、余りの大きさ。x64 のプログラムは 32 ビットだけ @test(listed_modes_by_program_width)
fn mode(index: u32, wide_program: bool) -> Option<(u32, Size<u32>)> {
    let depths: &[u32] = if wide_program { &[32] } else { &DEPTHS };
    let count = u32::try_from(SIZES.len()).ok()?;
    let depth = depths.get(usize::try_from(index.checked_div(count)?).ok()?)?;
    let (width, height) = *SIZES.get(usize::try_from(index.checked_rem(count)?).ok()?)?;
    Some((*depth, Size { width, height }))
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
pub fn pieces(setting: Setting, text: Encoding, len: u32) -> Vec<(u32, Vec<u8>)> {
    let (versions, fields, name, pixels) = match setting.kind {
        Kind::Current => (VERSIONS, CURRENT_FIELDS, &b"CDD"[..], LOG_PIXELS),
        Kind::Registry => (VERSIONS, CURRENT_FIELDS, &b"CDD"[..], 0),
        Kind::Bare => (0, BARE_FIELDS, &b""[..], 0),
        Kind::Listed => (VERSIONS, MODE_FIELDS, &b"cdd"[..], 0),
    };
    let head = words(&[versions, len, fields]);
    let tail = words(&[setting.bits, setting.size.width, setting.size.height, 0, FREQUENCY]);
    let mut all = match text {
        Encoding::Ansi => {
            let mut head = head;
            // dmPosition から dmCollate までと、dmFormName の終端。
            head.extend_from_slice(&[0; 27]);
            let mut name = name.to_vec();
            name.push(0);
            vec![(0, name), (32, head), (104, tail)]
        }
        Encoding::Wide => {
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
    all.push((written(text), (written(text)..len).map(|_| 0).collect()));
    for (at, bytes) in &mut all {
        *bytes = (*at..len).zip(bytes.iter()).map(|(_, &byte)| byte).collect();
    }
    all.retain(|(_, bytes)| !bytes.is_empty());
    all
}
