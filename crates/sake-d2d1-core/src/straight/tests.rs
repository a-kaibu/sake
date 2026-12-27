//! 面へ直に描く描画先の判定の、測った組と性質の試験。

use super::{BGRX, Described, judge};
use crate::Refused;
use crate::surface::Surface;
use proptest::prelude::*;
use sake_d3d11_core::resource::{BIND_SHADER, BIND_TARGET};
use sake_vector::form::{BGRA, Format, IGNORED, PREMULTIPLIED, RGBA};
use sake_vector::real::Real;

const DRAWABLE: u32 = BIND_SHADER | BIND_TARGET;

fn dots() -> Option<[Real; 2]> {
    Some([Real::from_int(96); 2])
}

fn described() -> impl Strategy<Value = Described> {
    (0_u32..4, prop::sample::select(vec![0, RGBA, BGRA, BGRX]), 0_u32..5, prop::sample::select(vec![0_u32, 1, 2, 4]), prop::sample::select(vec![0, 5, 0x9100, 0xA000]))
        .prop_map(|(kind, code, alpha, usage, level)| Described { kind, code, alpha, usage, level })
}

fn surface() -> impl Strategy<Value = (u32, u32)> {
    (prop::sample::select(vec![RGBA, BGRA, BGRX]), prop::sample::select(vec![BIND_SHADER, BIND_TARGET, DRAWABLE]))
}

/// 誤りが重なったときの順 (guest/d2dstraight.golden)。
#[test]
fn the_first_wrong_property_decides_the_answer() {
    let plain = Described { kind: 0, code: 0, alpha: PREMULTIPLIED, usage: 0, level: 0 };
    let answer = |wanted, dots| judge(wanted, dots, Surface { format: BGRA, bind: DRAWABLE });
    assert_eq!(answer(plain, dots()), Ok((Format { code: BGRA, alpha: PREMULTIPLIED }, [Real::from_int(96); 2])));
    assert_eq!(answer(Described { kind: 1, alpha: 0, ..plain }, dots()), Err(Refused::Argument));
    assert_eq!(answer(Described { alpha: 0, ..plain }, None), Err(Refused::Argument));
    assert_eq!(answer(Described { alpha: 0, level: 5, ..plain }, dots()), Err(Refused::Argument));
    assert_eq!(answer(Described { alpha: 0, usage: 4, ..plain }, dots()), Err(Refused::Argument));
    assert_eq!(answer(Described { alpha: 0, code: RGBA, ..plain }, dots()), Err(Refused::Argument));
    assert_eq!(answer(Described { alpha: 0, usage: 2, ..plain }, dots()), Err(Refused::PixelFormat));
    assert_eq!(answer(Described { usage: 2, ..plain }, dots()), Err(Refused::Argument));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 作れた描画先は面の形式と頼んだ透けの扱いと点の数で、描く先にできる面にだけ作れる。
    #[test]
    fn a_made_target_draws_into_its_surface(wanted in described(), (format, bind) in surface()) {
        if let Ok((made, given)) = judge(wanted, dots(), Surface { format, bind }) {
            prop_assert_eq!((made.code, made.alpha), (format, wanted.alpha));
            prop_assert!(matches!(made.alpha, PREMULTIPLIED | IGNORED));
            prop_assert!(format != BGRX && bind & BIND_TARGET != 0);
            prop_assert_eq!(Some(given), dots());
        }
    }

    /// ハードウェアの種類は既定と同じで、使い方 1 は使い方 0 と同じで、知っている機能の度合いは答えを変えない。
    #[test]
    fn equivalent_properties_answer_alike(wanted in described(), (format, bind) in surface()) {
        let answer = |wanted| judge(wanted, dots(), Surface { format, bind });
        if wanted.kind == 2 {
            prop_assert_eq!(answer(wanted), answer(Described { kind: 0, ..wanted }));
        }
        if wanted.usage == 1 {
            prop_assert_eq!(answer(wanted), answer(Described { usage: 0, ..wanted }));
        }
        if wanted.level != 5 {
            prop_assert_eq!(answer(wanted), answer(Described { level: 0, ..wanted }));
        }
        if wanted.code == 0 {
            prop_assert_eq!(answer(wanted), answer(Described { code: format, ..wanted }));
        }
    }
}
