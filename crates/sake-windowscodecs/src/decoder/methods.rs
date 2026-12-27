//! IWICBitmapDecoder の問い合わせの方法。

use super::*;
use sake::win::step::Guest;
use sake_windowscodecs_core::decoder::calls;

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

/// 表の行が借りる状態。
pub(crate) fn decoders<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> calls::State<'a> {
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    calls::State { decoders: windowscodecs, guest: Guest::new(env, process) }
}

impl calls::Decoders for Windowscodecs {
    fn container(&self, at: u32) -> Option<[u8; 16]> {
        match (self.objects.face_at(at), self.objects.kind_ref(at)) {
            (Some(Face::Decoder), Some(Object::Decoder(decoding))) => Some(container_guid(decoding.file.container)),
            _ => None,
        }
    }

    fn thumbnail(&self, at: u32) -> Option<calls::Thumbnail> {
        let (Some(Face::Frame(_)), Some(Object::Decoder(decoding))) = (self.objects.face_at(at), self.objects.kind_ref(at)) else { return None };
        Some(match (decoding.file.container, decoding.file.extras.thumbnail) {
            (Container::Jpeg, true) => calls::Thumbnail::Present,
            (Container::Jpeg, false) => calls::Thumbnail::Missing,
            (Container::Bmp | Container::Gif | Container::Png, _) => calls::Thumbnail::Formless,
        })
    }
}
