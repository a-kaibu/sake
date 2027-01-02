use proptest::prelude::*;

use super::*;

const fn guid(data: u32, mid: u16, high: u16, rest: [u8; 8]) -> [u8; 16] {
    let [a, b, c, d] = data.to_le_bytes();
    let [e, f] = mid.to_le_bytes();
    let [g, h] = high.to_le_bytes();
    let [i, j, k, l, m, n, o, p] = rest;
    [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p]
}

#[test]
fn guids_name_their_effects() {
    let blur = guid(0x633c_80a4, 0x1843, 0x482b, [0x9e, 0xf2, 0xbe, 0x28, 0x34, 0xc5, 0xfd, 0xd4]);
    let tint = guid(0x1077_af00, 0x2848, 0x4441, [0x94, 0x89, 0x44, 0xad, 0x4c, 0x2d, 0x7a, 0x2c]);
    assert_eq!(named(blur), Named::Blur);
    assert_eq!(named(tint), Named::Other);
    assert_eq!(named([0; 16]), Named::Unknown);
}

proptest! {
    #[test]
    fn only_listed_guids_are_effects(bytes in any::<[u8; 16]>()) {
        let listed = u128::from_le_bytes(bytes) == BLUR || OTHERS.contains(&u128::from_le_bytes(bytes));
        prop_assert_eq!(named(bytes) == Named::Unknown, !listed);
    }

    #[test]
    fn a_radius_outside_the_range_is_refused(radius in any::<u32>(), expand in any::<u32>()) {
        let value = f32::from_bits(radius);
        let made = Blur { radius, expand }.checked();
        prop_assert_eq!(made.is_some(), (0.0..=256.0).contains(&value));
        if let Some(made) = made {
            prop_assert_eq!(made.words(), [radius, expand]);
        }
    }
}
