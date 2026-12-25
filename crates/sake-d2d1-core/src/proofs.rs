//! 面の判定の Kani の証明。

use super::straight::{Described, judge as straight};
use super::surface::{Asked, judge};
use sake_d3d11_core::resource::{BIND_SHADER, BIND_TARGET};
use sake_vector::real::Real;

/// 全ての記述・形式・結び付け: 面へ直に描く描画先は、面の形式で、描く先にできる面にだけ作れる。
#[kani::proof]
#[kani::unwind(6)]
fn d2d_straight_targets() {
    let wanted: Described = kani::any();
    let (format, bind): (u32, u32) = (kani::any(), kani::any());
    let valid: bool = kani::any();
    let dots = valid.then_some([Real::from_int(96); 2]);
    if let Ok(Ok((made, _))) = straight(wanted, dots, format, bind) {
        assert!(valid && made.code == format && matches!(made.alpha, 1 | 3) && bind != BIND_SHADER);
        assert!(matches!(format, 28 | 87) && matches!(wanted.kind, 0 | 2) && wanted.usage < 2);
    }
}

/// 全ての形式・結び付け・記述: 面のビットマップは面の形式で、選択肢は面の結び付けに合い、描く先になるのは透けを扱える形式だけ。
#[kani::proof]
#[kani::unwind(6)]
fn d2d_surface_bitmaps() {
    let (format, bind): (u32, u32) = (kani::any(), kani::any());
    let asked: Option<Asked> = kani::any();
    if let Ok(Ok((made, options))) = judge(format, bind, asked) {
        assert!(made.code == format && options < 4);
        assert!(options & 1 == 0 || bind & BIND_TARGET != 0);
        assert!(options & 2 != 0 || bind & BIND_SHADER != 0);
        assert!(!matches!(format, 61 | 88) || (made.alpha == 3 && options & 1 == 0));
        assert!(format != 65 || made.alpha == 1);
    }
}
