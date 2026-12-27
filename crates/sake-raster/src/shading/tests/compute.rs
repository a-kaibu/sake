//! コンピュートシェーダーの語を読む試験。
use super::*;

/// d3dcompiler_47 が `[numthreads(4,1,1)] o[id.x] = id.x * 3 + 1` を cs_5_0 でコンパイルした命令の語 (guest/d3d11compute.c の TRIPLE)。
const TRIPLE: [u32; 30] = [
    0x0005_0050, 0x0000_001e, 0x0100_086a, 0x0400_089c, 0x0011_e000, 0x0000_0000, 0x0000_4444, 0x0200_005f, 0x0002_0012, 0x0200_0068, 0x0000_0001, 0x0400_009b, 0x0000_0004, 0x0000_0001, 0x0000_0001, 0x0800_0023,
    0x0010_0012, 0x0000_0000, 0x0002_000a, 0x0000_4001, 0x0000_0003, 0x0000_4001, 0x0000_0001, 0x0600_00a4, 0x0011_e0f2, 0x0000_0000, 0x0002_0006, 0x0010_0006, 0x0000_0000, 0x0100_003e,
];

/// 計算のシェーダーの宣言と、組の糸が順に書く値。
#[test]
fn a_compute_shader_is_read() {
    let code = parse(Stage::Compute, &TRIPLE).unwrap();
    assert_eq!(code.stores(), [0]);
    let program = Program::new(Rc::new(code), Vec::new());
    let mut bank = Bank { read: Vec::new(), written: vec![Window { slot: 0, bytes: vec![0; 48], count: 0 }] };
    group(&program, [2, 0, 0], &mut bank);
    let words: Vec<u32> = bank.written[0].bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    assert_eq!(words, [0, 0, 0, 0, 0, 0, 0, 0, 25, 28, 31, 34]);
    // 版は 5.0、組の糸の数は 1 から 1024 個。
    let mut version = TRIPLE;
    version[0] = 0x40;
    let mut none = TRIPLE;
    none[12] = 0;
    let mut many = TRIPLE;
    (many[12], many[13]) = (64, 64);
    assert!([version, none, many].iter().all(|words| parse(Stage::Compute, words).is_none()));
}

proptest! {
    /// 数えを使う口は、追記と取り出しの命令の口の順。
    #[test]
    fn counting_slots_follow_the_instructions(slots in proptest::collection::vec((any::<u32>(), any::<bool>()), 0..4)) {
        let mut code = parse(Stage::Compute, &TRIPLE).unwrap();
        let to = Write { place: Some(Place::Temp(0)), moved: None, mask: [true; PARTS], saturate: false };
        code.steps = slots.iter().map(|(slot, taking)| Step::Count(to, *slot, *taking)).collect();
        prop_assert_eq!(code.counting(), slots.iter().map(|(slot, _)| *slot).collect::<Vec<_>>());
    }
}
