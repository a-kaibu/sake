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

/// IWICBitmapFrameDecode::GetColorContexts。
///
/// # 契約
/// - 拒む: 絵でない物と、色のプロファイルを持つ絵なら `End`。書けなければ access violation
/// - 後: BMP と GIF は引数を見ずに UNSUPPORTEDOPERATION。PNG と JPEG は数の出力先の NULL が E_INVALIDARG で、他は 0 を書いて S_OK (渡した物は触らない)。JPEG は初めて答えるときに最後のエラーを 0 にする @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake::guests wicjpeg::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_picture_contexts(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, _, _, count): (ComObject, DataLength, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IWICBitmapFrameDecode::GetColorContexts";
    let decoding = framed(ctx, API, this.0)?.0;
    let (container, profile, profiled) = (decoding.file.container, decoding.file.extras.profile, decoding.profiled);
    if matches!(container, Container::Bmp | Container::Gif) {
        return Ok(Reply::Return(code(Refusal::UnsupportedOperation)));
    }
    settled(given(count).and_then(|()| {
        if profile {
            return Err(unsupported(API, WindowscodecsCase::ColorProfile).into());
        }
        if container == Container::Jpeg && !profiled {
            settle(ctx, API, this.0)?.profiled = true;
            ctx.set_last_error(WinError::SUCCESS)?;
        }
        write(ctx, count, &[0; 4])
    }))
}

/// IWICBitmapFrameDecode::GetThumbnail。
///
/// # 契約
/// - 拒む: 絵でない物と、小さい絵を持つ絵なら `End`。書けなければ access violation
/// - 後: CODECNOTHUMBNAIL。JPEG だけは出力先の NULL を E_INVALIDARG で断り、NULL を書く @test(sake::guests wicdecoder::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_picture_thumbnail(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IWICBitmapFrameDecode::GetThumbnail";
    let file = Rc::clone(&framed(ctx, API, this.0)?.0.file);
    if file.container != Container::Jpeg {
        return Ok(Reply::Return(code(Refusal::NoThumbnail)));
    }
    settled(given(out).and_then(|()| {
        if file.extras.thumbnail {
            return Err(unsupported(API, WindowscodecsCase::FileThumbnail).into());
        }
        write(ctx, out, &[0; 4])?;
        Err(Refusal::NoThumbnail.into())
    }))
}
