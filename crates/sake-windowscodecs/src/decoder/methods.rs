//! IWICBitmapDecoder の問い合わせの方法。

use super::*;
use sake::win::step::Guest;
use sake_windowscodecs_core::decoder::calls;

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

    fn palette(&self, at: u32) -> Option<Option<sake_image::Palette>> {
        match (self.objects.face_at(at), self.objects.kind_ref(at)) {
            (Some(Face::Decoder), Some(Object::Decoder(decoding))) => Some(decoding.file.palette.clone()),
            _ => None,
        }
    }

    fn fill(&mut self, at: u32, palette: sake_image::Palette) -> bool {
        let Some(Object::Palette(held)) = self.objects.kind_mut(at) else { return false };
        *held = palette;
        true
    }

    fn contexts(&self, at: u32) -> Option<calls::Contexts> {
        let (decoding, _) = sake_windowscodecs_core::source::framed(&self.objects, at).ok()?;
        Some(match decoding.file.container {
            Container::Bmp | Container::Gif => calls::Contexts::Formless,
            Container::Png | Container::Jpeg if decoding.file.extras.profile => calls::Contexts::Profiled,
            Container::Jpeg if !decoding.profiled => calls::Contexts::Fresh,
            Container::Png | Container::Jpeg => calls::Contexts::Plain,
        })
    }

    fn answered_contexts(&mut self, at: u32) {
        if let Some(Object::Decoder(decoding)) = self.objects.kind_mut(at) {
            decoding.profiled = true;
        }
    }
}
