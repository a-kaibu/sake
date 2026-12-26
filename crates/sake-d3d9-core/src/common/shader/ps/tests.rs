use proptest::prelude::*;
use sake_raster::fixed3d::{Fetch, Lookup, Register};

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

/// t`to` に書き、t`from` を `modifier` で読む命令 `code`。
fn dependent(code: u32, to: u32, from: u32, modifier: u32) -> [u32; 3] {
    [code, 0xB00F_0000 | to, 0xB0E4_0000 | from | modifier << 24]
}

/// tex t0、`body`、mov r0, t`last`。
fn textured(body: &[u32], last: u32) -> Vec<u32> {
    let mut words = vec![66, 0xB00F_0000];
    words.extend_from_slice(body);
    words.extend_from_slice(&[1, 0x800F_0000, 0xB0E4_0000 | last]);
    words
}

#[test]
fn each_dependent_read_needs_its_version() {
    for (code, least) in [(67, 1), (68, 1), (69, 1), (70, 1), (82, 2), (83, 2), (85, 2)] {
        for minor in 1..=3 {
            let answer = read(minor, &textured(&dependent(code, 1, 0, 0), 1));
            assert_eq!(answer.is_ok(), minor >= least, "命令 {code} の版 1.{minor}");
        }
    }
}

#[test]
fn only_the_matrix_reads_take_a_signed_source_in_version_1_1() {
    assert_eq!(read(1, &textured(&dependent(67, 1, 0, 4), 1)), Err(Fault::Invalid));
    assert_eq!(read(2, &textured(&dependent(67, 1, 0, 4), 1)), Ok(()));
    let pair = [dependent(71, 1, 0, 4), dependent(72, 2, 0, 4)].concat();
    assert_eq!(read(1, &textured(&pair, 2)), Ok(()));
}

#[test]
fn a_row_read_follows_its_pads() {
    let pad = dependent(73, 1, 0, 0);
    let second = dependent(73, 2, 0, 0);
    let product = dependent(74, 3, 0, 0);
    assert_eq!(read(1, &textured(&[pad, second, product].concat(), 3)), Ok(()));
    assert_eq!(read(1, &textured(&[pad, product].concat(), 3)), Err(Fault::Unmeasured));
    assert_eq!(read(1, &textured(&pad, 0)), Err(Fault::Unmeasured));
}

/// テクスチャの命令を並べた本体。
fn fetches() -> impl Strategy<Value = Vec<u32>> {
    let code = prop_oneof![Just(64_u32), Just(65), Just(66), 67..=77_u32, Just(82), Just(83), Just(85), Just(86)];
    prop::collection::vec((code, 0..5_u32, 0..5_u32, prop_oneof![Just(0_u32), Just(4)]), 0..5).prop_map(|list| {
        list.into_iter()
            .flat_map(|(code, to, from, modifier)| match code {
                64..=66 => vec![code, 0xB00F_0000 | to],
                76 => [dependent(code, to, from, modifier).to_vec(), vec![0xA0E4_0000]].concat(),
                _ => dependent(code, to, from, modifier).to_vec(),
            })
            .collect()
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 受けたシェーダーの段は番号の順で、依存する読み取りは前の段を読み、行の読み取りは二つ以上前の段を持つ。
    #[test]
    fn accepted_fetches_only_look_back(minor in 1..=3_u32, body in fetches()) {
        let mut words = vec![0xFFFF_0100 | minor];
        words.extend(body);
        words.extend([1, 0x800F_0000, 0x90E4_0000, 0xFFFF]);
        let Ok(program) = parse(&words) else { return Ok(()) };
        let mut last = None;
        for fetch in &program.fetches {
            let stage = match *fetch {
                Fetch::Sample { stage, .. } | Fetch::Coordinate { stage, .. } | Fetch::Copy { stage, .. } | Fetch::Kill { stage } => stage,
                Fetch::Dependent { to, stage, source, lookup } => {
                    prop_assert_eq!(to, Register::Texture(stage));
                    let Register::Texture(from) = source.register else { return Err(TestCaseError::fail("t# でない元")) };
                    prop_assert!(from < stage);
                    let rows = match lookup {
                        Lookup::Rows2 => 1,
                        Lookup::Rows3 | Lookup::Product | Lookup::Mirrored(_) | Lookup::Viewed => 2,
                        Lookup::Bump { .. } | Lookup::AlphaRed | Lookup::GreenBlue | Lookup::RedGreen | Lookup::DotAlong | Lookup::Dot => 0,
                    };
                    prop_assert!(stage >= rows);
                    stage
                }
            };
            prop_assert!(last < Some(stage));
            last = Some(stage);
        }
        prop_assert_eq!(parse(&words), Ok(program));
    }
}
