//! ゲストの WAVEFORMATEX の読み取り。形式の計算は [`crate::format`]。

use sake_num::host_len;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Halt, refuse_fault};

use crate::builtin::every;
use crate::cases::Msacm32Case;
use crate::format::{Fields, Format, Head, TAG_PCM};

/// 番地 `at` の 16 ビットの欄 (形式の種類の番号か cbSize)。
pub(crate) fn short(guest: &mut Guest<'_>, at: Va) -> Result<u32, Halt> {
    let bytes = refuse_fault(guest.read::<2>(at), Msacm32Case::UnreadableArgs)?;
    Ok(u32::from(u16::from_le_bytes(bytes)))
}

/// 形式の種類の番号と、WAVEFORMATEX のバイト数。PCM は 16、他は cbSize を足す。
pub(crate) fn shape(guest: &mut Guest<'_>, at: Va) -> Result<(u32, u32), Halt> {
    let tag = short(guest, at)?;
    if tag == u32::from(TAG_PCM) {
        return Ok((tag, 16));
    }
    Ok((tag, short(guest, at.wrapping_add(16))?.saturating_add(18)))
}

/// 形式の `size` バイト。
pub(crate) fn taken(guest: &mut Guest<'_>, at: Va, size: u32) -> Result<Vec<u8>, Halt> {
    refuse_fault(guest.read_vec(at, host_len(size)), Msacm32Case::UnreadableArgs)
}

/// `at` の WAVEFORMATEX を読む。どの駆動部も知らない形式か、欄の合わない形式は `None`。Windows の他の駆動部の形式は扱わない。
///
/// IMA と Microsoft の平均のバイト数はどの値でもよい。
pub(crate) fn format(guest: &mut Guest<'_>, at: Va) -> Result<Option<Format>, Halt> {
    let words = refuse_fault(guest.words::<4>(at), Msacm32Case::UnreadableArgs)?;
    let extended = match Head::new(Fields::new(words)) {
        Head::Pcm(format) => return Ok(format),
        Head::Other(tag) if every().iter().any(|(_, driver)| driver.handles(tag)) => return Err(Halt::Refused(Msacm32Case::OtherCodec.into())),
        Head::Unfit | Head::Other(_) => return Ok(None),
        Head::Adpcm(extended) => extended,
    };
    let got = refuse_fault(guest.read_vec(at.wrapping_add(16), extended.extra_len()), Msacm32Case::UnreadableArgs)?;
    Ok(extended.check(&got))
}
