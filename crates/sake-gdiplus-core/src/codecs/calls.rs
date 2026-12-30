//! 形式の一覧の関数。起きていないときに呼ぶと Windows は落ちる。

use sake_gdiplus_rules::codecs::{DECODERS, ENCODERS, List, written};
use sake_gdiplus_rules::status::Status;
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::GdiplusCase;
use crate::objects::answer;

#[cfg(test)]
mod tests;

/// 形式の一覧の関数の借りる状態。
pub struct State<'a> {
    /// GDI+ が起きているか。
    pub running: bool,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 起きていなければ `StoppedCodecs`。
fn awake(state: &State<'_>) -> Result<(), Halt> {
    if state.running { Ok(()) } else { Err(Halt::Refused(GdiplusCase::StoppedCodecs.into())) }
}

/// 長さ `length` の 32 ビットの値。収まらなければ `ManyPoints`。
fn word(length: usize) -> Result<u32, Halt> {
    match u32::try_from(length) {
        Ok(word) => Ok(word),
        Err(core::num::TryFromIntError { .. }) => Err(Halt::Refused(GdiplusCase::ManyPoints.into())),
    }
}

/// 一覧 `list` の数とバイト数を順に書く。
fn tell_size(state: &mut State<'_>, list: List, (count, bytes): (Va, Va)) -> Result<Answer, Halt> {
    awake(state)?;
    let (number, total) = (word(list.number())?, word(list.size())?);
    state.guest.write(count, &number.to_le_bytes())?;
    state.guest.write(bytes, &total.to_le_bytes())?;
    Ok(answer(Status::Ok))
}

/// 一覧 `list` を `out` へ書く。
fn tell_codecs(state: &mut State<'_>, list: List, (count, bytes, out): (DataLength, DataLength, Va)) -> Result<Answer, Halt> {
    awake(state)?;
    let fits = word(list.number())? == count.0 && word(list.size())? == bytes.0;
    if !fits || out.get() == 0 {
        return Ok(answer(Status::GenericError));
    }
    let Some(found) = written(list, out.get()) else { return Err(Halt::Refused(GdiplusCase::ManyPoints.into())) };
    state.guest.write(out, &found)?;
    Ok(answer(Status::Ok))
}

/// `GdipGetImageDecodersSize(数の出力先, バイト数の出力先)`。
///
/// # 契約
/// - 拒む: 起きていないときは `StoppedCodecs`、書けなければ access violation
/// - 後: 数とバイト数を順に書いて Ok @test(sake_gdiplus_core::codecs::calls::tests::the_lists_are_told_in_full)
pub fn get_image_decoders_size(mut state: State<'_>, outs: (Va, Va)) -> Result<Answer, Halt> {
    tell_size(&mut state, DECODERS, outs)
}

/// `GdipGetImageDecoders(数, バイト数, 出力先)`。
///
/// # 契約
/// - 拒む: 起きていないときは `StoppedCodecs`、書けなければ access violation
/// - 後: 数かバイト数が違うか、出力先が NULL なら GenericError で何も書かない。他は一覧の並びだけを書いて Ok (求めるバイト数の残りは書かない) @test(sake_gdiplus_core::codecs::calls::tests::the_lists_are_told_in_full)
pub fn get_image_decoders(mut state: State<'_>, args: (DataLength, DataLength, Va)) -> Result<Answer, Halt> {
    tell_codecs(&mut state, DECODERS, args)
}

/// `GdipGetImageEncodersSize(数の出力先, バイト数の出力先)`。
///
/// # 契約
/// - 拒む: 起きていないときは `StoppedCodecs`、書けなければ access violation
/// - 後: 数とバイト数を順に書いて Ok @test(sake_gdiplus_core::codecs::calls::tests::the_lists_are_told_in_full)
pub fn get_image_encoders_size(mut state: State<'_>, outs: (Va, Va)) -> Result<Answer, Halt> {
    tell_size(&mut state, ENCODERS, outs)
}

/// `GdipGetImageEncoders(数, バイト数, 出力先)`。
///
/// # 契約
/// - 拒む: 起きていないときは `StoppedCodecs`、書けなければ access violation
/// - 後: 数かバイト数が違うか、出力先が NULL なら GenericError で何も書かない。他は一覧の並びだけを書いて Ok @test(sake_gdiplus_core::codecs::calls::tests::the_lists_are_told_in_full)
pub fn get_image_encoders(mut state: State<'_>, args: (DataLength, DataLength, Va)) -> Result<Answer, Halt> {
    tell_codecs(&mut state, ENCODERS, args)
}
