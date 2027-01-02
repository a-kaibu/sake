//! オブジェクトを問う関数の表: GetStockObject・GetObjectType・GetObjectA・GetObjectW・GetCurrentObject。
//!
//! 処理は
//! `sake-gdi32-core` にあり、ここはオブジェクトの表から読む形を作る。全て Windows 実機 (guest/stock.golden・guest/gdi.golden・
//! guest/palette.golden) で測った。標準のオブジェクトの中身は build.rs が guest/stock.golden から作る (`stock_objects`)。

use sake::win::step::Guest;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_gdi32_core::describing::{self, Describing, Objects, Shape};
use sake_gdi32_core::family::Family;
use sake_gdi32_core::objects::{self, Gone, Kind, Table};
use sake_gdi32_core::queries;
use sake_gdi32_core::sectioned::{Stored, dib_section_rest, planes_and_bits};
use sake_gdi32_core::state::DcState;

use super::{Bitmap, Brush, Format, Hgdi, Life, Object, Surface, device};
use crate::Gdi;

/// オブジェクトを問う関数。
pub static APIS: [Api; 5] = [
    api!(Gdi32, "GetStockObject", pure(asked) queries::get_stock_object),
    api!(Gdi32, "GetObjectType", pure(table) objects::get_object_type),
    api!(Gdi32, "GetObjectA", narrow pure(describing) describing::get_object_a),
    api!(Gdi32, "GetObjectW", narrow pure(describing) describing::get_object_w),
    api!(Gdi32, "GetCurrentObject", narrow pure(asked) queries::get_current_object),
];

/// DC と標準のオブジェクトを問う関数の借りる状態。
fn asked<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> &'a mut dyn queries::Table {
    ctx.dll_mut()
}

impl queries::Table for Gdi {
    fn state(&self, dc: Hgdi) -> Option<&DcState> {
        self.dc_ref(dc)
    }

    fn dead(&self, dc: Hgdi) -> bool {
        self.is_dead_dc(dc)
    }

    fn stock(&self, index: u32) -> Option<Hgdi> {
        self.stock(index)
    }

    fn absent_stock(&self, index: u32) -> bool {
        Gdi::absent_stock(index)
    }
}

/// オブジェクトの種類を問う関数の借りる状態。
pub(super) fn table<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> &'a mut dyn Table {
    ctx.dll_mut()
}

impl Table for Gdi {
    fn display(&self, handle: Hgdi) -> bool {
        self.display(handle).is_some()
    }

    fn kind(&self, handle: Hgdi) -> Option<Kind> {
        self.get(handle).map(kind_of)
    }

    fn gone(&self, handle: Hgdi) -> Option<Gone> {
        match self.gone(handle) {
            Some(Family::Other) => Some(Gone::Pen),
            Some(Family::Metafile) => Some(Gone::Metafile),
            _ => self.abandoned_dcs.contains(&handle).then_some(Gone::Metafile),
        }
    }
}

/// 表のオブジェクトの種類。
const fn kind_of(object: &Object) -> Kind {
    match object {
        Object::Pen(..) => Kind::Pen,
        Object::Brush(_) => Kind::Brush,
        Object::Palette(..) => Kind::Palette,
        Object::Font(_, life) => Kind::Font(*life),
        Object::Bitmap(..) => Kind::Bitmap,
        Object::ColorSpace(_, life) => Kind::ColorSpace(*life),
        Object::Region(_) => Kind::Region,
        Object::MetaDc(recording) => Kind::MetaDc(recording.format()),
        Object::Metafile(held) => Kind::Metafile(held.format),
        Object::Dc(dc) => match dc.state().surface() {
            Surface::Bitmap(_) => Kind::MemoryDc,
            Surface::Screen | Surface::Window(_) | Surface::Frame(_) => Kind::ShownDc,
        },
    }
}

/// GetObject の借りる状態。
fn describing<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Describing<'a> {
    let (process, code_page) = (ctx.core().process, ctx.core().code_page);
    let (gdi, _, _, env) = ctx.layers();
    Describing { table: gdi, guest: Guest::new(env, process), code_page }
}

impl Objects for Gdi {
    fn shape(&self, handle: Hgdi) -> Shape {
        match self.get(handle) {
            None => Shape::Missing,
            Some(object) => self.shape_of(handle, object),
        }
    }

    fn gone_family(&self, handle: Hgdi) -> Option<Family> {
        self.gone(handle)
    }

    fn deleted_dc(&self, handle: Hgdi) -> bool {
        self.is_dead_dc(handle)
    }

    fn first_profile_name(&mut self) -> bool {
        !std::mem::replace(&mut self.profile_named, true)
    }
}

impl Gdi {
    /// オブジェクトから写した、GetObject が書くものの形。
    fn shape_of(&self, handle: Hgdi, object: &Object) -> Shape {
        match object {
            Object::ColorSpace(_, Life::Deleted) => Shape::Missing,
            Object::Dc(_) | Object::Region(_) => Shape::Handle,
            Object::Pen(pen) => Shape::Pen(*pen),
            // 選んだまま消したフォントは、まだ読める (guest/gdirandom.golden)。
            Object::Font(font, life) if *life == Life::Live || self.in_use(handle) => Shape::Font(font.clone()),
            // どの DC にも選んでいない消したフォント (Windows 実機 guest/dialog.golden の font.after: ダイアログが消した書体)。
            Object::Font(..) => Shape::GoneFont,
            Object::Palette(entries, _) => Shape::Palette(entries.clone()),
            Object::Brush(brush) => Shape::Brush(*brush, match brush {
                Brush::Tile(tile) => self.tile(*tile).map(|tile| tile.style),
                Brush::Solid(_) | Brush::Hollow | Brush::Hatch(..) => None,
            }),
            Object::ColorSpace(space, Life::Live) => Shape::ColorSpace(*space),
            Object::Bitmap(Bitmap::Default, _) => Shape::Device(super::DEFAULT_BITMAP_OBJECT),
            // 高さは向きに関わらず正 (Windows 実機)。DIB の行の幅は 4 バイトの境へ揃えた DIB の行の幅。
            Object::Bitmap(Bitmap::Dib(dib), _) => {
                let layout = dib.layout;
                Shape::Dib([0, layout.width(), layout.height(), layout.stride(), planes_and_bits(layout.depth()), dib.bits.get()], dib_section_rest(layout.depth(), Stored { width: layout.width(), height: layout.height(), stride: layout.stride() }))
            }
            Object::Bitmap(Bitmap::Device(bitmap), _) => Shape::Device(device::object((bitmap.width, bitmap.height), bitmap.format)),
            Object::Bitmap(Bitmap::Artwork(artwork), _) => Shape::Device(device::object((artwork.width, artwork.height), Format::Screen)),
            Object::MetaDc(_) | Object::Metafile(_) => Shape::Metafile,
        }
    }
}
