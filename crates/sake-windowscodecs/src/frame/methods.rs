//! IWICBitmapFrameDecode のメタデータと縮小の絵。

use super::*;

/// IWICBitmapFrameDecode::GetMetadataQueryReader。
///
/// # 契約
/// - 拒む: 絵でない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG、BMP は UNSUPPORTEDOPERATION @test(sake::guests wicdecoder::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_picture_metadata(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IWICBitmapFrameDecode::GetMetadataQueryReader";
    let (decoding, number) = framed(ctx, API, this.0)?;
    let container = decoding.file.container;
    settled(given(out).and_then(|()| match container {
        Container::Bmp => Err(Refusal::UnsupportedOperation.into()),
        Container::Gif | Container::Jpeg | Container::Png => reader::from_picture(ctx, API, this.0, Some(number), out),
    }))
}

