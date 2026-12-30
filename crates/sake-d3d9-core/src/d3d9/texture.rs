//! テクスチャの形と段。

use std::rc::Rc;

use sake_num::host_len;
use sake_raster::geom::Rect;
use sake_save::Save;
use sake_winapi::guest::Va;

use super::image::Image;
use super::layout::{Faces, Step};
use super::surface::{Cuboid, Shape};
use crate::common::Dirty;

/// D3DTEXF_LINEAR。
pub const LINEAR: u32 = 2;

/// テクスチャの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Form {
    /// IDirect3DTexture9。
    Flat,
    /// IDirect3DCubeTexture9。
    Cube,
    /// IDirect3DVolumeTexture9。
    Volume,
}

impl Form {
    /// 面の数。
    ///
    /// # 契約
    /// - 後: 立方体なら 6、他は 1 @test(tests::places_and_faces_number_the_levels) @kani(d3d9_cube_places)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32{v: v == 1 || v == 6})]
    pub const fn faces(self) -> u32 {
        match self {
            Form::Flat | Form::Volume => 1,
            Form::Cube => 6,
        }
    }
}

/// ゲストの渡した、面と段の番号。
#[derive(Clone, Copy, Debug)]
pub struct Numbers {
    /// 面の番号。
    pub face: u32,
    /// 段の番号。
    pub level: u32,
}

/// テクスチャの中の段の場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// 面の番号 (D3DCUBEMAP_FACES。立方体でなければ 0)。
    pub face: usize,
    /// 段の番号 (0 が最も大きい)。
    pub level: usize,
}

impl Place {
    /// 初めの面の一番大きい段。
    pub const FIRST: Place = Place { face: 0, level: 0 };

    /// ゲストの渡した面と段の番号の場所。
    ///
    /// # 契約
    /// - 後: 同じ番号の場所 @test(tests::places_and_faces_number_the_levels) @kani(d3d9_cube_places)
    #[must_use]
    #[flux_rs::spec(fn(Numbers) -> Self)]
    pub fn of(Numbers { face, level }: Numbers) -> Self {
        Place { face: host_len(face), level: host_len(level) }
    }
}

/// テクスチャの一つの段。
#[derive(Debug, Save)]
pub struct Level {
    /// 中身。
    pub image: Image,
    /// 段の面のオブジェクト (GetSurfaceLevel が初めて要るときに作り、いつも同じものを返す)。
    pub surface: Option<u32>,
}

/// IDirect3DTexture9 か IDirect3DCubeTexture9 の状態。
#[derive(Debug, Save)]
pub struct Texture {
    /// 装置のオブジェクト。
    pub device: u32,
    /// ゲストのメモリに置いた全ての段の領域の先頭。
    pub memory: Option<Va>,
    /// 段。面の順に、面の中では大きい順に並べる。
    pub levels: Vec<Level>,
    /// 初めの面の一番大きい段の、最後の UpdateTexture か、MANAGED なら最後の描画から書き換えた所。
    pub dirty: Dirty<Rect<u32>>,
    /// 使う一番細かい段 (SetLOD)。
    pub lod: u32,
    /// 段を自動で作るときの取り方 (D3DTEXTUREFILTERTYPE)。
    pub filter: u32,
    /// 装置が標本する、MANAGED のテクスチャの一番大きい段の写し ([`crate::d3d9::update::refresh`] が描く前に合わせる)。他は空。
    pub shown: Rc<Vec<u8>>,
    /// 形。
    pub form: Form,
    /// 初めの面の後の面の、[`Self::dirty`] と同じ記録。
    pub sides: Vec<Dirty<Rect<u32>>>,
    /// 立体のテクスチャの、一番大きい段の書き換えた所。他の形は空。
    pub boxes: Dirty<Cuboid>,
}

impl Texture {
    /// 装置と画素の領域 `(device, memory)` の、求め `request` の全ての段 `images` を面の順に持つテクスチャ。
    ///
    /// # 契約
    /// - 前: `images` は、求めの形の面ごとに同じ数の段 @caller
    /// - 後: 全ての面の一番大きい段は、全体が書き換えた所 @test(only_the_soiled_face_is_written) @test(sake::guests d3d9cube::the_default_host_matches_windows)
    #[must_use]
    pub fn new((device, memory): (u32, Option<Va>), Request { form, shape, .. }: Request, images: Vec<Image>) -> Self {
        let whole = || Dirty::all(shape.bounds());
        let levels = images.into_iter().map(|image| Level { image, surface: None }).collect();
        let boxes = if form == Form::Volume { Dirty::all(shape.whole()) } else { Dirty::none() };
        Texture { device, memory, levels, dirty: whole(), lod: 0, filter: LINEAR, shown: Rc::default(), form, sides: (1..form.faces()).map(|_| whole()).collect(), boxes }
    }

    /// 場所 `place` の段の、[`Self::levels`] の中の番号。
    ///
    /// # 契約
    /// - 拒む: 面か段が無ければ `None`
    /// - 後: 段の番号 @test(sake::guests d3d9cube::the_default_host_matches_windows)
    #[must_use]
    pub fn index(&self, place: Place) -> Option<usize> {
        Faces(self.form.faces()).number(self.levels.len(), Step { face: place.face, level: place.level })
    }

    /// 場所 `place` の段。面か段が無ければ `None`。
    #[must_use]
    pub fn level(&self, place: Place) -> Option<&Level> {
        self.levels.get(self.index(place)?)
    }

    /// 場所 `place` の段の中身。
    #[must_use]
    pub fn image(&self, place: Place) -> Option<&Image> {
        self.level(place).map(|level| &level.image)
    }

    /// [`Texture::image`] の書き換えられる形。
    #[must_use]
    #[flux_rs::spec(fn(&mut Self, Place) -> Option<&mut Image>)]
    pub fn image_mut(&mut self, place: Place) -> Option<&mut Image> {
        let index = self.index(place)?;
        self.levels.get_mut(index).map(|level| &mut level.image)
    }

    /// 一番大きい段から順の、一つの面の段の形。どの面も同じ。
    #[must_use]
    pub fn shapes(&self) -> Vec<Shape> {
        (0..).map_while(|level| self.image(Place { face: 0, level })).map(|image| image.shape).collect()
    }

    /// 面 `face` の一番大きい段の矩形 `part` を汚す。
    ///
    /// # 契約
    /// - 拒む: 面か段が無ければ `None`
    /// - 後: `part` が面 `face` の書き換えた所に加わり、他の面は変わらない @test(sake::guests d3d9tex::the_default_host_matches_windows) @test(sake::guests d3d9cube::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, usize, Rect<u32>) -> Option<()>)]
    pub fn soil(&mut self, face: usize, part: Rect<u32>) -> Option<()> {
        let bounds = self.image(Place::FIRST)?.shape.bounds();
        let kept = std::iter::once(&mut self.dirty).chain(&mut self.sides).nth(face)?;
        kept.add(bounds, part);
        Some(())
    }

    /// 全ての面の書き換えた所を取り出して、記録を空にする。
    ///
    /// # 契約
    /// - 後: 面の番号と矩形の、面の順の組。記録に書き換えた所は無い @test(sake::guests d3d9tex::the_default_host_matches_windows) @test(sake::guests d3d9cube::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> Vec<(usize, Rect<u32>)>)]
    pub fn take_dirty(&mut self) -> Vec<(usize, Rect<u32>)> {
        std::iter::once(&mut self.dirty).chain(&mut self.sides).zip(0..).flat_map(|(kept, face)| kept.take().into_iter().map(move |part| (face, part))).collect()
    }

    /// 書き換えた所。[`Texture::take_dirty`] の返すものと同じで、記録は変えない。
    #[must_use]
    pub fn dirty(&self) -> Vec<(usize, Rect<u32>)> {
        std::iter::once(&self.dirty).chain(&self.sides).zip(0..).flat_map(|(kept, face)| kept.parts().iter().map(move |part| (face, *part))).collect()
    }

    /// 立体の一番大きい段の直方体 `part` を汚す。
    ///
    /// # 契約
    /// - 拒む: 段が無ければ `None`
    /// - 後: `part` が書き換えた所に加わる @test(sake::guests d3d9volume::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Cuboid) -> Option<()>)]
    pub fn soil_box(&mut self, part: Cuboid) -> Option<()> {
        let bounds = self.image(Place::FIRST)?.shape.whole();
        self.boxes.add(bounds, part);
        Some(())
    }

    /// 立体の書き換えた所を取り出して、記録を空にする。
    ///
    /// # 契約
    /// - 後: 足した順の直方体。記録に書き換えた所は無い @test(sake::guests d3d9volume::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> Vec<Cuboid>)]
    pub fn take_boxes(&mut self) -> Vec<Cuboid> {
        self.boxes.take()
    }

    /// 全ての面の全ての段の中身。
    #[must_use]
    pub fn images(&self) -> Vec<&Image> {
        self.levels.iter().map(|level| &level.image).collect()
    }

    /// GetDC で DC を貸している段が在るか。
    ///
    /// # 契約
    /// - 後: どれかの段が DC を貸していれば真 @test(sake::guests d3d9tex::the_default_host_matches_windows)
    #[must_use]
    pub fn drawn_on(&self) -> bool {
        self.levels.iter().any(|level| level.image.drawn_on())
    }

    /// 作った段の面のオブジェクト。
    #[must_use]
    pub fn surfaces(&self) -> Vec<u32> {
        self.levels.iter().filter_map(|level| level.surface).collect()
    }
}

/// CreateTexture と CreateCubeTexture の引数の形。
#[derive(Clone, Copy, Debug)]
pub struct Request {
    /// テクスチャの形。
    pub form: Form,
    /// 最も大きい段の形。
    pub shape: Shape,
    /// 求めた段の数 (0 は全て)。
    pub levels: u32,
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
