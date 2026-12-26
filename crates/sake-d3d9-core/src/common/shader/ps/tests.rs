use proptest::prelude::*;

use super::{Fault, parse};

/// ps_1_`minor` の `body` を読んだ結果が受けられるか。
fn read(minor: u32, body: &[u32]) -> Result<(), Fault> {
    let mut words = vec![0xFFFF_0100 | minor];
    words.extend_from_slice(body);
    words.push(0xFFFF);
    parse(&words).map(|_program| ())
}

/// mov r0, v0。
const MOVE: [u32; 3] = [1, 0x800F_0000, 0x90E4_0000];

#[test]
fn a_move_of_the_vertex_color_is_a_program() {
    for minor in 1..=4 {
        assert_eq!(read(minor, &MOVE), Ok(()));
    }
}

#[test]
fn r0_needs_every_lane() {
    assert_eq!(read(1, &[1, 0x8007_0000, 0x90E4_0000]), Err(Fault::Invalid));
}

#[test]
fn only_version_1_1_refuses_negating_a_saturated_value() {
    // mov_sat r0, v0 ; mov r0, -r0
    let body = [1, 0x801F_0000, 0x90E4_0000, 1, 0x800F_0000, 0x81E4_0000];
    assert_eq!(read(1, &body), Err(Fault::Invalid));
    assert_eq!(read(2, &body), Ok(()));
}

#[test]
fn the_ninth_slot_is_refused() {
    assert_eq!(read(1, &MOVE.repeat(8)), Ok(()));
    assert_eq!(read(1, &MOVE.repeat(9)), Err(Fault::Invalid));
}

#[test]
fn interpolation_takes_no_negated_share() {
    // lrp r0, -v0, v0, v0
    assert_eq!(read(1, &[18, 0x800F_0000, 0x91E4_0000, 0x90E4_0000, 0x90E4_0000]), Err(Fault::Invalid));
}

/// mov r0.rgb, v0 と、並べる印の付いた mov の書く先 `to`。
fn pair(to: u32) -> [u32; 6] {
    [1, 0x8007_0000, 0x90E4_0000, 0x4000_0001, to, 0x90E4_0000]
}

#[test]
fn only_a_color_and_an_alpha_share_a_slot() {
    assert_eq!(read(1, &pair(0x8008_0000)), Ok(()));
    assert_eq!(read(1, &pair(0x8007_0000)), Err(Fault::Invalid));
    assert_eq!(read(1, &[0x4000_0001, 0x800F_0000, 0x90E4_0000]), Err(Fault::Invalid));
    assert_eq!(read(1, &pair(0x8008_0000).repeat(8)), Ok(()));
    assert_eq!(read(1, &pair(0x8008_0000).repeat(9)), Err(Fault::Invalid));
}

#[test]
fn a_killed_coordinate_is_not_read() {
    // texkill t0 ; mov r0, t0
    assert_eq!(read(1, &[65, 0xB00F_0000, 1, 0x800F_0000, 0xB0E4_0000]), Err(Fault::Invalid));
    assert_eq!(read(1, &[65, 0xB00F_0000, 1, 0x800F_0000, 0x90E4_0000]), Ok(()));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn reading_never_stops(minor in 1..=4_u32, body in prop::collection::vec(prop_oneof![any::<u32>(), 0..100_u32, (0x8000_0000..0xC000_0000_u32)], 0..24)) {
        let mut words = vec![0xFFFF_0100 | minor];
        words.extend(body);
        words.push(0xFFFF);
        let _answer = parse(&words);
    }
}
