//! IWICBitmapDecoder の問い合わせの方法。

use super::*;

/// IWICBitmapDecoder::GetContainerFormat。
///
/// # 契約
/// - 拒む: デコーダーでない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は入れ物の形式の GUID を書いて S_OK @test(sake::guests wicdecoder::the_default_host_matches_windows) @kani(wic_containers_have_their_guids)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_container_format(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let container = decoding(ctx, "IWICBitmapDecoder::GetContainerFormat", this.0)?.file.container;
    settled(given(out).and_then(|()| write(ctx, out, &container_guid(container))))
}

/// IWICBitmapDecoder::CopyPalette。
///
/// # 契約
/// - 拒む: デコーダーでない物と、パレットでないポインタなら `End`
/// - 後: GIF のほかは引数を見ずに PALETTEUNAVAILABLE。GIF はパレットの NULL が E_INVALIDARG で、他はパレットの中身をファイルのパレットにして S_OK @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake::guests wicframe::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — パレットへ書くために借りる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn copy_whole_palette(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IWICBitmapDecoder::CopyPalette";
    let file = Rc::clone(&decoding(ctx, API, this.0)?.file);
    let Some(palette) = file.palette.clone() else { return Ok(Reply::Return(code(Refusal::PaletteUnavailable))) };
    settled(given(out).and_then(|()| set_palette_at(ctx, API, out.get(), palette)))
}

/// IWICBitmapDecoder::GetPreview。
///
/// # 契約
/// - 拒む: デコーダーでない物なら `End`
/// - 後: どの入れ物も持たないので、引数を見ずに UNSUPPORTEDOPERATION @test(sake::guests wicdecoder::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_preview(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, _): (ComObject, Va)) -> Result<Reply, End> {
    decoding(ctx, "IWICBitmapDecoder::GetPreview", this.0)?;
    Ok(Reply::Return(code(Refusal::UnsupportedOperation)))
}

/// IWICBitmapDecoder::GetColorContexts。
///
/// # 契約
/// - 拒む: デコーダーでない物なら `End`
/// - 後: どの入れ物も持たないので、引数を見ずに UNSUPPORTEDOPERATION @test(sake::guests wicdecoder::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_file_contexts(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, ..): (ComObject, DataLength, Va, Va)) -> Result<Reply, End> {
    decoding(ctx, "IWICBitmapDecoder::GetColorContexts", this.0)?;
    Ok(Reply::Return(code(Refusal::UnsupportedOperation)))
}

/// IWICBitmapDecoder::GetThumbnail。
///
/// # 契約
/// - 拒む: デコーダーでない物なら `End`
/// - 後: どの入れ物も持たないので、引数を見ずに CODECNOTHUMBNAIL @test(sake::guests wicdecoder::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_file_thumbnail(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, _): (ComObject, Va)) -> Result<Reply, End> {
    decoding(ctx, "IWICBitmapDecoder::GetThumbnail", this.0)?;
    Ok(Reply::Return(code(Refusal::NoThumbnail)))
}

/// IWICBitmapDecoder::GetMetadataQueryReader。
///
/// # 契約
/// - 拒む: デコーダーでない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG、GIF のほかは UNSUPPORTEDOPERATION @test(sake::guests wicdecoder::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_file_metadata(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IWICBitmapDecoder::GetMetadataQueryReader";
    let container = decoding(ctx, API, this.0)?.file.container;
    settled(given(out).and_then(|()| match container {
        Container::Gif => reader::from_picture(ctx, API, this.0, None, out),
        Container::Bmp | Container::Jpeg | Container::Png => Err(Refusal::UnsupportedOperation.into()),
    }))
}
