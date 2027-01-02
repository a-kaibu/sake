//! 小さなモデルと比べる。

use proptest::prelude::*;

use super::{MOST_NAMES, NameOp, Picking, recorded};
use crate::error::GlError;

#[test]
fn depths_are_single_products() {
    // guest/glselect.golden の depth.at の窓の奥行き。
    assert_eq!([0.0, 0.25, 0.5, 0.75, 1.0].map(recorded), [0, 0x3fff_fdc0, 0x7fff_fb80, 0xbfff_f900, 0xffff_f700]);
    // 切った頂点の、丸めで手前になった奥行き (guest/glselect.golden の more.line.clipped と more.perspective.clipped)。
    assert_eq!([-1_i8, -2].map(|steps| recorded(f32::from(steps) * f32::EPSILON / 2.0)), [0xffff_ff01, 0xffff_fe01]);
}

#[test]
fn names_guard_their_ends() {
    let mut picking = Picking::new(16);
    assert_eq!(picking.name(NameOp::Load(1)), Err(GlError::InvalidOperation));
    assert_eq!(picking.name(NameOp::Pop), Err(GlError::StackUnderflow));
    for name in 0..MOST_NAMES {
        assert_eq!(picking.name(NameOp::Push(u32::try_from(name).unwrap())), Ok(()));
    }
    assert_eq!(picking.name(NameOp::Push(0)), Err(GlError::StackOverflow));
    assert_eq!(picking.depth(), MOST_NAMES);
}

/// 一回の当たりと、その後の名前の呼び出し。
fn steps() -> impl Strategy<Value = Vec<(Option<u32>, NameOp)>> {
    let op = prop_oneof![Just(NameOp::Init), any::<u32>().prop_map(NameOp::Load), any::<u32>().prop_map(NameOp::Push), Just(NameOp::Pop)];
    prop::collection::vec((prop::option::of(any::<u32>()), op), 0..12)
}

proptest! {
    /// 記録は、当たりのあった区切りごとの (名前の数、奥行き二つ、名前) を限りで切ったもの。
    #[test]
    fn records_are_cut_at_the_size(size in 0usize..24, steps in steps()) {
        let (mut picking, mut names, mut held, mut words, mut records) = (Picking::new(size), Vec::new(), Vec::new(), Vec::new(), 0_i32);
        let mut close = |held: &mut Vec<u32>, names: &Vec<u32>| {
            if let (Some(&least), Some(&most)) = (held.iter().min(), held.iter().max()) {
                words.push(u32::try_from(names.len()).unwrap());
                words.extend([least, most]);
                words.extend(names.iter().copied());
                records = records.saturating_add(1);
            }
            held.clear();
        };
        for (depth, op) in steps {
            if let Some(depth) = depth {
                picking.touch(depth);
                held.push(depth);
            }
            if picking.name(op).is_ok() {
                close(&mut held, &names);
                match op {
                    NameOp::Init => names.clear(),
                    NameOp::Load(name) => *names.last_mut().unwrap() = name,
                    NameOp::Push(name) => names.push(name),
                    NameOp::Pop => {
                        names.pop();
                    }
                }
            }
        }
        close(&mut held, &names);
        let taken = picking.finish();
        prop_assert_eq!(taken.hits, if words.len() > size { -1 } else { records });
        words.truncate(size);
        prop_assert_eq!(taken.words, words);
    }

    /// 手前でない奥行きは単精度の積の整数の部分で、手前の奥行きはその大きさを 32 ビットで折り返したもの。
    #[test]
    fn recorded_wraps_below_zero(depth in 0.0f32..=1.0) {
        prop_assert_eq!(f64::from(recorded(depth)).to_bits(), f64::from(depth * 4_294_964_992.0).floor().to_bits());
        prop_assert_eq!(recorded(-depth), recorded(depth).wrapping_neg());
    }
}
