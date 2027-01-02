//! IWICBitmapDecoder の問い合わせの方法。

use super::*;
use sake::win::step::Guest;
use sake_windowscodecs_core::decoder::calls::{self, NotDecoder};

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

    fn palette(&self, at: u32) -> Result<Option<sake_image::Palette>, NotDecoder> {
        match (self.objects.face_at(at), self.objects.kind_ref(at)) {
            (Some(Face::Decoder), Some(Object::Decoder(decoding))) => Ok(decoding.file.palette.clone()),
            _ => Err(NotDecoder),
        }
    }

    fn fill(&mut self, at: u32, palette: sake_image::Palette) -> bool {
        let Some(Object::Palette(held)) = self.objects.kind_mut(at) else { return false };
        *held = palette;
        true
    }

    fn contexts(&self, at: u32) -> Option<calls::Contexts> {
        let (decoding, number) = sake_windowscodecs_core::source::framed(&self.objects, at).ok()?;
        let profiles = decoding.file.extras.profiles(number);
        Some(match decoding.file.container {
            Container::Bmp | Container::Gif | Container::Ico => calls::Contexts::Formless,
            Container::Jpeg => calls::Contexts::Listed { profiles, fresh: !decoding.profiled },
            Container::Png | Container::Tiff => calls::Contexts::Listed { profiles, fresh: false },
        })
    }

    fn colors(&self, at: u32) -> Option<Vec<sake_image::Color>> {
        let (decoding, number) = sake_windowscodecs_core::source::framed(&self.objects, at).ok()?;
        Some(sake_image::colors(decoding.file.container, &decoding.data, number))
    }

    fn color_mut(&mut self, at: u32) -> Option<&mut sake_windowscodecs_core::color::ColorContext> {
        sake_windowscodecs_core::color::Colors::color_mut(self, at)
    }

    fn answered_contexts(&mut self, at: u32) {
        if let Some(Object::Decoder(decoding)) = self.objects.kind_mut(at) {
            decoding.profiled = true;
        }
    }
}
