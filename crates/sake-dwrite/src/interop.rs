//! IDWriteGdiInterop のオブジェクトの表と、書体を渡す仕事。行き来の規則は [`sake_dwrite_core::interop`]。

use super::Dwrite;
use super::api::owners;
use super::collection::{lone_font, machine, system_collection};
use super::held::kind_at;
use super::object::Kind;
use core::fmt::Debug;
use sake::end::End;
use sake::win::api::{Dll, api};
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_dwrite_core::collections::Table as _;
use sake_dwrite_core::factory::system::Asked;
use sake_dwrite_core::interop::calls::{CreateFontFromLogfont, Interop, Made, Table, convert_face, convert_font};
use sake_dwrite_core::interop::placed;
use sake_dwrite_core::unknown::{AddRef, QueryInterface, Release};
use sake_save::Save;

impl Table for Dwrite {
    fn interop(&self, this: ComObject) -> Option<u32> {
        match self.objects.kind_ref(this.0)? {
            Kind::Interop { factory } => Some(*factory),
            Kind::Factory(_) | Kind::Format(_) | Kind::Layout(_) | Kind::Sign(_) | Kind::Params(_) | Kind::Substitution | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::FontFace { .. } | Kind::File { .. } | Kind::Loader | Kind::Strings(_) => None,
        }
    }
}

/// 方法に貸すオブジェクトの表と呼び出し元のメモリと機械の書体。
pub(super) fn interops<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Interop<'a> {
    let (process, machine) = (ctx.process(), machine(ctx.core().code_page));
    let (dwrite, _, _, env) = ctx.layers();
    Interop { table: dwrite, guest: Guest::new(env, process), machine }
}

impl Carry<Dwrite> for Made {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dwrite>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        const API: &str = "IDWriteGdiInterop::CreateFontFromLOGFONT";
        let collection = system_collection(ctx, API, self.factory, Asked::USUAL)?;
        kind_at(ctx, API, collection)?;
        let split = ctx.dll().collection(ComObject(collection)).ok_or_else(|| state("システムの書体の集まり"))?;
        let (row, look) = placed(machine(ctx.core().code_page), split, self.look).ok_or_else(|| state("システムの集まりに無い書体"))?;
        let font = lone_font(ctx, API, collection, (row, look))?;
        Ok(Carried::Now(font, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("GDI の書体の頼みは後から届かない"))
    }
}

/// IDWriteGdiInterop と IDWriteGdiInterop1。
pub static IDWRITEGDIINTEROP1: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteGdiInterop1",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteGdiInterop::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteGdiInterop::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteGdiInterop::Release", step(owners) Release)),
        Slot::Api(api!(Dwrite, "IDWriteGdiInterop::CreateFontFromLOGFONT", step(interops) CreateFontFromLogfont)),
        Slot::Api(api!(Dwrite, "IDWriteGdiInterop::ConvertFontToLOGFONT", pure(interops) convert_font)),
        Slot::Api(api!(Dwrite, "IDWriteGdiInterop::ConvertFontFaceToLOGFONT", pure(interops) convert_face)),
        Slot::Missing("IDWriteGdiInterop::CreateFontFaceFromHdc"),
        Slot::Missing("IDWriteGdiInterop::CreateBitmapRenderTarget"),
        Slot::Missing("IDWriteGdiInterop1::CreateFontFromLOGFONT"),
        Slot::Missing("IDWriteGdiInterop1::GetFontSignature"),
        Slot::Missing("IDWriteGdiInterop1::GetFontSignature"),
        Slot::Missing("IDWriteGdiInterop1::GetMatchingFontsByLOGFONT"),
    ],
};
