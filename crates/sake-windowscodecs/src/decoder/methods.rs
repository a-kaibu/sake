//! IWICBitmapDecoder の問い合わせの方法。

use super::*;
use sake::win::step::Guest;
use sake_windowscodecs_core::decoder::calls;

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
