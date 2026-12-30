use proptest::prelude::*;
use sake_raster::geom::Rect;
use sake_winapi::guest::Va;

use super::{Form, Numbers, Place, Request, Texture};
use crate::d3d9::image::{Image, Pixels};
use crate::d3d9::surface::{Cuboid, Shape};

/// 一辺が `side >> level` の段の形。
fn level_shape(side: u32, level: u32) -> Shape {
    Shape { format: 21, usage: 0, pool: 1, width: (side >> level).max(1), height: (side >> level).max(1), depth: (side >> level).max(1) }
}

/// 形 `form` の、`levels` 段のテクスチャ。
fn texture(form: Form, side: u32, levels: u32) -> Texture {
    let images = (0..form.faces()).flat_map(|_| (0..levels).map(|level| Image::new(level_shape(side, level), Pixels::Guest(Va::new(level))))).collect();
    let shape = level_shape(side, 0);
    Texture::new((7, None), Request { form, shape, levels }, images)
}

fn form() -> impl Strategy<Value = Form> {
    prop_oneof![Just(Form::Flat), Just(Form::Cube), Just(Form::Volume)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 段の番号は面の順に、面の中では大きい順で、無い面と段は無い。
    #[test]
    fn places_and_faces_number_the_levels(form in form(), levels in 1u32..5, face in 0u32..8, level in 0u32..6) {
        let mut made = texture(form, 16, levels);
        let faces = if form == Form::Cube { 6 } else { 1 };
        prop_assert_eq!(form.faces(), faces);
        let place = Place::of(Numbers { face, level });
        let exists = face < faces && level < levels;
        let number = exists.then(|| usize::try_from(face.saturating_mul(levels).saturating_add(level)).ok()).flatten();
        prop_assert_eq!(made.index(place), number);
        prop_assert_eq!(made.level(place).is_some(), exists);
        prop_assert_eq!(made.image_mut(place).map(|image| image.shape), exists.then(|| level_shape(16, level)));
        prop_assert_eq!(made.image(place).map(|image| image.shape), exists.then(|| level_shape(16, level)));
        prop_assert_eq!(made.shapes(), (0..levels).map(|level| level_shape(16, level)).collect::<Vec<_>>());
        prop_assert_eq!(made.images().len(), usize::try_from(faces.saturating_mul(levels))?);
        prop_assert!(made.surfaces().is_empty() && !made.drawn_on());
    }

    /// 新しいテクスチャは全ての面の全体が書き換えた所で、取り出した後は足した所だけが、足した面にだけ残る。
    #[test]
    fn only_the_soiled_face_is_written(form in form(), face in 0usize..6, corner in (0i32..8, 0i32..8)) {
        let mut made = texture(form, 16, 2);
        let whole = Rect { left: 0, top: 0, right: 16, bottom: 16 };
        let faces = usize::try_from(form.faces())?;
        let fresh = made.take_dirty();
        prop_assert_eq!(fresh, (0..faces).map(|face| (face, whole)).collect::<Vec<_>>());
        prop_assert!(made.dirty().is_empty());
        let part = Rect { left: corner.0, top: corner.1, right: corner.0.saturating_add(4), bottom: corner.1.saturating_add(4) };
        let part = Rect { left: u32::try_from(part.left)?, top: u32::try_from(part.top)?, right: u32::try_from(part.right)?, bottom: u32::try_from(part.bottom)? };
        prop_assert_eq!(made.soil(face, part).is_some(), face < faces);
        let kept = made.dirty();
        prop_assert_eq!(kept.clone(), if face < faces { vec![(face, part)] } else { Vec::new() });
        prop_assert_eq!(made.take_dirty(), kept);
    }

    /// 立体の書き換えた直方体は足した順に一度だけ取り出せて、他の形は初めから空。
    #[test]
    fn boxes_are_taken_once(form in form()) {
        let mut made = texture(form, 8, 1);
        let fresh = made.take_boxes();
        prop_assert_eq!(fresh.is_empty(), form != Form::Volume);
        let part = Cuboid { area: Rect { left: 1, top: 1, right: 3, bottom: 3 }, front: 0, back: 2 };
        prop_assert!(made.soil_box(part).is_some());
        prop_assert_eq!(made.take_boxes(), vec![part]);
        prop_assert!(made.take_boxes().is_empty());
    }
}
