use proptest::prelude::*;
use sake_vector::form::Format;
use sake_vector::image::Image;
use sake_vector::real::Real;

use super::{Asked, Begin, Beginning, Call, Create, Creating, Job, begun, created, format, load, span, store};
use crate::wic::Source;

const JOB: Job = Job { factory: 1, source: 2, out: 3, kind: 0, asked: Asked { code: 0, alpha: 0 }, dots: Some([Real::ONE; 2]) };

fn one(value: u32) -> Vec<u8> {
    value.to_le_bytes().to_vec()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]
    /// 受ける記述は、形式が 0 か元の形式で、透けの扱いが 0 かその形式の持つ扱いだけ。
    #[test]
    fn only_matching_descriptions_are_taken(at in 0usize..8, code in prop::sample::select(vec![0u32, 11, 28, 65, 87, 91]), alpha in 0u32..5) {
        let source = Source::ALL[at];
        let own = match source {
            Source::PremultipliedBgra | Source::Bgr => Some((87, if source == Source::Bgr { 3 } else { 1 })),
            Source::PremultipliedRgba => Some((28, 1)),
            Source::Alpha => Some((65, 1)),
            Source::DeepPremultipliedRgba => Some((11, 1)),
            Source::Bgra | Source::Rgba | Source::Rgb => None,
        };
        let answer = format(&source.guid(), Asked { code, alpha });
        match own {
            None => prop_assert_eq!(answer, Ok(Err(0x8898_2F80))),
            Some(_) if source == Source::Alpha && alpha == 2 && (code == 0 || code == 65) => prop_assert!(answer.is_err()),
            Some((native, mode)) => {
                let fits = (code == 0 || code == native) && (alpha == 0 || alpha == mode);
                let taken = matches!(answer, Ok(Ok(Format { .. })));
                prop_assert_eq!(taken, fits);
                if !fits {
                    prop_assert_eq!(answer, Ok(Err(0x8007_0057)));
                }
            }
        }
    }

    #[test]
    fn creation_calls_in_order(width in 1u32..100, height in 1u32..100) {
        let named = created(Creating::Added(JOB), 1, &[]);
        prop_assert_eq!(named, Ok(Create::Ask(Call::Format(2), Creating::Named(JOB))));
        let guid = Source::PremultipliedBgra.guid().to_vec();
        let Ok(Create::Ask(Call::Size(2), sized)) = created(Creating::Named(JOB), 0, &[guid]) else { return Err(TestCaseError::fail("size")) };
        let Ok(Create::Ask(Call::Size(2), resized)) = created(sized, 0, &[one(width), one(height)]) else { return Err(TestCaseError::fail("size again")) };
        let made = created(resized, 0, &[one(width), one(height)]);
        let wanted = matches!(made, Ok(Create::Make(_, _, _, pixels)) if pixels == [width, height]);
        let undotted = Job { dots: None, ..JOB };
        let kept = Format { code: 87, alpha: 1 };
        let released = created(Creating::Resized(undotted, kept), 0, &[one(width), one(height)]);
        prop_assert_eq!(released, Ok(Create::Ask(Call::Release(2), Creating::Dropped(undotted, 0x8007_0057))));
        prop_assert!(wanted);
    }

    #[test]
    fn a_failed_lock_is_returned_once(code in 0x8000_0000u32.., lock in 1u32..) {
        prop_assert_eq!(begun(Beginning::Locked, code, &[]), Ok(Begin::Fail(code)));
        for step in [Beginning::Pointed { lock }, Beginning::Strided { lock, data: 4 }] {
            prop_assert_eq!(begun(step, code, &[]), Ok(Begin::Ask(Call::Release(lock), Beginning::Dropped { code })));
        }
        prop_assert_eq!(begun(Beginning::Dropped { code }, 0, &[]), Ok(Begin::Fail(code)));
    }

    #[test]
    fn rows_come_back(width in 1u32..9, height in 1u32..9, pad in 0u32..9, seed in any::<u8>()) {
        let mut image = Image::new([width, height], Format { code: 87, alpha: 1 }).ok_or_else(|| TestCaseError::fail("image"))?;
        let stride = width.wrapping_mul(4).wrapping_add(pad);
        let length = span(&image, stride).ok_or_else(|| TestCaseError::fail("span"))?;
        let held: Vec<u8> = (0..length).map(|at| seed.wrapping_add(at.to_le_bytes()[0])).collect();
        load(&mut image, &held, stride);
        let mut back = held.clone();
        for byte in &mut back {
            *byte = !*byte;
        }
        store(&image, &mut back, stride);
        let row = width.wrapping_mul(4);
        for (at, (&new, &old)) in back.iter().zip(&held).enumerate() {
            let inside = u32::try_from(at).ok().and_then(|at| at.checked_rem(stride)).is_some_and(|x| x < row);
            prop_assert_eq!(new, if inside { old } else { !old });
        }
        prop_assert_eq!(span(&image, row.wrapping_sub(1)), None);
    }
}
