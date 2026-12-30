//! テクスチャの段の場所の証明。

use super::{Form, Numbers, Place};

/// 面と段の番号はゲストの渡したままで、立方体の面は六つ、他は一つ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_cube_places() {
    let (face, level): (u32, u32) = (kani::any(), kani::any());
    let place = Place::of(Numbers { face: face, level: level });
    assert!(u32::try_from(place.face) == Ok(face) && u32::try_from(place.level) == Ok(level));
    let form = if kani::any() { Form::Cube } else { Form::Flat };
    assert_eq!(form.faces() == 6, form == Form::Cube);
    assert!(form.faces() == 6 || form.faces() == 1);
}
