//! フレームのヘッダー。

use sake_save::Save;
use crate::Broken;
use crate::bits::Bits;
use super::*;

/// 音のチャンネル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Channels {
    /// 一つ。
    #[save(1)]
    One,
    /// 二つ (左と右)。
    #[save(2)]
    Two,
}

/// フレームのヘッダ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Header {
    /// 標本の速さ (Hz)。
    #[save(1)]
    pub rate: u32,
    /// チャンネル。
    #[save(2)]
    pub channels: Channels,
    /// フレームのバイト数 (ヘッダを含む)。
    #[save(3)]
    pub(super) size: usize,
    #[save(4)]
    pub(super) layout: Layout,
    /// 二つのチャンネルが別々の標本を持つ副帯域の数。
    #[save(5)]
    pub(super) separate: usize,
}

impl Header {
    /// フレームの頭 (同期の 12 ビットから) を読む。
    ///
    /// # 契約
    /// - 拒む: 途中で終われば [`Broken::Cut`]、層 II でないか、値が予約か自由な書式なら [`Broken::Header`]
    /// - 後: 大きさと量子化の選び方の決まったヘッダ @test(frames_decode_to_the_measured_samples)
    /// - 失敗: 変えうる bits — 読めた所まで進む
    pub(super) fn read(bits: &mut Bits<'_>) -> Result<Header, Broken> {
        // 同期 12 ビット、MPEG-1 の印、層 II (10)。
        if bits.take(15)? != 0x7ffe {
            return Err(Broken::Header);
        }
        let checked = !bits.flag()?;
        let pick = |code: u32, list: &[u32]| usize::try_from(code).ok().and_then(|code| list.get(code).copied()).ok_or(Broken::Header);
        let kilobits = pick(bits.take(4)?.checked_sub(1).ok_or(Broken::Header)?, &BIT_RATES)?;
        let rate = pick(bits.take(2)?, &SAMPLE_RATES)?;
        let padding = bits.take(1)?;
        bits.skip(1)?;
        let (mode, extension) = (bits.take(2)?, bits.take(2)?);
        // 著作権・原本・強調。
        bits.skip(4)?;
        if checked {
            bits.skip(16)?;
        }
        let channels = if mode == 3 { Channels::One } else { Channels::Two };
        let separate = match mode {
            1 => usize::try_from(extension).map_err(|_| Broken::Header)?.saturating_add(1).saturating_mul(4),
            _ => BANDS,
        };
        let each = if channels == Channels::Two { kilobits / 2 } else { kilobits };
        let layout = match (each, rate) {
            (..=48, 32_000) => Layout::D,
            (..=48, _) => Layout::C,
            (..=80, _) | (_, 48_000) => Layout::A,
            _ => Layout::B,
        };
        let size = kilobits.saturating_mul(144_000).checked_div(rate).ok_or(Broken::Header)?.saturating_add(padding);
        Ok(Header { rate, channels, size: usize::try_from(size).map_err(|_| Broken::Header)?, layout, separate })
    }
}
