//! GDI+ の書体の族 (GpFontFamily) と族の集まり (GpFontCollection) の表の行と、状態の貸し出し。処理は [`sake_gdiplus_core::font::calls`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::font::calls;
use sake_gdiplus_core::font::tables::{Listing, Tables};

use crate::Gdiplus;

/// 族と集まりの関数の借りる状態。
pub(super) fn view<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let process = ctx.process();
    let (gdiplus, under, core, env) = ctx.layers();
    let listing = Listing { files: &under.gdi.system, unheld: under.gdi.font_list.shows(false) };
    let tables: Tables<'a> = gdiplus.objects.font_tables(core.code_page);
    calls::State { running: gdiplus.running != 0, tables, listing, guest: Guest::new(env, process) }
}

/// 族と集まりの関数。
pub static APIS: [Api; 18] = [
    api!(Gdiplus, "GdipPrivateAddMemoryFont", narrow pure(view) calls::private_add_memory_font),
    api!(Gdiplus, "GdipCloneFontFamily", narrow pure(view) calls::clone_family),
    api!(Gdiplus, "GdipCreateFontFamilyFromName", narrow pure(view) calls::create_family),
    api!(Gdiplus, "GdipDeleteFontFamily", narrow pure(view) calls::delete_family),
    api!(Gdiplus, "GdipDeletePrivateFontCollection", narrow pure(view) calls::delete_collection),
    api!(Gdiplus, "GdipGetCellAscent", narrow pure(view) calls::get_cell_ascent),
    api!(Gdiplus, "GdipGetCellDescent", narrow pure(view) calls::get_cell_descent),
    api!(Gdiplus, "GdipGetEmHeight", narrow pure(view) calls::get_em_height),
    api!(Gdiplus, "GdipGetFamilyName", narrow pure(view) calls::get_family_name),
    api!(Gdiplus, "GdipGetFontCollectionFamilyCount", narrow pure(view) calls::get_family_count),
    api!(Gdiplus, "GdipGetFontCollectionFamilyList", narrow pure(view) calls::get_family_list),
    api!(Gdiplus, "GdipGetGenericFontFamilyMonospace", narrow pure(view) calls::get_generic_monospace),
    api!(Gdiplus, "GdipGetGenericFontFamilySansSerif", narrow pure(view) calls::get_generic_sans_serif),
    api!(Gdiplus, "GdipGetGenericFontFamilySerif", narrow pure(view) calls::get_generic_serif),
    api!(Gdiplus, "GdipGetLineSpacing", narrow pure(view) calls::get_line_spacing),
    api!(Gdiplus, "GdipIsStyleAvailable", narrow pure(view) calls::is_style_available),
    api!(Gdiplus, "GdipNewInstalledFontCollection", narrow pure(view) calls::new_installed_collection),
    api!(Gdiplus, "GdipNewPrivateFontCollection", narrow pure(view) calls::new_private_collection),
];
