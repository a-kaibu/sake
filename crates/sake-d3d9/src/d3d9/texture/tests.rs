//! テクスチャの面と段の並びと、書き換えた所の記録の試験。

use sake_d3d9_core::d3d9::bits::Mip;
use sake_raster::geom::Size;
use proptest::prelude::*;
use sake_raster::geom::Rect;

use super::{Form, Place, Request, Texture};
use sake_d3d9_core::d3d9::bits::{A8R8G8B8, full_chain, level_size};
use crate::d3d9::image::{Image, POOL_DEFAULT, Shape};

fn form() -> impl Strategy<Value = Form> {
    prop_oneof![Just(Form::Flat), Just(Form::Cube)]
}

/// 縁 `edge` の、1x1 までの全ての段を持つテクスチャ。
fn texture(form: Form, edge: u32) -> Texture {
    let shape = Shape { format: A8R8G8B8, usage: 0, pool: POOL_DEFAULT, width: edge, height: edge, depth: 1 };
    let levels = full_chain(Size { width: edge, height: edge });
    let images = (0..form.faces()).flat_map(|_| 0..levels).map(|level| Image::hosted(Shape { width: level_size(edge, Mip(level)), height: level_size(edge, Mip(level)), ..shape }).unwrap()).collect();
    Texture::new((1, None), Request { form, shape, levels }, images)
}

proptest! {
    /// 在る場所は面と段の番号の全ての組だけで、どれも別の段で、形は段の大きさ。
    #[test]
    fn every_place_is_its_own_level(form in form(), edge in 1u32..40, face in 0usize..9, level in 0usize..9) {
        let texture = texture(form, edge);
        let levels = texture.shapes().len();
        let places: Vec<Place> = (0..usize::try_from(form.faces()).unwrap()).flat_map(|face| (0..levels).map(move |level| Place { face, level })).collect();
        let place = Place { face, level };
        let found = places.iter().position(|known| *known == place);
        prop_assert_eq!(texture.index(place), found);
        prop_assert_eq!(texture.image(place).map(|image| image.shape.width), found.map(|_| level_size(edge, Mip(u32::try_from(level).unwrap()))));
    }

    /// 汚した面だけに書き換えた所が残り、取り出すと全ての面が空になる。
    #[test]
    fn only_the_soiled_face_is_written(form in form(), edge in 8u32..40, face in 0usize..9, (left, top, right, bottom) in (0u32..4, 0u32..4, 4u32..8, 4u32..8)) {
        let mut texture = texture(form, edge);
        let whole = Rect { left: 0, top: 0, right: edge, bottom: edge };
        let faces = usize::try_from(form.faces()).unwrap();
        prop_assert_eq!(texture.take_dirty(), (0..faces).map(|face| (face, whole)).collect::<Vec<_>>());
        let part = Rect { left, top, right, bottom };
        let soiled = texture.soil(face, part);
        prop_assert_eq!(soiled.is_some(), face < faces);
        let expected: Vec<_> = soiled.map(|()| (face, part)).into_iter().collect();
        prop_assert_eq!(&texture.dirty(), &expected);
        prop_assert_eq!(texture.take_dirty(), expected);
        prop_assert_eq!(texture.dirty(), Vec::new());
    }
}
