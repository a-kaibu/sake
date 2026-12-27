//! 入れ物の読み方の性質。でたらめな区画の並びを組み立てて読み、組み立てる前の並びから直に作った答えと比べる。

use super::{Input, Program, Stage, parse};
use proptest::collection::vec;
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert_eq, prop_oneof, proptest};
use sake_shader::dxbc::assemble;

/// 入力の一つ: 名前・番号・システムの値の種類・レジスタ。
type Entry = (Vec<u8>, u32, u32, u32);

/// 区画の一つ。
#[derive(Clone, Debug)]
enum Part {
    /// 命令 (印が版 5 のものか、版の語、続く語、語に満たない余りのバイト)。
    Code(bool, u32, Vec<u32>, Vec<u8>),
    /// 入力の並び。
    Inputs(Vec<Entry>),
    /// 読まない区画。
    Other([u8; 4], Vec<u8>),
}

/// 段の番号の順の段。
const STAGES: [Stage; 6] = [Stage::Pixel, Stage::Vertex, Stage::Geometry, Stage::Hull, Stage::Domain, Stage::Compute];

fn entry() -> impl Strategy<Value = Entry> {
    (vec(1u8.., 0..9), any::<u32>(), any::<u32>(), any::<u32>())
}

fn part() -> impl Strategy<Value = Part> {
    // 段の番号は無い番号 (6 と 7) も混ぜる。
    let version = (0u32..8, any::<u16>()).prop_map(|(kind, low)| (kind << 16) | u32::from(low));
    prop_oneof![
        3 => (any::<bool>(), version, vec(any::<u32>(), 0..6), vec(any::<u8>(), 0..4)).prop_map(|(five, version, words, rest)| Part::Code(five, version, words, rest)),
        3 => vec(entry(), 0..5).prop_map(Part::Inputs),
        1 => (prop_oneof![Just(*b"OSGN"), Just(*b"RDEF"), Just(*b"STAT")], vec(any::<u8>(), 0..20)).prop_map(|(tag, bytes)| Part::Other(tag, bytes)),
    ]
}

/// 入力の並びの区画。名前は並びの後に置く。
fn listed(entries: &[Entry]) -> Vec<u8> {
    let count = u32::try_from(entries.len()).expect("短い並び");
    let mut at = count.saturating_mul(24).saturating_add(8);
    let (mut bytes, mut names) = ([count, 8].map(u32::to_le_bytes).concat(), Vec::new());
    for (name, index, system, register) in entries {
        bytes.extend([at, *index, *system, 3, *register, 0].map(u32::to_le_bytes).concat());
        at = u32::try_from(name.len()).expect("短い名前").saturating_add(at).saturating_add(1);
        names.extend(name.iter().chain(&[0]));
    }
    bytes.append(&mut names);
    bytes
}

impl Part {
    fn packed(&self) -> ([u8; 4], Vec<u8>) {
        match self {
            Part::Code(five, version, words, rest) => {
                let mut bytes = version.to_le_bytes().to_vec();
                bytes.extend(words.iter().flat_map(|word| word.to_le_bytes()));
                bytes.extend(rest);
                (if *five { *b"SHEX" } else { *b"SHDR" }, bytes)
            }
            Part::Inputs(entries) => (*b"ISGN", listed(entries)),
            Part::Other(tag, bytes) => (*tag, bytes.clone()),
        }
    }
}

/// 組み立てた入れ物。
fn container(parts: &[Part]) -> Vec<u8> {
    let packed: Vec<_> = parts.iter().map(Part::packed).collect();
    let parts: Vec<_> = packed.iter().map(|(tag, bytes)| (*tag, bytes.as_slice())).collect();
    assemble(&parts).expect("小さな入れ物")
}

/// 組み立てる前の並びから作る答え: 最後の命令と、最後の入力の並び。
fn expected(parts: &[Part]) -> Option<Program> {
    let mut found = (None, Vec::new());
    for part in parts {
        match part {
            Part::Code(_, version, words, _) => found.0 = Some((*version, words)),
            Part::Inputs(entries) => found.1.clone_from(entries),
            Part::Other(..) => {}
        }
    }
    let (version, words) = found.0?;
    let [low, _, kind, _] = version.to_le_bytes();
    let inputs = found.1.into_iter().map(|(name, index, system, register)| Input { name, index, system, register: usize::try_from(register).expect("番号") });
    Some(Program {
        stage: *STAGES.get(usize::from(kind))?,
        model: (u32::from(low >> 4), u32::from(low & 15)),
        inputs: inputs.collect(),
        words: core::iter::once(version).chain(words.iter().copied()).collect(),
    })
}

/// 命令の区画が一つだけの 48 バイトの入れ物の、検査和と書いてある大きさ。
fn sealed(sum: [u8; 16], size: u8) -> Vec<u8> {
    let mut bytes = b"DXBC".to_vec();
    bytes.extend(sum);
    bytes.extend([1, 0, 0, 0, size, 0, 0, 0, 1, 0, 0, 0, 36, 0, 0, 0]);
    bytes.extend(b"SHDR");
    bytes.extend([4, 0, 0, 0, 0x50, 0, 1, 0]);
    bytes
}

/// 検査和は合っていても、書いてある大きさが違えば読まない。
#[test]
fn a_container_of_another_size_is_refused() {
    let right = sealed([99, 40, 184, 177, 88, 40, 79, 212, 254, 55, 141, 79, 206, 85, 126, 148], 48);
    assert_eq!(parse(&right).map(|program| program.stage), Some(Stage::Vertex));
    let long = sealed([6, 104, 31, 17, 228, 228, 178, 133, 162, 151, 28, 248, 239, 56, 36, 61], 49);
    assert!(sake_shader::dxbc::intact(&long));
    assert_eq!(parse(&long), None);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 組み立てた入れ物は、最後の命令の区画と最後の入力の並びのとおりに読む。
    #[test]
    fn a_container_reads_back(parts in vec(part(), 0..6)) {
        prop_assert_eq!(parse(&container(&parts)), expected(&parts));
    }

    /// 印・検査和・大きさ・中身のどのバイトが変わっても、途中で切れても読まない。
    #[test]
    fn a_damaged_container_is_refused(parts in vec(part(), 1..5), at in any::<proptest::sample::Index>(), flip in 1u8..) {
        let whole = container(&parts);
        let at = at.index(whole.len());
        let mut damaged = whole.clone();
        damaged[at] ^= flip;
        prop_assert_eq!(parse(&damaged), None);
        prop_assert_eq!(parse(&whole[..at]), None);
    }

    /// 入力の並びの中身がでたらめでも止まらず、読めたときの入力は書いてある数だけある。
    #[test]
    fn a_wild_input_list_is_read_or_refused(count in 0u32..5, body in vec(prop_oneof![3 => 0u8..40, 1 => any::<u8>(), 4 => Just(0)], 0..140)) {
        let mut listed = count.to_le_bytes().to_vec();
        listed.extend(&body);
        let bytes = assemble(&[(*b"SHDR", &[0x50, 0, 1, 0]), (*b"ISGN", &listed)]).expect("小さな入れ物");
        let read = parse(&bytes).map(|program| program.inputs);
        // 並びの k 番目は 8 + 24k から始まり、名前の位置は区画の中 (終わりも含む) を指す。
        let word = |at: usize| listed.get(at..at.saturating_add(4)).and_then(|word| usize::try_from(u32::from_le_bytes(word.try_into().ok()?)).ok());
        let entry = |k: usize| k.saturating_mul(24).saturating_add(8);
        let whole = (0..usize::try_from(count).expect("数")).all(|k| {
            word(entry(k)).is_some_and(|name| name <= listed.len()) && word(entry(k).saturating_add(16)).is_some()
        });
        prop_assert_eq!(read.as_ref().map(Vec::len), whole.then_some(usize::try_from(count).expect("数")));
        for (k, input) in read.into_iter().flatten().enumerate() {
            let rest = &listed[word(entry(k)).expect("読めた並び")..];
            prop_assert_eq!(rest.starts_with(&input.name), true);
            prop_assert_eq!(input.name.contains(&0), false);
            prop_assert_eq!(rest.get(input.name.len()).copied().unwrap_or(0), 0);
        }
    }
}

proptest! {
    /// 実行器が読む段は、頂点・画素・計算だけで、同じ段になる。
    #[test]
    fn the_runner_reads_three_stages(stage in proptest::sample::select(&STAGES[..])) {
        use sake_raster::shading::program::Stage as Read;
        let expected = match stage {
            Stage::Vertex => Some(Read::Vertex),
            Stage::Pixel => Some(Read::Pixel),
            Stage::Compute => Some(Read::Compute),
            Stage::Hull | Stage::Domain | Stage::Geometry => None,
        };
        prop_assert_eq!(stage.runs(), expected);
    }

    #[test]
    fn bytes_without_the_checksum_have_no_signature(bytes in vec(any::<u8>(), 0..200)) {
        prop_assert_eq!(super::signature(&bytes), None);
    }
}
