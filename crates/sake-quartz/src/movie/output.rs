//! 復号した絵と音と、ビットレートをゲストへ書く。

use sake_quartz_core::rows::{Row, bottom_up};
use sake_mpeg1::Frame;
use sake::end::End;
use sake::guest::Va;
use sake::win::args::{Capacity, DataLength, MovieNumber, Number};
use sake::win::ctx::Ctx;
use sake::win::{Reply, state};
use super::super::Quartz;
use sake_quartz_core::stream::Moment;
use super::*;

/// `MpegDecode(stream, from)`: 次の絵を復号し、見せる流れの時刻を書く。
///
/// # 契約
/// - 拒む: 壊れた動画は `Unsupported`
/// - 後: 復号できれば時刻を書いて 1、続きが要れば 0、終わりなら 2、絵を残したままの終わりなら 3。書けない番地は access violation @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 復号した後で書けない
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (MovieNumber, Va)) -> Result<Reply, End>)]
pub(crate) fn mpeg_decode(ctx: &mut Ctx<'_, '_, Quartz>, (id, out): (MovieNumber, Va)) -> Result<Reply, End> {
    let from = match made(stream(ctx, id)?.picture().map_err(refused)?) {
        Ok(from) => from,
        Err(answer) => return Ok(Reply::Return(answer)),
    };
    Ok(match ctx.write_or_raise(out, &from.0.to_le_bytes())? {
        Ok(()) => Reply::Return(MADE_ONE),
        Err(reply) => reply,
    })
}

/// `MpegDraw(stream, bits, out)`: 最後に復号した絵の画素を書く。
///
/// # 契約
/// - 拒む: 復号した絵が無いか、描けない画素の形なら互換層の状態の誤り
/// - 後: RGB24 と RGB32 は下の行から 4 バイトの境へ、YUY2 は上の行から並べた画素。書けない番地は access violation @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (MovieNumber, Number, Va)) -> Result<Reply, End>)]
pub(crate) fn mpeg_draw(ctx: &mut Ctx<'_, '_, Quartz>, (id, bits, out): (MovieNumber, Number, Va)) -> Result<Reply, End> {
    let frame = stream(ctx, id)?.frame().ok_or(state("復号した絵の無い動画"))?;
    let pixels = pixels(frame, bits.0).ok_or(state("描けない画素の形"))?;
    Ok(match ctx.write_or_raise(out, &pixels)? {
        Ok(()) => Reply::Return(0),
        Err(reply) => reply,
    })
}

/// `MpegSound(stream, out, size, written)`: 次の PCM を多くて `size` バイト書く。
///
/// # 契約
/// - 拒む: 壊れた動画は `Unsupported`
/// - 後: 書けば書いたバイト数と 1、続きが要れば 0、終わりなら 2。書けない番地は access violation @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 復号した後で書けない
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (MovieNumber, Va, Capacity, Va)) -> Result<Reply, End>)]
pub(crate) fn mpeg_sound(ctx: &mut Ctx<'_, '_, Quartz>, (id, out, size, written): (MovieNumber, Va, Capacity, Va)) -> Result<Reply, End> {
    let most = usize::try_from(size.get()).map_err(|_| state("音の塊の大きさ"))?;
    let bytes = match made(stream(ctx, id)?.sound(most).map_err(refused)?) {
        Ok(bytes) => bytes,
        Err(answer) => return Ok(Reply::Return(answer)),
    };
    let count = u32::try_from(bytes.len()).map_err(|_| state("音の塊の大きさ"))?;
    if let Err(reply) = ctx.write_or_raise(out, &bytes)? {
        return Ok(reply);
    }
    Ok(match ctx.write_or_raise(written, &count.to_le_bytes())? {
        Ok(()) => Reply::Return(MADE_ONE),
        Err(reply) => reply,
    })
}

/// `MpegBitRate(bytes, period)`: 一枚 `bytes` バイトの絵を `period` (100 ナノ秒) ごとに流す、一秒のビット数。
///
/// # 契約
/// - 拒む: 一枚の時間が 0 か、答えが 32 ビットに収まらなければ互換層の状態の誤り
/// - 後: [`sake_quartz_core::stream::bit_rate`] の答え @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, (DataLength, Number)) -> Result<Reply, End>)]
pub(crate) fn mpeg_bit_rate(_: &mut Ctx<'_, '_, Quartz>, (bytes, period): (DataLength, Number)) -> Result<Reply, End> {
    sake_quartz_core::stream::bit_rate(bytes.0, Moment(i64::from(period.0))).map(Reply::Return).ok_or(state("絵の一秒のビット数"))
}

/// 絵の、一画素 `bits` ビットの形の画素。
///
/// # 契約
/// - 拒む: 16・24・32 のどれでもなければ `None`
/// - 後: 16 は YUY2 (上の行から)、24 は B・G・R (下の行から、行は 4 バイトの境)、32 は B・G・R・0 (下の行から) @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
pub(super) fn pixels(frame: &Frame, bits: u32) -> Option<Vec<u8>> {
    let kept = match bits {
        16 => return Some(frame.yuy2()),
        24 => 3,
        32 => 4,
        _ => return None,
    };
    let mut whole = Vec::new();
    frame.bgrx(&mut whole);
    Some(bottom_up(&whole, Row { width: usize::from(frame.size().width()), kept }))
}
