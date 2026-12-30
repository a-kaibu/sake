//! Direct3D 9 の規則の証明: 装置の設定の語、版の番号。Windows 実機との照合は
//! guest/d3d9init.c・d3d9caps.c・d3d9pure.c の縦断試験。

use sake_d3d9_core::d3d9::copy::{extent};
use super::device::dialog_answer;
use super::image::Shape;
use super::texture::{Form, Numbers, Place};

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

/// 場面の中だけ断る。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_dialog_answers() {
    let scene: bool = kani::any();
    assert_eq!(dialog_answer(scene), if scene { 0x8876_086C } else { 0 });
}
