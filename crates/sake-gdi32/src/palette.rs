//! パレットの関数の表の行と、Gdi の表の結び付け。規則と処理は [`sake_gdi32_core::palette`]。

use sake_gdi32_core::canvas::Target;
use sake_gdi32_core::palette::system::{self, Depths};
use sake_gdi32_core::palette::{Palettes, Selection, Table, calls};
use sake_gdi32_core::state::{DcState, Surface};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::step::{Guest, concluded};

use super::{Bitmap, Format, Gdi, Hgdi, Object, PaletteOrigin};
use crate::cases::Gdi32Case;
use crate::colorref::ColorRef;
use crate::surface::{Depth, Quad, Rgb};

/// パレットと近い色の関数。
pub static APIS: [Api; 13] = [
    api!(Gdi32, "CreatePalette", narrow pure(palettes) calls::create_palette),
    api!(Gdi32, "GetPaletteEntries", narrow pure(palettes) calls::get_palette_entries),
    api!(Gdi32, "SelectPalette", narrow pure(palettes) calls::select_palette),
    api!(Gdi32, "RealizePalette", narrow pure(palettes) calls::realize_palette),
    api!(Gdi32, "SetPaletteEntries", narrow pure(palettes) calls::set_palette_entries),
    api!(Gdi32, "CreateHalftonePalette", narrow pure(palettes) calls::create_halftone_palette),
    api!(Gdi32, "GetSystemPaletteEntries", narrow pure(palettes) system::get_system_palette_entries),
    api!(Gdi32, "GetSystemPaletteUse", narrow pure(palettes) system::get_system_palette_use),
    api!(Gdi32, "SetSystemPaletteUse", narrow pure(palettes) system::set_system_palette_use),
    api!(Gdi32, "GetNearestColor", narrow pure(palettes) system::get_nearest_color),
    api!(Gdi32, "GetNearestPaletteIndex", narrow pure(palettes) system::get_nearest_palette_index),
    api!(Gdi32, "AnimatePalette", narrow pure(palettes) system::animate_palette),
    api!(Gdi32, "ResizePalette", narrow pure(palettes) system::resize_palette),
];

/// パレットの関数の借りる状態。
fn palettes<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Palettes<'a> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    Palettes { table: gdi, guest: Guest::new(env, process) }
}

/// GetObjectA のパレット。
///
/// # 契約
/// - 拒む: [`calls::palette_object`] の拒むもの
/// - 後: [`calls::palette_object`] の答え @test(sake::translated guest::palette::the_translated_run_matches_windows)
pub(super) fn object(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, entries: &[u32], size: u32, out: u32) -> Result<Reply, End> {
    let process = ctx.core().process;
    let answer = calls::palette_object(Guest::new(ctx.env(), process), entries, size, Va::new(out));
    concluded(ctx, api, answer)
}

impl Table for Gdi {
    fn entries(&self, handle: Hgdi) -> Option<&[u32]> {
        self.palette(handle)
    }

    fn entries_mut(&mut self, handle: Hgdi) -> Option<&mut Vec<u32>> {
        match self.get_mut(handle) {
            Some(Object::Palette(entries, _)) => Some(entries),
            _ => None,
        }
    }

    fn is_stock(&self, handle: Hgdi) -> bool {
        Gdi::is_stock(self, handle)
    }

    fn is_object(&self, handle: Hgdi) -> bool {
        self.get(handle).is_some()
    }

    fn add(&mut self, entries: Vec<u32>, origin: PaletteOrigin) -> Option<Hgdi> {
        self.insert(Object::Palette(entries, origin))
    }

    fn swap(&mut self, Selection { dc, palette }: Selection) -> Option<Hgdi> {
        self.dc_state_mut(dc).map(|state| std::mem::replace(&mut state.palette, palette))
    }

    fn surface(&self, dc: Hgdi) -> Option<Surface> {
        self.dc_ref(dc).map(DcState::surface)
    }

    fn default_bitmap(&self) -> Hgdi {
        Gdi::default_bitmap(self)
    }

    fn default_palette(&self) -> Hgdi {
        Gdi::default_palette()
    }

    fn default_entries(&self) -> &[u32] {
        &DEFAULT_ENTRIES
    }

    fn halftone_entries(&self) -> &[u32] {
        &HALFTONE_ENTRIES
    }

    /// 画面とウィンドウは 32 ビット、既定のビットマップは白黒。
    fn canvas(&self, dc: Hgdi) -> Option<(Depths<'_>, Hgdi)> {
        let current = self.dc_ref(dc)?;
        let depths = match current.surface() {
            Surface::Screen | Surface::Window(_) | Surface::Frame(_) => Depths::True,
            Surface::Bitmap(bitmap) => match self.bitmap(bitmap) {
                Some(Bitmap::Dib(dib)) => match dib.layout.depth() {
                    Depth::Rgb24 | Depth::Rgb32 => Depths::True,
                    depth @ (Depth::Rgb555 | Depth::Rgb565) => Depths::High(depth),
                    Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 => Depths::Table(&dib.palette),
                },
                Some(Bitmap::Artwork(_)) => Depths::True,
                Some(Bitmap::Device(device)) if device.format == Format::Screen => Depths::True,
                Some(Bitmap::Default | Bitmap::Device(_)) | None => Depths::Table(&super::device::MONO_TABLE),
            },
        };
        Some((depths, current.palette))
    }
}

impl Gdi {
    /// 論理パレットの項目。パレットでなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 論理パレットでなければ `None`
    /// - 後: `handle` が論理パレットならその項目 @test(sake::translated guest::palette::the_translated_run_matches_windows)
    #[must_use]
    pub fn palette(&self, handle: Hgdi) -> Option<&[u32]> {
        match self.objects.get(&handle) {
            Some(Object::Palette(entries, _)) => Some(entries),
            Some(Object::Dc(_) | Object::Bitmap(..) | Object::Brush(_) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace(..) | Object::Region(_) | Object::MetaDc(_) | Object::Metafile(_)) | None => None,
        }
    }

    /// DC の選んでいるパレット `handle` の項目。
    ///
    /// DC の選んでいるパレットは消せないので、引けないのは状態の誤りで、無い色表として先へ進まない。
    ///
    /// # 契約
    /// - 拒む: 論理パレットでなければ `End`
    /// - 後: [`Gdi::palette`] の項目 @test(sake::guests palrgb::the_default_host_matches_windows)
    pub(crate) fn selected_palette(&self, handle: Hgdi) -> Result<&[u32], End> {
        self.palette(handle).ok_or(sake::win::state("DC の選んでいるパレットが無い"))
    }

    /// COLORREF の、描く先 `target` での色。
    ///
    /// # 契約
    /// - 拒む: [`ColorRef::color`] の拒む COLORREF なら `End`
    /// - 後: DC の選ぶパレットと画素の色表で求めた色 @test(sake::guests palrgb::the_default_host_matches_windows)
    pub(crate) fn ink(&self, target: &Target, api: &'static str, color: ColorRef) -> Result<Rgb, End> {
        color.color(self.selected_palette(target.dc.palette)?, target.pixels.palette()).map_err(|outside| unsupported(api, Gdi32Case::from(outside)))
    }

    /// ハンドルが CreateHalftonePalette で作った中間調のパレットか。
    ///
    /// # 契約
    /// - 後: 上の通り。パレットでなければ偽 @test(sake::guests gradpal::the_default_host_matches_windows)
    #[must_use]
    pub fn halftone_palette(&self, handle: Hgdi) -> bool {
        matches!(self.objects.get(&handle), Some(Object::Palette(_, PaletteOrigin::Halftone)))
    }

    /// DIB の色表を書き換える。
    ///
    /// # 契約
    /// - 拒む: DIB でなければ `None`
    /// - 後: 書き換えられる DIB の色表を貸す @test(the_gdi_scenario_matches_windows)
    pub fn palette_mut(&mut self, handle: Hgdi) -> Option<&mut Vec<Quad>> {
        match self.objects.get_mut(&handle) {
            Some(Object::Bitmap(Bitmap::Dib(dib), _)) => Some(&mut dib.palette),
            Some(Object::Bitmap(Bitmap::Default | Bitmap::Device(_) | Bitmap::Artwork(_), _) | Object::Brush(_) | Object::Dc(_) | Object::Palette(..) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace(..) | Object::Region(_) | Object::MetaDc(_) | Object::Metafile(_)) | None => None,
        }
    }
}

include!(concat!(env!("OUT_DIR"), "/palette_table.rs"));
include!(concat!(env!("OUT_DIR"), "/halftone_table.rs"));
