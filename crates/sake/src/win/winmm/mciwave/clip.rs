//! MCI の鳴らす WAVE のファイルの中身と、時の単位。

use crate::guest::host_len;
use super::super::device::Pcm;
use super::super::mmio::chunk::RIFF;

/// 位置と長さの単位 (MCI_FORMAT_*)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(in crate::win::winmm) enum Unit {
    /// ミリ秒 (MCI_FORMAT_MILLISECONDS)。
    Millis,
    /// バイト (MCI_FORMAT_BYTES)。
    Bytes,
    /// フレーム (MCI_FORMAT_SAMPLES)。
    Samples,
}

impl Unit {
    /// MCI_FORMAT_* の番号の単位。
    ///
    /// # 契約
    /// - 拒む: WAVE の装置に無い番号なら `None`
    /// - 後: 0 はミリ秒、8 はバイト、9 はフレーム @kani(mci_units)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(u32) -> Option<Unit>)]
    pub(in crate::win::winmm) const fn of(word: u32) -> Option<Unit> {
        match word {
            0 => Some(Unit::Millis),
            8 => Some(Unit::Bytes),
            9 => Some(Unit::Samples),
            _ => None,
        }
    }

    /// MCI_FORMAT_* の番号。
    ///
    /// # 契約
    /// - 後: [`Unit::of`] で同じ単位に戻る番号 @kani(mci_units)
    ///
    /// 篩型で絞らない: どの単位でも (番号を選ぶだけ)
    #[flux_rs::spec(fn(Unit) -> u32)]
    pub(in crate::win::winmm) const fn word(self) -> u32 {
        match self {
            Unit::Millis => 0,
            Unit::Bytes => 8,
            Unit::Samples => 9,
        }
    }

    /// status の time format の答え。
    ///
    /// # 契約
    /// - 後: 単位の英語の名前 @test(sake::guests mciwave::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どの単位でも (名前を選ぶだけ)
    #[flux_rs::spec(fn(Unit) -> &str)]
    pub(in crate::win::winmm) const fn name(self) -> &'static str {
        match self {
            Unit::Millis => "milliseconds",
            Unit::Bytes => "bytes",
            Unit::Samples => "samples",
        }
    }

    /// `bytes` バイトの位置を、この単位にする。`rate` は一秒のバイト数、`block` は一フレームのバイト数。
    ///
    /// # 契約
    /// - 後: バイトはそのまま、フレームは切り捨て、ミリ秒は最も近い整数 (半分は切り上げ)。32 ビットの上限で止まる @kani(mci_positions) @test(sake::guests mciwave::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどれでも (0 の割る数は 1 として割る)
    #[flux_rs::spec(fn(Unit, u32, u32, u32) -> u32)]
    pub(super) fn measure(self, bytes: u32, rate: u32, block: u32) -> u32 {
        match self {
            Unit::Millis => scaled(bytes, 1000, rate),
            Unit::Bytes => bytes,
            Unit::Samples => bytes.checked_div(block).unwrap_or(bytes),
        }
    }

    /// この単位の `value` の位置のバイト。
    ///
    /// # 契約
    /// - 後: ミリ秒は最も近いバイト (半分は切り上げ)、フレームは掛け、フレームの初めへ切り捨てる。32 ビットの上限で止まる @kani(mci_positions) @test(sake::guests mciwave::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどれでも (上限で止まる)
    #[flux_rs::spec(fn(Unit, u32, u32, u32) -> u32)]
    pub(super) fn place(self, value: u32, rate: u32, block: u32) -> u32 {
        let bytes = match self {
            Unit::Millis => scaled(value, rate, 1000),
            Unit::Bytes => value,
            Unit::Samples => value.saturating_mul(block),
        };
        bytes.saturating_sub(bytes.checked_rem(block).unwrap_or(0))
    }
}

/// `value * times / over` の最も近い整数。
///
/// # 契約
/// - 後: 半分は切り上げた商。割る数が 0 なら 0、32 ビットに収まらなければ上限 @kani(mci_positions)
///
/// 篩型で絞らない: 値はどれでも (64 ビットで計算する)
#[flux_rs::spec(fn(u32, u32, u32) -> u32)]
fn scaled(value: u32, times: u32, over: u32) -> u32 {
    let product = u64::from(value).saturating_mul(u64::from(times)).saturating_add(u64::from(over >> 1));
    let quotient = product.checked_div(u64::from(over)).unwrap_or(0).min(u64::from(u32::MAX));
    let [b0, b1, b2, b3, _, _, _, _] = quotient.to_le_bytes();
    u32::from_le_bytes([b0, b1, b2, b3])
}

/// 開いた WAVE のファイル。
#[derive(Clone, Debug)]
pub(super) struct Clip {
    /// 形式。
    pub pcm: Pcm,
    /// 一秒のバイト数。
    pub rate: u32,
    /// サンプルのバイト (整数のフレーム)。
    pub data: Vec<u8>,
    /// 鳴らせるバイト数 (`data` の長さ)。
    pub len: u32,
}

impl Clip {
    /// WAVE のファイルの全体 `file` を読む。
    ///
    /// # 契約
    /// - 拒む: RIFF の WAVE でないか、PCM の fmt の塊か data の塊が無いか、中身がファイルの終わりを越えるか、整数のフレームでなければ `None`
    /// - 後: 形式と、data の塊の中身 @test(a_wave_file_is_read)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(&[u8]) -> Option<Clip>)]
    pub(super) fn parse(file: &[u8]) -> Option<Clip> {
        let [id, _, form] = words::<3>(file)?;
        if id != RIFF || form != u32::from_le_bytes(*b"WAVE") {
            return None;
        }
        let (mut format, mut rest) = (None, file.get(12..)?);
        loop {
            let [id, size] = words::<2>(rest)?;
            let body = rest.get(8..)?;
            let content = body.get(..host_len(size))?;
            match (&id.to_le_bytes(), format) {
                (b"fmt ", _) => format = Some(pcm(content)?),
                (b"data", Some((pcm, rate))) => {
                    let whole = size.checked_rem(u32::from(Pcm::block(pcm))) == Some(0);
                    return whole.then(|| Clip { pcm, rate, data: content.to_vec(), len: size });
                }
                _ => {}
            }
            rest = body.get(host_len(size.checked_add(size & 1)?)..)?;
        }
    }
}

/// 初めの `N` 個の小さい端の語。
///
/// # 契約
/// - 拒む: 足りなければ `None`
/// - 後: 初めの `N` 個の語 @test(a_wave_file_is_read)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<[u32; N]>)]
fn words<const N: usize>(bytes: &[u8]) -> Option<[u32; N]> {
    let chunks = bytes.as_chunks::<4>().0.first_chunk::<N>()?;
    Some(chunks.map(u32::from_le_bytes))
}

/// fmt の塊の形式と、一秒のバイト数。
///
/// # 契約
/// - 拒む: 16 バイトに足りないか、waveOut の開けない形式なら `None`
/// - 後: 形式と nAvgBytesPerSec @test(a_wave_file_is_read)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<(Pcm, u32)>)]
fn pcm(content: &[u8]) -> Option<(Pcm, u32)> {
    let [kind, rate, average, layout] = words::<4>(content)?;
    let half = |word: u32| {
        let [a, b, c, d] = word.to_le_bytes();
        (u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]))
    };
    let ((tag, channels), (block, bits)) = (half(kind), half(layout));
    Some((Pcm::new(tag, channels, rate, average, block, bits).ok()?, average))
}

#[cfg(test)]
mod tests {
    use super::{Clip, Unit};

    fn file(extra: &[u8], data: &[u8]) -> Vec<u8> {
        let mut out = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0\x22\x56\0\0\x88\x58\x01\0\x04\0\x10\0".to_vec();
        out.extend(extra);
        out.extend(b"data");
        out.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
        out.extend(data);
        out
    }

    /// 形式と中身を読み、間の塊 (奇数の長さは一つ詰める) を飛ばし、壊れた中身は断る。
    #[test]
    fn a_wave_file_is_read() {
        let clip = Clip::parse(&file(b"LIST\x03\0\0\0abc\0", &[1, 2, 3, 4])).unwrap();
        assert_eq!((clip.pcm.rate(), clip.pcm.channels(), clip.pcm.bits(), clip.rate, clip.len, clip.data), (22050, 2, 16, 88200, 4, vec![1, 2, 3, 4]));
        assert!(Clip::parse(&file(b"", &[1, 2, 3])).is_none());
        let whole = file(b"", &[1, 2, 3, 4]);
        for end in 0..whole.len() {
            assert!(Clip::parse(whole.get(..end).unwrap()).is_none(), "{end}");
        }
    }

    /// Windows 実機の長さ: 8000 バイト毎秒の 2000 フレームは 250 ミリ秒、22050 Hz の 2000 フレームは 91 ミリ秒。
    #[test]
    fn lengths_match_windows() {
        assert_eq!(Unit::Millis.measure(2000, 8000, 1), 250);
        assert_eq!(Unit::Millis.measure(8000, 88200, 4), 91);
        assert_eq!(Unit::Samples.measure(8000, 88200, 4), 2000);
        assert_eq!(Unit::Millis.place(100, 8000, 1), 800);
    }
}
