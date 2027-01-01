//! IWICColorContext の表と、方法が借りる状態。

use sake::end::End;
use sake::win::api::{Dll, api};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_save::Save;
use sake_windowscodecs_core::color as calls;
use sake_windowscodecs_core::color::ColorContext;
use sake_windowscodecs_core::object::calls as unknown;
use sake_windowscodecs_core::object::releasing;

use super::Windowscodecs;
use super::file::{Purpose, opened};
use super::objects::{Object, counting, releasing};

/// GENERIC_READ。
const GENERIC_READ: u32 = 0x8000_0000;

/// IWICColorContext。並びは wincodec.h の宣言の順。
pub static IWICCOLORCONTEXT: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICColorContext",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", step(releasing) releasing::Release)),
        Slot::Api(api!(Windowscodecs, "IWICColorContext::InitializeFromFilename", step(coloring) calls::InitializeFromFilename)),
        Slot::Api(api!(Windowscodecs, "IWICColorContext::InitializeFromMemory", pure(coloring) calls::initialize_from_memory)),
        Slot::Api(api!(Windowscodecs, "IWICColorContext::InitializeFromExifColorSpace", pure(coloring) calls::initialize_from_exif_color_space)),
        Slot::Api(api!(Windowscodecs, "IWICColorContext::GetType", pure(coloring) calls::get_type)),
        Slot::Api(api!(Windowscodecs, "IWICColorContext::GetProfileBytes", pure(coloring) calls::get_profile_bytes)),
        Slot::Api(api!(Windowscodecs, "IWICColorContext::GetExifColorSpace", pure(coloring) calls::get_exif_color_space)),
    ],
};

/// 色のコンテキストの方法の借りる状態。
fn coloring<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> calls::State<'a> {
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    calls::State { colors: windowscodecs, guest: Guest::new(env, process) }
}

impl calls::Colors for Windowscodecs {
    fn color(&self, at: u32) -> Option<&ColorContext> {
        if let Some(Object::ColorContext(held)) = self.objects.kind_ref(at) { Some(held) } else { None }
    }

    fn color_mut(&mut self, at: u32) -> Option<&mut ColorContext> {
        if let Some(Object::ColorContext(held)) = self.objects.kind_mut(at) { Some(held) } else { None }
    }
}

impl Carry<Windowscodecs> for calls::Open {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, _: Keep<N>) -> Result<Carried<(), N>, End> {
        Ok(Carried::Later(opened(ctx, self.name, GENERIC_READ, Purpose::Color(self.this))?))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("色のプロファイルの読み込みは後から届かない"))
    }
}
