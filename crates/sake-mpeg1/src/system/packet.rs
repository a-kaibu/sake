//! パケットとその時刻、システムの宣言を読む。

use sake_num::{Absent, OrAbsent as _};
use crate::Broken;
use crate::bits::Bits;
use super::*;

/// システムヘッダの中身から、あるはずのストリームを読む (2.4.3.2 節)。
///
/// # 契約
/// - 後: 6 バイトの上限と印の後に 3 バイトずつ並ぶ、番号の中の映像と音 @test(the_heads_tell_the_speed_and_the_streams)
pub(super) fn read_declared(packet: &[u8]) -> Declared {
    let ids = || packet.get(6..).absent_default(Absent::PastEnd).as_chunks::<3>().0.iter().map(|[id, ..]| *id);
    Declared { video: ids().any(|id| (0xe0..=0xef).contains(&id)), audio: ids().any(|id| (0xc0..=0xdf).contains(&id)) }
}

/// 長さとその分の中身と、その後。
pub(super) type Sized<'a> = Option<(&'a [u8], &'a [u8])>;

/// 2 バイトの長さとその中身に分ける。`ended` なら、途中で終わる最後の組はある分だけ。
///
/// # 契約
/// - 拒む: `ended` なのに長さが無ければ [`Broken::Cut`]
/// - 後: (中身, その後)。`ended` でなく、まだ揃っていなければ `None` @test(packets_split_by_their_stream) @test(any_cut_of_the_stream_splits_the_same)
pub(super) fn sized(data: &[u8], ended: bool) -> Result<Sized<'_>, Broken> {
    let Some((length, body)) = data.split_first_chunk::<2>() else {
        return if ended { Err(Broken::Cut) } else { Ok(None) };
    };
    let length = usize::from(u16::from_be_bytes(*length));
    match body.split_at_checked(length) {
        None if ended => Ok(Some((body, &[]))),
        parts => Ok(parts),
    }
}

/// 組の頭 (2.4.3.3 節) を読む。
///
/// # 契約
/// - 拒む: 途中で終われば [`Broken::Cut`]、印が仕様の外なら [`Broken::Header`]
/// - 後: 見せる時刻 (あれば) と中身 @test(packets_split_by_their_stream)
pub(super) fn read_packet(packet: &[u8]) -> Result<(Option<Ticks>, &[u8]), Broken> {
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
/// - 失敗: 変えうる bits — 読めた所まで進む
pub(super) fn read_ticks(bits: &mut Bits<'_>) -> Result<Ticks, Broken> {
    bits.skip(4)?;
    let high = u64::from(bits.take(3)?);
    bits.skip(1)?;
    let middle = u64::from(bits.take(15)?);
    bits.skip(1)?;
    let low = u64::from(bits.take(15)?);
    Ok(Ticks((high << 30).saturating_add(middle << 15).saturating_add(low)))
}
