//! コンピュートシェーダーの語を読む試験。
use super::*;
use crate::shading::program::Layout;
use crate::shading::element::{Class, Element as Viewed};

/// d3dcompiler_47 が `[numthreads(4,1,1)] o[id.x] = id.x * 3 + 1` を cs_5_0 でコンパイルした命令の語 (guest/d3d11compute.c の TRIPLE)。
const TRIPLE: [u32; 30] = [
    0x0005_0050, 0x0000_001e, 0x0100_086a, 0x0400_089c, 0x0011_e000, 0x0000_0000, 0x0000_4444, 0x0200_005f, 0x0002_0012, 0x0200_0068, 0x0000_0001, 0x0400_009b, 0x0000_0004, 0x0000_0001, 0x0000_0001, 0x0800_0023,
    0x0010_0012, 0x0000_0000, 0x0002_000a, 0x0000_4001, 0x0000_0003, 0x0000_4001, 0x0000_0001, 0x0600_00a4, 0x0011_e0f2, 0x0000_0000, 0x0002_0006, 0x0010_0006, 0x0000_0000, 0x0100_003e,
];

/// 口 0 の `bytes` に向けて `code` の組 `at` を進めた、口の語の並びと残った分け持つ記憶。
fn dispatched(code: Recipe, bytes: Vec<u8>, at: [u32; 3]) -> (Vec<u32>, Vec<Window>) {
    let program = Program::new(Rc::new(code), Vec::new());
    let mut bank = Bank { read: Vec::new(), written: vec![Window { slot: 0, bytes, count: 0, element: Viewed::WORD, layout: Layout::Typed(Class::Uint) }], shared: Vec::new() };
    group(&program, at, &mut bank);
    (bank.written[0].bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect(), bank.shared)
}

/// 計算のシェーダーの宣言と、組の糸が順に書く値。
#[test]
fn a_compute_shader_is_read() {
    let code = parse(Stage::Compute, &TRIPLE).unwrap();
    assert_eq!(code.stores(), [0]);
    let (words, _) = dispatched(code, vec![0; 48], [2, 0, 0]);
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

/// d3dcompiler_47 がコンパイルした `g[id.x] = id.x * 3 + 1; GroupMemoryBarrierWithGroupSync(); o[id.x] = g[63 - id.x];` の命令の語 (guest/d3d11shared.c の REVERSED)。
const REVERSED: [u32; 64] = [
    0x0005_0050, 0x0000_0040, 0x0100_086a, 0x0400_009e, 0x0011_e000, 0x0000_0000, 0x0000_0004, 0x0200_005f, 0x0002_4000, 0x0200_005f, 0x0002_0012, 0x0200_0068, 0x0000_0001, 0x0500_00a0, 0x0011_f000, 0x0000_0000,
    0x0000_0004, 0x0000_0040, 0x0400_009b, 0x0000_0040, 0x0000_0001, 0x0000_0001, 0x0800_0023, 0x0010_0012, 0x0000_0000, 0x0002_000a, 0x0000_4001, 0x0000_0003, 0x0000_4001, 0x0000_0001, 0x0800_00a8, 0x0011_f012,
    0x0000_0000, 0x0002_400a, 0x0000_4001, 0x0000_0000, 0x0010_000a, 0x0000_0000, 0x0100_18be, 0x0700_001e, 0x0010_0012, 0x0000_0000, 0x8002_400a, 0x0000_0041, 0x0000_4001, 0x0000_003f, 0x0900_00a7, 0x0010_0012,
    0x0000_0000, 0x0010_000a, 0x0000_0000, 0x0000_4001, 0x0000_0000, 0x0011_f006, 0x0000_0000, 0x0800_00a8, 0x0011_e012, 0x0000_0000, 0x0002_000a, 0x0000_4001, 0x0000_0000, 0x0010_000a, 0x0000_0000, 0x0100_003e,
];

/// 64 個の糸は 4 つのまとまりに分かれる。待ち合わせの後の読みは、後のまとまりが書いた値を見る。
#[test]
fn a_compute_group_waits_at_a_barrier() {
    let (words, shared) = dispatched(parse(Stage::Compute, &REVERSED).unwrap(), vec![0xCC; 260], [0, 0, 0]);
    assert_eq!(words[..64], (0..64).rev().map(|at| at * 3 + 1).collect::<Vec<u32>>());
    assert_eq!((words[64], shared), (0xCCCC_CCCC, Vec::new()));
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
