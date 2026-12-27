use proptest::prelude::*;
use sake_winapi::args::ComObject;
use sake_winapi::step::Halt;
use crate::cases::DwriteCase;
use super::*;

/// ポインタ 1 だけが描画の設定の表。
#[derive(Clone, Copy)]
struct One(Params);

impl Table for One {
    fn params(&self, ComObject(this): ComObject) -> Option<Params> {
        (this == 1).then_some(self.0)
    }
}

fn params() -> impl Strategy<Value = Params> {
    let word = || prop_oneof![Just(0u32), Just(crate::real::ONE), Just(0x4380_0000), Just(0x8000_0000), any::<u32>()];
    let number = || prop_oneof![0..10u32, any::<u32>()];
    (word(), word(), word(), word(), number(), number(), number()).prop_map(|(gamma, contrast, gray, level, geometry, mode, fit)| Params { gamma, contrast, gray, level, geometry, mode, fit })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 各方法は、作ったときの値を返す。小数は ST(0)、番号は EAX。
    #[test]
    fn the_getters_answer_from_the_table(given in params()) {
        let one = One(given);
        let table = Rendering(&one);
        let at = (ComObject(1),);
        let singles = [(get_gamma(table, at), given.gamma), (get_enhanced_contrast(table, at), given.contrast), (get_grayscale_enhanced_contrast(table, at), given.gray), (get_clear_type_level(table, at), given.level)];
        for (got, word) in singles {
            prop_assert_eq!(got, Ok(Answer::single(word)));
        }
        let old = if given.mode == 7 { 5 } else { given.mode };
        let numbers = [(get_pixel_geometry(table, at), given.geometry), (get_rendering_mode(table, at), old), (get_rendering_mode_1(table, at), given.mode), (get_grid_fit_mode(table, at), given.fit)];
        for (got, number) in numbers {
            prop_assert_eq!(got, Ok(Answer::new(number)));
        }
        prop_assert_eq!(given.old_mode(), old);
        prop_assert_eq!(get_gamma(table, (ComObject(2),)), Err(Halt::Refused(DwriteCase::NotObject.into())));
    }

    /// 受けるのは、小数と番号が全て範囲に収まる組だけ。
    #[test]
    fn only_values_in_range_are_accepted(given in params(), new in any::<bool>()) {
        let real = |bits: u32| f32::from_bits(bits);
        let modes = if new { Modes::New } else { Modes::Old };
        let within = real(given.gamma) > 0.0 && real(given.gamma) <= 256.0 && real(given.contrast) >= 0.0 && real(given.gray) >= 0.0 && real(given.level) >= 0.0
            && given.geometry < 3 && given.fit < 3 && given.mode < if new { 8 } else { 7 };
        prop_assert_eq!(given.accepted(modes), within);
    }
}
