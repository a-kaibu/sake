//! 対数の法と GSM の形式の欄。

use crate::format::{Fields, TAG_GSM};
use crate::pcm::{Channels, Pcm};

/// G.711 の標準の欄。
///
/// # 契約
/// - 後: ブロックはチャンネルの数、平均はそれと周波数の (32 ビットで回る) 積 @kani(acm_law_shapes)
#[must_use]
pub const fn law_fields(tag: u16, pcm: Pcm) -> Fields {
    let (count, rate) = (pcm.channels.number(), pcm.rate.get());
    Fields { tag, channels: count, rate, average: rate.wrapping_mul(pcm.channels.count()), align: count, bits: 8 }
}

/// GSM 6.10 の一ブロックのバイト数。
pub const GSM_ALIGN: u16 = 65;

/// GSM 6.10 の一ブロックのフレームの数。
pub const GSM_SAMPLES: u16 = 320;

/// GSM 6.10 の標準の欄。
///
/// # 契約
/// - 拒む: 二つのチャンネルなら `None`
/// - 後: 平均は、周波数とブロックのバイト数の積を、フレームの数で割った切り捨ての値 @kani(acm_law_shapes)
#[must_use]
pub fn gsm_fields(pcm: Pcm) -> Option<Fields> {
    if pcm.channels != Channels::Mono {
        return None;
    }
    let bytes = u64::from(pcm.rate.get()).checked_mul(u64::from(GSM_ALIGN))?.checked_div(u64::from(GSM_SAMPLES))?;
    Some(Fields { tag: TAG_GSM, channels: 1, rate: pcm.rate.get(), average: u32::try_from(bytes).ok()?, align: GSM_ALIGN, bits: 0 })
}
