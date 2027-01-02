use proptest::prelude::*;

use super::*;

/// 段 `at` の割合を、その段の値だけから数える。
fn share_of(code: u32, source: [f32; 4], target: [f32; 4], at: usize) -> f32 {
    let (own, other, alpha, cover) = (source[at], target[at], source[3], target[3]);
    match code {
        1 => 0.0,
        2 => 1.0,
        3 => own,
        4 => 1.0 - own,
        5 => alpha,
        6 => 1.0 - alpha,
        7 => cover,
        8 => 1.0 - cover,
        9 => other,
        10 => 1.0 - other,
        11 if at == 3 => 1.0,
        11 => alpha.min(1.0 - cover),
        14 => 1.0,
        _ => 0.0,
    }
}

proptest! {
    #[test]
    fn the_factors_and_the_mix_of_four_lanes_are_those_of_each_lane_alone(
        bytes in any::<[[u8; 4]; 2]>(),
        codes in prop::array::uniform2(prop::sample::select(vec![1u32, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 14, 15])),
        mix in 1u32..=5,
    ) {
        let [from, to] = codes;
        let blend = Blend::eight(BlendCodes { source: from, target: to, mix }).unwrap();
        let [source, target] = bytes.map(|lanes| lanes.map(|byte| f32::from(byte) / 255.0));
        let [first, second] = bytes;
        for at in 0..4 {
            let (own, other) = (source[at], target[at]);
            let (one, two) = (own * share_of(from, source, target, at), other * share_of(to, source, target, at));
            let real = match mix { 1 => one + two, 2 => one - two, 3 => two - one, 4 => own.min(other), _ => own.max(other) };
            prop_assert_eq!(blend.real(source, target)[at].to_bits(), real.to_bits());

            // 8 ビット: 割合も 8 ビットで、1 から引くのは 255 から引くこと。
            let byte = |code: u32| {
                let of = |lanes: [u8; 4]| lanes.map(|byte| f32::from(byte));
                let (own, other) = (of(first), of(second));
                match code {
                    1 => 0, 2 => 255, 3 => first[at], 4 => 255 - first[at], 5 => first[3], 6 => 255 - first[3], 7 => second[3], 8 => 255 - second[3],
                    9 => second[at], 10 => 255 - second[at], 11 if at == 3 => 255, 11 => own[3].min(255.0 - other[3]) as u8, 14 => 255, _ => 0,
                }
            };
            let weighed = |value: u8, code: u32| if code == 2 { i32::from(value) * 256 } else { (i32::from(value) * i32::from(byte(code)) * 257) >> 8 };
            let (one, two) = (weighed(first[at], from), weighed(second[at], to));
            let rounded = |sum: i32| u8::try_from((sum.max(0) + 128) / 256).unwrap_or(255);
            let whole = match mix { 1 => rounded(one + two), 2 => rounded(one - two), 3 => rounded(two - one), 4 => first[at].min(second[at]), _ => first[at].max(second[at]) };
            prop_assert_eq!(blend.whole(first, second)[at], whole);
        }
    }
}
