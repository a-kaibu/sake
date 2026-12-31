//! 復号した絵と音と、ビットレートをゲストへ書く。

use sake_mpeg1::Frame;
use sake_winapi::args::{Capacity, DataLength, MovieNumber, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{MADE_ONE, View, broken, made, refused, stream};
use crate::rows::{Row, bottom_up};
use crate::stream::Moment;

/// `MpegDecode(stream, from)`: 次の絵を復号し、見せる流れの時刻を書く。
///
/// # Errors
///
/// 壊れた動画は拒み、書けない番地は access violation。
///
/// # 契約
/// - 後: 復号できれば時刻を書いて 1、続きが要れば 0、終わりなら 2、絵を残したままの終わりなら 3 @test(what_is_fed_is_answered) @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
pub fn decode(mut view: View<'_>, (id, out): (MovieNumber, Va)) -> Result<Answer, Halt> {
    let from = match made(stream(view.movies, id)?.picture().map_err(refused)?) {
        Ok(from) => from,
        Err(answer) => return Ok(Answer::new(answer)),
    };
    view.guest.write(out, &from.0.to_le_bytes())?;
    Ok(Answer::new(MADE_ONE))
}

/// `MpegDraw(stream, bits, out)`: 最後に復号した絵の画素を書く。
///
/// # Errors
///
/// 復号した絵が無いか、描けない画素の形なら互換層の状態の誤り。書けない番地は access violation。
///
/// # 契約
/// - 後: RGB24 と RGB32 は下の行から 4 バイトの境へ、YUY2 は上の行から並べた画素 @test(what_is_fed_is_answered) @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
pub fn draw(mut view: View<'_>, (id, bits, out): (MovieNumber, Number, Va)) -> Result<Answer, Halt> {
    let frame = stream(view.movies, id)?.frame().ok_or(broken("復号した絵の無い動画"))?;
    let pixels = pixels(frame, bits.0).ok_or(broken("描けない画素の形"))?;
    view.guest.write(out, &pixels)?;
    Ok(Answer::new(0))
}

/// `MpegSound(stream, out, size, written)`: 次の PCM を多くて `size` バイト書く。
///
/// # Errors
///
/// 壊れた動画は拒み、書けない番地は access violation。
///
/// # 契約
/// - 後: 書けば書いたバイト数と 1、続きが要れば 0、終わりなら 2 @test(what_is_fed_is_answered) @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
pub fn sound(mut view: View<'_>, (id, out, size, written): (MovieNumber, Va, Capacity, Va)) -> Result<Answer, Halt> {
    let most = usize::try_from(size.get()).map_err(|_| broken("音の塊の大きさ"))?;
    let bytes = match made(stream(view.movies, id)?.sound(most).map_err(refused)?) {
        Ok(bytes) => bytes,
        Err(answer) => return Ok(Answer::new(answer)),
    };
    let count = u32::try_from(bytes.len()).map_err(|_| broken("音の塊の大きさ"))?;
    view.guest.write(out, &bytes)?;
    view.guest.write(written, &count.to_le_bytes())?;
    Ok(Answer::new(MADE_ONE))
}

/// `MpegBitRate(bytes, period)`: 一枚 `bytes` バイトの絵を `period` (100 ナノ秒) ごとに流す、一秒のビット数。
///
/// # Errors
///
/// 一枚の時間が 0 か、答えが 32 ビットに収まらなければ互換層の状態の誤り。
///
/// # 契約
/// - 後: [`crate::stream::bit_rate`] の答え @test(the_bit_rate_is_answered) @test(sake::guests japan::dsmovie::the_japanese_host_matches_windows)
pub fn bit_rate(_: View<'_>, (bytes, period): (DataLength, Number)) -> Result<Answer, Halt> {
    crate::stream::bit_rate(bytes.0, Moment(i64::from(period.0))).map(Answer::new).ok_or(broken("絵の一秒のビット数"))
}

/// 絵の、一画素 `bits` ビットの形の画素。16・24・32 のどれでもなければ `None`。
///
/// 16 は YUY2 (上の行から)、24 は B・G・R (下の行から、行は 4 バイトの境)、32 は B・G・R・0 (下の行から)。
fn pixels(frame: &Frame, bits: u32) -> Option<Vec<u8>> {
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
