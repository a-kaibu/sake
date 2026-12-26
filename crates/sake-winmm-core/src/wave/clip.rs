//! MCI の鳴らす WAVE のファイルの中身。

use sake_save::Save;
use sake_num::host_len;
use super::pcm::{Pcm, WaveFormat};

/// RIFF の塊の名前。
const RIFF: u32 = u32::from_le_bytes(*b"RIFF");

/// 開いた WAVE のファイル。
#[derive(Clone, Debug, Save)]
pub struct Clip {
    /// 形式。
    #[save(1)]
    pub pcm: Pcm,
    /// 一秒のバイト数。
    #[save(2)]
    pub rate: u32,
    /// サンプルのバイト (整数のフレーム)。
    #[save(3)]
    pub data: Vec<u8>,
    /// 鳴らせるバイト数 (`data` の長さ)。
    #[save(4)]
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
    #[must_use]
    pub fn parse(file: &[u8]) -> Option<Clip> {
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
fn pcm(content: &[u8]) -> Option<(Pcm, u32)> {
    let [kind, rate, average, layout] = words::<4>(content)?;
    let half = |word: u32| {
        let [a, b, c, d] = word.to_le_bytes();
        (u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]))
    };
    let ((tag, channels), (block, bits)) = (half(kind), half(layout));
    Some((Pcm::new(WaveFormat { tag, channels, rate, avg: average, block, bits }).ok()?, average))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::Clip;

    proptest! {
        /// どんなバイト列でも読むか断り、読めた中身は整数のフレームで長さと合う。書いた WAVE は同じ中身で読める。
        #[test]
        fn any_bytes_are_read_or_refused(noise in proptest::collection::vec(any::<u8>(), 0..80), data in proptest::collection::vec(any::<u8>(), 0..64)) {
            if let Some(clip) = Clip::parse(&file(&[], &noise)) {
                prop_assert!(clip.len.is_multiple_of(4));
            }
            if let Some(clip) = Clip::parse(&noise) {
                prop_assert_eq!(clip.data.len(), usize::try_from(clip.len).unwrap());
            }
            let whole: Vec<u8> = data.iter().copied().take(data.len() & !3).collect();
            let clip = Clip::parse(&file(&[], &whole)).unwrap();
            prop_assert_eq!(clip.data, whole);
        }
    }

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
}
