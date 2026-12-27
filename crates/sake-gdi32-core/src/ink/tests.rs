use proptest::prelude::*;
use sake_raster::gdi::styled::UserRuns;
use sake_raster::gdi::wide::{Broken, Cap, Join, Nib};

use sake_num::host_len;

use super::*;

/// kikizake GDI.ROP2.TRUTH と 0 の特例。下位 4 ビットに P,D の全組を並べる。
#[test]
fn exhaustive_rop2_truth_table() {
    for mode in 0u32..=16 {
        let nibble = mode.wrapping_sub(1) & 15;
        assert_eq!(rop2(mode, Inked { pen: 0xcccc_cccc, below: 0xaaaa_aaaa }), nibble.wrapping_mul(0x1111_1111));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 化粧のペンはどの線の種類でも実線の先で、下の 4 ビットより上は線の種類に数えない。
    #[test]
    fn cosmetic_strokes_are_solid(style: u32, width in 0u32..40) {
        prop_assert_eq!(style_kind(style), style % 16);
        let solid = style & !PS_GEOMETRIC & 0x0000_000F;
        let found = nib(Stroke { style: solid, width, user: UserRuns::NONE }, 10.0);
        prop_assert_eq!(found, Ok(Nib::new(width, Cap::Round, Join::Round)));
    }

    /// 幾何のペンはキャップと継ぎと破線の種類を読み、知らないものは訳を返す。
    #[test]
    fn geometric_strokes_read_their_parts(kind in 0u32..16, cap in 0u32..4, join in 0u32..4, width in 1u32..40, miter in 1.0f32..20.0) {
        let style = PS_GEOMETRIC | kind | cap << 8 | join << 12;
        let found = nib(Stroke { style, width, user: UserRuns::NONE }, miter);
        let broken = match kind {
            1 => Some(Broken::Dash),
            2 => Some(Broken::Dot),
            3 => Some(Broken::DashDot),
            4 => Some(Broken::DashDotDot),
            7 => Some(Broken::User(UserRuns::NONE)),
            _ => None,
        };
        let expected = if ![0, 1, 2, 3, 4, 6, 7].contains(&kind) {
            Err(Unmeasured::LineStyle)
        } else if cap == 3 {
            Err(Unmeasured::Cap)
        } else if join == 3 {
            Err(Unmeasured::Join)
        } else {
            let caps = [Cap::Round, Cap::Square, Cap::Flat];
            let joins = [Join::Round, Join::Bevel, Join::Miter(miter)];
            let solid = Nib::new(width, *caps.get(host_len(cap)).unwrap(), *joins.get(host_len(join)).unwrap());
            Ok(match broken {
                Some(broken) => solid.broken(broken),
                None => solid,
            })
        };
        prop_assert_eq!(found, expected);
    }

    /// Rectangle の先は、丸い端と尖った継ぎ。
    #[test]
    fn rectangles_have_mitred_corners(width in 2_u32..100, miter in 1.0_f32..100.0) {
        prop_assert_eq!(rectangle_nib(width, miter), Nib::new(width, Cap::Round, Join::Miter(miter)));
    }
}
