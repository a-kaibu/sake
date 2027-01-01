//! 面のビットマップの判定の、測った組と性質の試験。

use super::{Asked, CANNOT_DRAW, CPU_READ, PREMULTIPLIED, Surface, TARGET, judge, plain_format};
use crate::Refused;
use proptest::prelude::*;
use sake_d3d11_core::resource::{BIND_SHADER, BIND_TARGET};
use sake_vector::form::{BGRA, Format, Requested};

/// 測った結び付け。
const BINDS: [u32; 3] = [BIND_SHADER, BIND_TARGET, BIND_SHADER | BIND_TARGET];
/// 測った面の形式。
const FORMATS: [u32; 8] = [2, 10, 28, 61, 65, 87, 88, 91];

fn any_asked() -> impl Strategy<Value = Option<Asked>> {
    proptest::option::of((prop::sample::select(vec![0, 28, 87, 88]), 0_u32..5, 0_u32..6).prop_map(|(format, alpha, options)| Asked { format, alpha, options }))
}

/// 記述が NULL の面のビットマップは、結び付けで選択肢が決まる。
#[test]
fn a_surface_without_a_description_follows_its_bind_flags() {
    let bgra = Format { code: BGRA, alpha: PREMULTIPLIED };
    assert_eq!(judge(Surface { format: BGRA, bind: BIND_SHADER | BIND_TARGET }, None), Ok((bgra, TARGET)));
    assert_eq!(judge(Surface { format: BGRA, bind: BIND_TARGET }, None), Ok((bgra, TARGET | CANNOT_DRAW)));
    assert_eq!(judge(Surface { format: BGRA, bind: BIND_SHADER }, None), Ok((bgra, 0)));
    assert_eq!(judge(Surface { format: 88, bind: BIND_SHADER }, None), Err(Refused::PixelFormat));
}

/// CPU で読むだけのビットマップは、結び付けが揃っていても面からは作れない。
#[test]
fn a_surface_bitmap_is_never_read_back_only() {
    let asked = Some(Asked { format: 0, alpha: PREMULTIPLIED, options: CPU_READ });
    assert_eq!(judge(Surface { format: BGRA, bind: BIND_SHADER | BIND_TARGET }, asked), Err(Refused::Argument));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 作れたビットマップは面の形式で、描く先と描ける印は面の結び付けに合う。
    #[test]
    fn a_made_bitmap_fits_its_surface(format in prop::sample::select(FORMATS.to_vec()), bind in prop::sample::select(BINDS.to_vec()), asked in any_asked()) {
        if let Ok((made, options)) = judge(Surface { format, bind }, asked) {
            prop_assert_eq!(made.code, format);
            prop_assert!(options & TARGET == 0 || bind & BIND_TARGET != 0);
            prop_assert!(options & CANNOT_DRAW != 0 || bind & BIND_SHADER != 0);
        }
    }

    /// 記述の形式 0 は、面の形式を名指すのと同じ。
    #[test]
    fn the_unknown_format_means_the_surface_format(format in prop::sample::select(FORMATS.to_vec()), bind in prop::sample::select(BINDS.to_vec()), alpha in 0_u32..5, options in 0_u32..6) {
        prop_assert_eq!(
            judge(Surface { format, bind }, Some(Asked { format: 0, alpha, options })),
            judge(Surface { format, bind }, Some(Asked { format, alpha, options }))
        );
    }

    /// 結び付けを増やしても、同じ記述が作れなくなることはない。
    #[test]
    fn more_bind_flags_refuse_nothing_more(format in prop::sample::select(FORMATS.to_vec()), bind in prop::sample::select(BINDS.to_vec()), alpha in prop::sample::select(vec![1_u32, 3]), options in 0_u32..5) {
        let asked = Some(Asked { format: 0, alpha, options });
        if let Ok(made) = judge(Surface { format, bind }, asked) {
            prop_assert_eq!(judge(Surface { format, bind: BIND_SHADER | BIND_TARGET }, asked), Ok(made));
        }
    }

    /// 結び付けに合わない選択肢は、形式によらず E_INVALIDARG。
    #[test]
    fn a_target_needs_the_render_target_flag(format in prop::sample::select(FORMATS.to_vec()), alpha in prop::sample::select(vec![1_u32, 3]), options in prop::sample::select(vec![TARGET, TARGET | CANNOT_DRAW])) {
        prop_assert_eq!(judge(Surface { format, bind: BIND_SHADER }, Some(Asked { format: 0, alpha, options })), Err(Refused::Argument));
    }

    /// 測った組だけが作れ、透けを掛けない値と指定の無い形式は PixelFormat。
    #[test]
    fn plain_bitmaps_take_the_measured_formats(code in prop::sample::select(vec![0_u32, 28, 65, 87, 88, 2]), alpha in 0_u32..4) {
        let made = plain_format(Requested { code, alpha });
        let good = [(87, 1), (87, 3), (28, 1), (28, 3), (88, 3), (65, 1)].contains(&(code, alpha));
        prop_assert_eq!(made == Ok(Format { code, alpha }), good);
        prop_assert_eq!(made == Err(Refused::PixelFormat), [(87, 0), (87, 2), (0, 0), (0, 1)].contains(&(code, alpha)));
    }
}
