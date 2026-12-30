//! 版と記述の形の証明。

use super::{DrawVersion, SurfaceVersion};

/// 本体は版ごとに一つの番地を持つ: 作った版は本体の番地、後から足した版は足した番地で、足しても先の版の番地は変わらず、足していない版は番地を持たない。
#[kani::proof]
#[kani::unwind(4)]
fn ddraw_older_faces_are_apart() {
    use crate::faces::Faces;
    let (made, second, third, asked) = (kani::any::<DrawVersion>(), kani::any(), kani::any(), kani::any());
    let (core, at, later): (u32, u32, u32) = kani::any();
    kani::assume(made != second && made != third && second != third);
    let mut faces = Faces::new(made);
    assert!(faces.add(second, at));
    assert!(faces.add(third, later));
    let expected = if asked == made {
        Some(core)
    } else if asked == second {
        Some(at)
    } else if asked == third {
        Some(later)
    } else {
        None
    };
    assert_eq!(faces.find(core, asked), expected);
}

/// 版と記述: 全ての版で、GetCaps の語の数と記述の大きさは DDSCAPS2 の版かどうかで一緒に決まり、作る面・付いている面を渡すときの版の記述も同じ形になる。
/// 記述の大きさから戻した形は元の形で、ほかの大きさは形にならない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_faces_join() {
    use crate::faces::DescForm;
    use crate::faces::form_of;
    let surface: SurfaceVersion = kani::any();
    let later = matches!(surface, SurfaceVersion::Fourth | SurfaceVersion::Seventh);
    assert_eq!((surface.form().size(), surface.caps_words()), if later { (0x7c, 4) } else { (0x6c, 1) });
    assert_eq!(surface.attached().form(), surface.form());
    assert_eq!(surface.attached(), if later { surface } else { SurfaceVersion::First });
    let (draw, made) = match kani::any::<u8>() {
        0 => (DrawVersion::First, SurfaceVersion::First),
        1 => (DrawVersion::Second, SurfaceVersion::First),
        2 => (DrawVersion::Fourth, SurfaceVersion::Fourth),
        _other => (DrawVersion::Seventh, SurfaceVersion::Seventh),
    };
    assert_eq!(draw.surface(), made);
    let size: u32 = kani::any();
    match form_of(size) {
        Some(form) => assert_eq!(form.size(), size),
        None => assert!(size != DescForm::First.size() && size != DescForm::Second.size()),
    }
}

/// EnumDisplayModes の呼び返しの深さ: どちらの形の記述でも、枠・記述・引数二つと戻り先の和が、実機で測った深さになる。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_callback_depth() {
    use crate::faces::DescForm;
    let (form, depth) = if kani::any() { (DescForm::First, 0x280) } else { (DescForm::Second, 0x1c0) };
    assert_eq!(form.frame() + form.size() + 12, depth);
    assert_eq!(form.frame() % 4, 0);
}
