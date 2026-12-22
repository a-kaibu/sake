//! 多重化されたストリーム (ISO/IEC 11172-1) を、映像と音の要素ストリームに分ける。

use crate::Broken;
use crate::bits::Bits;

/// 90 kHz を単位とする見せる時刻 (33 ビット)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ticks(u64);

impl Ticks {
    /// 90 kHz の数。
    ///
    /// # 契約
    /// - 後: 33 ビットに収まる数 @test(packets_split_by_their_stream)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u64)]
    pub const fn count(self) -> u64 {
        self.0
    }
}

/// 一つの要素ストリーム。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Elementary {
    /// 中身。
    pub data: Vec<u8>,
    /// 最初に書かれた見せる時刻。
    pub start: Option<Ticks>,
}

/// 分けた映像と音。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Streams {
    /// 最初の映像のストリーム。
    pub video: Option<Elementary>,
    /// 最初の音のストリーム。
    pub audio: Option<Elementary>,
}

/// 選んでいるストリーム: 番号と中身。
type Chosen = Option<(u8, Elementary)>;

impl Streams {
    /// 多重化されたストリーム `data` を分ける。
    ///
    /// # 契約
    /// - 拒む: パックの頭 (00 00 01 BA) で始まらなければ [`Broken::Header`]、組の頭が仕様の外なら [`Broken`]
    /// - 後: 番号が最初に現れた映像と音の、全ての組の中身をつないだもの @test(packets_split_by_their_stream)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(&[u8]) -> Result<Streams, Broken>)]
    pub fn of(data: &[u8]) -> Result<Streams, Broken> {
        if !data.starts_with(&[0, 0, 1, 0xba]) {
            return Err(Broken::Header);
        }
        let (mut video, mut audio): (Chosen, Chosen) = (None, None);
        let mut rest = data;
        while let Some(at) = rest.windows(3).position(|three| three == [0, 0, 1]) {
            let after = rest.get(at.saturating_add(3)..).ok_or(Broken::Cut)?;
            let Some((&id, body)) = after.split_first() else { break };
            let chosen = match id {
                0xe0..=0xef => &mut video,
                0xc0..=0xdf => &mut audio,
                // 詰め物・私用のストリーム・システムヘッダは長さの分を飛ばす。
                0xbb..=0xbf | 0xf0..=0xff => {
                    rest = sized(body)?.1;
                    continue;
                }
                _ => {
                    rest = body;
                    continue;
                }
            };
            let (packet, next) = sized(body)?;
            rest = next;
            let (chosen, stream) = chosen.get_or_insert_with(|| (id, Elementary::default()));
            if *chosen == id {
                let (start, payload) = read_packet(packet)?;
                stream.start = stream.start.or(start);
                stream.data.extend_from_slice(payload);
            }
        }
        let stream = |chosen: Chosen| chosen.map(|(_, stream)| stream);
        Ok(Streams { video: stream(video), audio: stream(audio) })
    }
}

/// 2 バイトの長さとその中身に分ける。ファイルが途中で終わる最後の組は、ある分だけ。
///
/// # 契約
/// - 拒む: 長さが無ければ [`Broken::Cut`]
/// - 後: (中身, その後) @test(packets_split_by_their_stream)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> Result<(&[u8], &[u8]), Broken>)]
fn sized(data: &[u8]) -> Result<(&[u8], &[u8]), Broken> {
    let (length, body) = data.split_first_chunk::<2>().ok_or(Broken::Cut)?;
    let length = usize::from(u16::from_be_bytes(*length));
    Ok(body.split_at_checked(length).unwrap_or((body, &[])))
}

/// 組の頭 (2.4.3.3 節) を読む。
///
/// # 契約
/// - 拒む: 途中で終われば [`Broken::Cut`]、印が仕様の外なら [`Broken::Header`]
/// - 後: 見せる時刻 (あれば) と中身 @test(packets_split_by_their_stream)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> Result<(Option<Ticks>, &[u8]), Broken>)]
fn read_packet(packet: &[u8]) -> Result<(Option<Ticks>, &[u8]), Broken> {
    let stuffing = packet.iter().take_while(|byte| **byte == 0xff).count();
    let mut rest = packet.get(stuffing..).ok_or(Broken::Cut)?;
    if rest.first().is_some_and(|byte| byte >> 6 == 1) {
        // 受け側の入れ物の大きさ。
        rest = rest.get(2..).ok_or(Broken::Cut)?;
    }
    let (skip, timed) = match rest.first().ok_or(Broken::Cut)? {
        0x20..=0x2f => (5, true),
        0x30..=0x3f => (10, true),
        0x0f => (1, false),
        _ => return Err(Broken::Header),
    };
    let start = if timed { Some(read_ticks(&mut Bits::new(rest))?) } else { None };
    Ok((start, rest.get(skip..).ok_or(Broken::Cut)?))
}

/// 4 ビットの印の後の、3・15・15 ビットに分けた時刻を読む。
///
/// # 契約
/// - 拒む: 途中で終われば [`Broken::Cut`]
/// - 後: 33 ビットの時刻 @test(packets_split_by_their_stream)
/// - 変える: bits
/// - 失敗: 変えうる bits — 読めた所まで進む
fn read_ticks(bits: &mut Bits<'_>) -> Result<Ticks, Broken> {
    bits.skip(4)?;
    let high = u64::from(bits.take(3)?);
    bits.skip(1)?;
    let middle = u64::from(bits.take(15)?);
    bits.skip(1)?;
    let low = u64::from(bits.take(15)?);
    Ok(Ticks(high << 30 | middle << 15 | low))
}

#[cfg(test)]
mod tests;
