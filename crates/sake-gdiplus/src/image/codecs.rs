//! `GdipGetImageDecoders(Size)` と `GdipGetImageEncoders(Size)`。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::DataLength;
use sake::win::ctx::Ctx;
use sake_gdiplus_rules::codecs::{DECODERS, ENCODERS, List, written};

use crate::Gdiplus;
use crate::cases::GdiplusCase;
use crate::objects;
use crate::status::{Answer, Status};

/// 形式の一覧の関数。
pub static APIS: [Api; 4] = [
    api!(Gdiplus, "GdipGetImageDecodersSize", get_image_decoders_size),
    api!(Gdiplus, "GdipGetImageDecoders", get_image_decoders),
    api!(Gdiplus, "GdipGetImageEncodersSize", get_image_encoders_size),
    api!(Gdiplus, "GdipGetImageEncoders", get_image_encoders),
];

/// 形式の数とバイト数を書く。
///
/// # 契約
/// - 拒む: 起きていないときは `StoppedCodecs` (Windows は落ちる)
/// - 後: 数とバイト数を書いて Ok。書けなければ access violation @test(sake::guests gdipcodec::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ポインタはどの値でも
fn tell_size(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, list: List, (count, bytes): (Va, Va)) -> Result<Reply, End> {
    if objects::stopped(ctx).is_some() {
        return Err(unsupported(api, GdiplusCase::StoppedCodecs));
    }
    let number = u32::try_from(list.number()).map_err(|_| unsupported(api, GdiplusCase::ManyPoints))?;
    let total = u32::try_from(list.size()).map_err(|_| unsupported(api, GdiplusCase::ManyPoints))?;
    objects::tell_pair(ctx, [(count, number), (bytes, total)])
}

/// 形式の一覧を書く。
///
/// # 契約
/// - 拒む: 起きていないときは `StoppedCodecs`
/// - 後: 数かバイト数が違うか、出力先が NULL なら GenericError で何も書かない。他は答えの並びだけを書いて Ok (求めるバイト数の残りは書かない)。書けなければ access violation @test(sake::guests gdipcodec::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの引数はどの値でも
fn tell_codecs(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, list: List, (count, bytes, out): (DataLength, DataLength, Va)) -> Result<Reply, End> {
    if objects::stopped(ctx).is_some() {
        return Err(unsupported(api, GdiplusCase::StoppedCodecs));
    }
    let fits = usize::try_from(count.0).is_ok_and(|count| count == list.number()) && usize::try_from(bytes.0).is_ok_and(|bytes| bytes == list.size());
    if !fits || out.get() == 0 {
        return Ok(Status::GenericError.reply());
    }
    let base = out.get();
    let answer = written(list, base).ok_or_else(|| unsupported(api, GdiplusCase::ManyPoints))?;
    Ok(ctx.write_or_raise(out, &answer)?.err().unwrap_or(Status::Ok.reply()))
}

/// `GdipGetImageDecodersSize(数の出力先, バイト数の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_size`] の拒むもの
/// - 後: [`tell_size`] の答え @test(sake::guests gdipcodec::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va)) -> Result<Reply, End>)]
fn get_image_decoders_size(ctx: &mut Ctx<'_, '_, Gdiplus>, (count, bytes): (Va, Va)) -> Result<Reply, End> {
    tell_size(ctx, "GdipGetImageDecodersSize", DECODERS, (count, bytes))
}

/// `GdipGetImageDecoders(数, バイト数, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_codecs`] の拒むもの
/// - 後: [`tell_codecs`] の答え @test(sake::guests gdipcodec::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (DataLength, DataLength, Va)) -> Result<Reply, End>)]
fn get_image_decoders(ctx: &mut Ctx<'_, '_, Gdiplus>, (count, bytes, out): (DataLength, DataLength, Va)) -> Result<Reply, End> {
    tell_codecs(ctx, "GdipGetImageDecoders", DECODERS, (count, bytes, out))
}

/// `GdipGetImageEncodersSize(数の出力先, バイト数の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_size`] の拒むもの
/// - 後: [`tell_size`] の答え @test(sake::guests gdipcodec::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va)) -> Result<Reply, End>)]
fn get_image_encoders_size(ctx: &mut Ctx<'_, '_, Gdiplus>, (count, bytes): (Va, Va)) -> Result<Reply, End> {
    tell_size(ctx, "GdipGetImageEncodersSize", ENCODERS, (count, bytes))
}

/// `GdipGetImageEncoders(数, バイト数, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_codecs`] の拒むもの
/// - 後: [`tell_codecs`] の答え @test(sake::guests gdipcodec::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (DataLength, DataLength, Va)) -> Result<Reply, End>)]
fn get_image_encoders(ctx: &mut Ctx<'_, '_, Gdiplus>, (count, bytes, out): (DataLength, DataLength, Va)) -> Result<Reply, End> {
    tell_codecs(ctx, "GdipGetImageEncoders", ENCODERS, (count, bytes, out))
}
