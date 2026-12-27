//! 試験の `Canvas`: ハンドルで引くビットマップと一つの模様と、ウィンドウの無い画面。

use sake_host::screen::Screen;
use sake_ordered::BTreeMap;

use super::Canvas;
use crate::brushing::Tile;
use crate::dc::Hgdi;
use crate::state::{Bitmap, Device};
use crate::windowed::WindowSurfaces;

/// ビットマップの表と、模様のブラシ一つ。パレットは空。
pub struct Fake {
    bitmaps: BTreeMap<Hgdi, Bitmap>,
    tile: Option<(Hgdi, Tile)>,
    surfaces: WindowSurfaces,
}

impl Default for Fake {
    fn default() -> Self {
        Self { bitmaps: BTreeMap::new(), tile: None, surfaces: WindowSurfaces::new(Screen::default()) }
    }
}

impl Fake {
    /// ビットマップを足す。
    pub fn put(&mut self, handle: Hgdi, bitmap: Bitmap) {
        self.bitmaps.insert(handle, bitmap);
    }

    /// 模様のブラシを置く。
    pub fn put_tile(&mut self, handle: Hgdi, tile: Tile) {
        self.tile = Some((handle, tile));
    }
}

impl Canvas for Fake {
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

    fn surfaces(&self) -> &WindowSurfaces {
        &self.surfaces
    }

    fn surfaces_mut(&mut self) -> &mut WindowSurfaces {
        &mut self.surfaces
    }
}
