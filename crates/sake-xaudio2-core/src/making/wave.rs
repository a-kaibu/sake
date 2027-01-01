//! ゲストの WAVEFORMATEX と、その後ろの欄の読み取り。

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use crate::adpcm::Adpcm;
use crate::format::{EXTENSIBLE, Wave, Wide};
use sake_num::{guid, with_data1};

/// 番地の WAVEFORMATEX と、Microsoft ADPCM か WAVE_FORMAT_EXTENSIBLE ならその後ろの欄。
pub(super) fn read(guest: &mut Guest<'_>, at: Va) -> Result<Wave, Halt> {
    let [t0, t1, c0, c1, r0, r1, r2, r3, a0, a1, a2, a3, l0, l1, b0, b1, x0, x1] = guest.read::<18>(at)?;
    let mut wave = Wave {
        tag: u16::from_le_bytes([t0, t1]),
        channels: u16::from_le_bytes([c0, c1]),
        rate: u32::from_le_bytes([r0, r1, r2, r3]),
        average: u32::from_le_bytes([a0, a1, a2, a3]),
        align: u16::from_le_bytes([l0, l1]),
        bits: u16::from_le_bytes([b0, b1]),
        extra: u16::from_le_bytes([x0, x1]),
        wide: None,
        adpcm: None,
    };
    // Microsoft ADPCM (wFormatTag 2) の後ろの欄。
    if wave.tag == 2 && wave.extra == 32 {
        let [f0, f1, n0, n1] = guest.read::<4>(at.wrapping_add(18))?;
        let pairs = pairs_of(guest.read::<28>(at.wrapping_add(22))?);
        wave.adpcm = Some(Adpcm { frames: u16::from_le_bytes([f0, f1]), count: u16::from_le_bytes([n0, n1]), pairs });
    }
    if wave.tag == EXTENSIBLE {
        // cbSize から配置までの 8 バイトと、形式の GUID。
        let [_, _, v0, v1, m0, m1, m2, m3] = guest.read::<8>(at.wrapping_add(16))?;
        let subtype = guest.read::<16>(at.wrapping_add(24))?;
        wave.wide = Some(Wide { valid: u16::from_le_bytes([v0, v1]), mask: u32::from_le_bytes([m0, m1, m2, m3]), kind: tag_of(subtype) });
    }
    Ok(wave)
}

/// 並んだ 7 組の係数。
fn pairs_of(bytes: [u8; 28]) -> [[i16; 2]; 7] {
    let mut pairs = [[0i16; 2]; 7];
    let halves = bytes.as_chunks::<2>().0.iter().map(|two| i16::from_le_bytes(*two));
    for (half, value) in pairs.iter_mut().flatten().zip(halves) {
        *half = value;
    }
    pairs
}

/// 形式の番号の GUID (KSDATAFORMAT_SUBTYPE: {番号-0000-0010-8000-00AA00389B71}) なら、その番号。
fn tag_of(subtype: [u8; 16]) -> Option<u16> {
    let [low, high, ..] = subtype;
    let tag = u16::from_le_bytes([low, high]);
    (subtype == with_data1(guid(0x0000_0000_0000_0010_8000_00AA_0038_9B71), u32::from(tag))).then_some(tag)
}
