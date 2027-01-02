//! IDWriteGdiInterop のオブジェクトの表と、書体を渡す仕事。行き来の規則は [`sake_dwrite_core::interop`]。

use super::Dwrite;
use super::api::owners;
use super::collection::{lone_font, machine, system_collection};
use super::font::faced;
use super::held::{kind_at, referenced};
use super::object::Kind;
use core::fmt::Debug;
use sake::end::End;
use sake::win::api::{Dll, api};
use sake::win::args::{ComObject, Hdc};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_dwrite_core::collections::Table as _;
use sake_gdi32::Gdi;
use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::fonted;
use sake_gdi32_core::lettering::Lettering;
use sake_gdi32_core::logfont::Bound;
use sake_gdi32_core::typeface::system;
use sake_dwrite_core::factory::system::Asked;
use sake_dwrite_core::interop::calls::{CreateFontFromLogfont, Interop, Made, Table, convert_face, convert_font};
use sake_dwrite_core::interop::hdc::{CreateFontFaceFromHdc, DcFace, Outcome, Selected, realized};
use sake_dwrite_core::interop::one::{CreateFontFromLogfontIn, OfFace, OfFont, signature};
use sake_dwrite_core::interop::placed;
use sake_dwrite_core::unknown::{AddRef, QueryInterface, Release};
use sake_save::Save;

impl Table for Dwrite {
    fn interop(&self, this: ComObject) -> Option<u32> {
        match self.objects.kind_ref(this.0)? {
            Kind::Interop { factory } => Some(*factory),
            Kind::Factory(_) | Kind::Format(_) | Kind::Layout(_) | Kind::Sign(_) | Kind::Params(_) | Kind::Substitution(_) | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::FontFace { .. } | Kind::File { .. } | Kind::Loader | Kind::Analyzer | Kind::Strings(_) => None,
        }
    }
}

/// 方法に貸すオブジェクトの表と呼び出し元のメモリと機械の書体。
pub(super) fn interops<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Interop<'a> {
    let (process, machine) = (ctx.process(), machine(ctx.core().code_page));
    let (dwrite, under, _, env) = ctx.layers();
    Interop { table: dwrite, guest: Guest::new(env, process), machine, files: &under.system }
}

impl Carry<Dwrite> for Made {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dwrite>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        const API: &str = "IDWriteGdiInterop::CreateFontFromLOGFONT";
        let collection = match self.collection {
            Some(collection) => {
                referenced(ctx, API, collection)?;
                collection
            }
            None => system_collection(ctx, API, self.factory, Asked::USUAL)?,
        };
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

/// DC `dc` に GDI で選んである書体。
fn selected(gdi: &Gdi, dc: Hdc) -> Selected<'_> {
    if gdi.state(Hgdi(dc.0)).is_none() {
        return Selected::NoDc;
    }
    match fonted::selected(gdi, dc.0).map(|font| (font, font.bound)) {
        Some((font, Bound::System(face))) => match gdi.files().get(face.file).and_then(|file| file.machine.as_deref().zip(file.faces.get(face.face))) {
            Some((file, found)) => Selected::Face { file, face: face.face, bold: system::styles::emboldens(found.weight, font.weight()), italic: font.is_italic() },
            None => Selected::Registered,
        },
        Some((_, Bound::Memory(_))) => Selected::Registered,
        Some((_, Bound::Raster | Bound::Nothing)) | None => Selected::Raster,
    }
}

impl Carry<Dwrite> for DcFace {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dwrite>, keep: Keep<N>) -> Result<Carried<Outcome, N>, End> {
        const API: &str = "IDWriteGdiInterop::CreateFontFaceFromHdc";
        let machine = machine(ctx.core().code_page);
        let outcome = match realized(machine, selected(ctx.under(), self.dc)) {
            Ok(Ok(look)) => Outcome::Made(faced(ctx, API, self.factory, look)?),
            Ok(Err(status)) => Outcome::Failed(status),
            Err(case) => Outcome::Refused(case),
        };
        Ok(Carried::Now(outcome, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Outcome, End> {
        Err(state("DC の書体の頼みは後から届かない"))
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
        Slot::Api(api!(Dwrite, "IDWriteGdiInterop::CreateFontFaceFromHdc", step(interops) CreateFontFaceFromHdc)),
        Slot::Missing("IDWriteGdiInterop::CreateBitmapRenderTarget"),
        Slot::Api(api!(Dwrite, "IDWriteGdiInterop1::CreateFontFromLOGFONT", step(interops) CreateFontFromLogfontIn)),
        Slot::Api(api!(Dwrite, "IDWriteGdiInterop1::GetFontSignature", pure(interops) signature::<OfFace>)),
        Slot::Api(api!(Dwrite, "IDWriteGdiInterop1::GetFontSignature", pure(interops) signature::<OfFont>)),
        Slot::Missing("IDWriteGdiInterop1::GetMatchingFontsByLOGFONT"),
    ],
};
