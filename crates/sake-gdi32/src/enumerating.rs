//! 列挙の呼び戻しの運び方と表: 書体の列挙と、[`callbacks`] の `LineDDA`・`EnumObjects`。

use core::fmt::Debug;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_gdi32_core::callbacks::dda::LineDda;
use sake_gdi32_core::callbacks::objects::EnumObjects;
use sake_gdi32_core::typeface::enumerating::{EnumFontFamiliesA, EnumFontFamiliesExA, EnumFontFamiliesExW, EnumFontFamiliesW, EnumFontsA, EnumFontsW, Enumerating, Enumeration, Listing, Visit};
use sake_save::Save;
use sake_winapi::guest::Guest;
use sake_winapi::invoke::Invoke;

use crate::Gdi;
use sake_gdi32_core::dc::Hgdi;

mod callbacks;

/// 列挙の関数。
pub static APIS: [Api; 8] = [
    api!(Gdi32, "EnumFontFamiliesA", narrow step(enumerating) Enumeration<EnumFontFamiliesA>),
    api!(Gdi32, "EnumFontFamiliesExA", narrow step(enumerating) Enumeration<EnumFontFamiliesExA>),
    api!(Gdi32, "EnumFontFamiliesExW", step(enumerating) Enumeration<EnumFontFamiliesExW>),
    api!(Gdi32, "EnumFontFamiliesW", narrow step(enumerating) Enumeration<EnumFontFamiliesW>),
    api!(Gdi32, "EnumFontsA", narrow step(enumerating) Enumeration<EnumFontsA>),
    api!(Gdi32, "EnumFontsW", narrow step(enumerating) Enumeration<EnumFontsW>),
    api!(Gdi32, "EnumObjects", narrow step(callbacks::listing) EnumObjects),
    api!(Gdi32, "LineDDA", narrow step(callbacks::nothing) LineDda),
];

/// 列挙の借りるもの。
fn enumerating<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Enumerating<'a> {
    let (process, code_page) = (ctx.core().process, ctx.core().code_page);
    let (gdi, _, _, env) = ctx.layers();
    let files = &gdi.system;
    Enumerating { table: gdi, files, guest: Guest::new(env, process), code_page }
}

impl Listing for Gdi {
    fn is_dc(&self, handle: Hgdi) -> bool {
        self.dc_ref(handle).is_some()
    }

    fn is_live(&self, handle: Hgdi) -> bool {
        self.get(handle).is_some()
    }

    fn lists(&self, held: bool) -> bool {
        self.font_list.shows(held)
    }
}

impl Carry<Gdi> for Visit {
    fn carry<N: Save + Clone + Debug + 'static>(self, _: &mut Ctx<'_, '_, Gdi>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let args = vec![Arg::Record(self.font), Arg::Record(self.metrics), Arg::Value(self.kind), Arg::Pointer(self.data)];
        Ok(Carried::Later(Reply::Call(Callback { target: self.target, args: args.into(), then: keep.then() })))
    }

    fn received(arrived: Arrived<'_>) -> Result<u32, End> {
        Ok(<Invoke as Carry<Gdi>>::received(arrived)?.value)
    }
}
