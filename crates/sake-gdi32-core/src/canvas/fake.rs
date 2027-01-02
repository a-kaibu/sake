//! 試験の `Canvas`: ハンドルで引くビットマップと一つの模様と、ウィンドウの無い画面。

use sake_host::screen::Screen;
use sake_ordered::BTreeMap;
use sake_raster::color::Rgb;

use super::Canvas;
use crate::brushing::Tile;
use crate::clipping;
use crate::regions::Regions;
use crate::surface::Held;
use crate::dash::ChosenPen;
use crate::dc::{Attributes, Hgdi};
use crate::state::{Bitmap, ChosenFont, DcState, Device, Format, Made, Spare, Surface};
use crate::tools::{Brush, Pen};
use crate::windowed::WindowSurfaces;
use crate::windowed::written::Written;
use sake_num::{Absent, OrAbsent as _};
use crate::drawing::texts::Remembering;

/// ビットマップの表と、模様のブラシ一つ。パレットは空。
pub struct Fake {
    scanned: crate::blt::Scanned,
    texts: BTreeMap<Hgdi, Vec<Written>>,
    bitmaps: BTreeMap<Hgdi, Bitmap>,
    tile: Option<(Hgdi, Tile)>,
    surfaces: WindowSurfaces,
    pen: Option<Pen>,
    brush: Option<Brush>,
    state: Option<(Hgdi, DcState)>,
    regions: BTreeMap<Hgdi, Held>,
}

impl Default for Fake {
    fn default() -> Self {
        Self { texts: BTreeMap::new(), bitmaps: BTreeMap::new(), tile: None, surfaces: WindowSurfaces::new(Screen::default()), pen: None, brush: None, state: None, regions: BTreeMap::new(), scanned: crate::blt::Scanned::default() }
    }
}

impl Fake {
    /// ビットマップを足す。
    pub fn put(&mut self, handle: Hgdi, bitmap: Bitmap) {
        self.bitmaps.insert(handle, bitmap);
    }

    /// どの DC も選んでいるペンを置く。
    pub fn put_pen(&mut self, pen: Pen) {
        self.pen = Some(pen);
    }

    /// どのハンドルも指すブラシを置く。
    pub fn put_brush(&mut self, brush: Brush) {
        self.brush = Some(brush);
    }

    /// DC の状態を置く。
    pub fn put_state(&mut self, handle: Hgdi, state: DcState) {
        self.state = Some((handle, state));
    }

    /// `side` 四方の黒いビットマップ `bitmap` を選んだ DC `dc` を置く。
    pub fn memory_dc(&mut self, (dc, bitmap): (Hgdi, Hgdi), side: u32) {
        let black = Rgb { red: 0, green: 0, blue: 0 };
        let pixels = vec![black; sake_num::host_len(side.saturating_mul(side))];
        self.put(bitmap, Bitmap::Device(Device { width: side, height: side, format: Format::Screen, pixels, spare: Spare::Zero }));
        let surface = Surface::Bitmap(bitmap);
        self.put_state(dc, DcState::new(Made { surface, brush: Hgdi(1), palette: Hgdi(2), pen: ChosenPen::new(Hgdi(3)), attributes: Attributes::new(Hgdi(8)), font: ChosenFont::new(Hgdi(4)), system: None }));
    }

    /// 模様のブラシを置く。
    pub fn put_tile(&mut self, handle: Hgdi, tile: Tile) {
        self.tile = Some((handle, tile));
    }
}

impl Canvas for Fake {
    fn scanned(&mut self) -> &mut crate::blt::Scanned {
        &mut self.scanned
    }

    fn bitmap(&self, handle: Hgdi) -> Option<&Bitmap> {
        self.bitmaps.get(&handle)
    }

    fn device_mut(&mut self, handle: Hgdi) -> Option<&mut Device> {
        match self.bitmaps.get_mut(&handle) {
            Some(Bitmap::Device(device)) => Some(device),
            Some(Bitmap::Default | Bitmap::Dib(_) | Bitmap::Artwork(_)) | None => None,
        }
    }

    fn palette(&self, _: Hgdi) -> Option<&[u32]> {
        Some(&[])
    }

    fn tile(&self, handle: Hgdi) -> Option<&Tile> {
        self.tile.as_ref().filter(|(known, _)| *known == handle).map(|(_, tile)| tile)
    }

    fn pen_on(&self, _: &DcState) -> Option<Pen> {
        self.pen
    }

    fn brush_on(&self, _: &DcState, _: Hgdi) -> Option<Brush> {
        self.brush
    }

    fn state_mut(&mut self, handle: Hgdi) -> Option<&mut DcState> {
        self.state.as_mut().filter(|(known, _)| *known == handle).map(|(_, state)| state)
    }

    fn surfaces(&self) -> &WindowSurfaces {
        &self.surfaces
    }

    fn surfaces_mut(&mut self) -> &mut WindowSurfaces {
        &mut self.surfaces
    }
}

/// 装置のビットマップ `bitmap` を選んだ、作ったばかりの DC。
#[must_use]
pub fn dc(bitmap: Hgdi) -> DcState {
    DcState::new(Made {
        surface: Surface::Bitmap(bitmap),
        brush: Hgdi(1),
        palette: Hgdi(2),
        pen: ChosenPen::new(Hgdi(3)),
        attributes: Attributes::new(Hgdi(4)),
        font: ChosenFont::new(Hgdi(5)),
        system: None,
    })
}

impl Regions for Fake {
    fn region(&self, handle: Hgdi) -> Option<&Held> {
        self.regions.get(&handle)
    }

    fn region_mut(&mut self, handle: Hgdi) -> Option<&mut Held> {
        self.regions.get_mut(&handle)
    }

    fn add_region(&mut self, region: Held) -> Option<Hgdi> {
        let handle = Hgdi(0x100_u32.saturating_add(sake_num::Clamped::clamped(self.regions.len())));
        self.regions.insert(handle, region);
        Some(handle)
    }
}

impl clipping::Table for Fake {
    fn dc(&self, dc: Hgdi) -> Option<&DcState> {
        self.state.as_ref().filter(|(known, _)| *known == dc).map(|(_, state)| state)
    }

    fn dc_mut(&mut self, dc: Hgdi) -> Option<&mut DcState> {
        self.state.as_mut().filter(|(known, _)| *known == dc).map(|(_, state)| state)
    }

    fn windows(&self) -> &WindowSurfaces {
        &self.surfaces
    }

    fn standard_space(&self) -> Hgdi {
        Hgdi(8)
    }

    fn halftone_palette(&self, _handle: Hgdi) -> bool {
        false
    }
}

impl Remembering for Fake {
    fn memory_texts(&self, bitmap: Hgdi) -> &[Written] {
        self.texts.get(&bitmap).map(Vec::as_slice).absent(Absent::NotFound, &[])
    }

    fn memory_texts_mut(&mut self, bitmap: Hgdi) -> &mut Vec<Written> {
        self.texts.entry(bitmap).or_default()
    }
}
