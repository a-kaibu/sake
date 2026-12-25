//! SSE のパックの浮動小数点の計算 (ADDPS・SUBPD・MULPS・DIVPD・SQRTPS・MINPS・MAXPD …) の差分試験: 最適化の段は
//! v128 (f32x4・f64x2) で計算し、どれかの欄が例外のフラグを変えうるなら命令の前の状態で参照実行器へ抜ける。
//! 結果は v128 の写しにだけ置き、半分の局所変数へは使う前と周の終わりに戻す。どの道でも止まり方・命令の数・
//! XMM・MXCSR・メモリが参照実行器と等しいことを確かめる。

use proptest::prelude::*;

use sake_cpu::Reg;

use super::harness::{CODE, DATA, Jit, Ram};

/// パックの演算の二つ目のバイト (0F の後)。
const OPS: [u8; 7] = [0x58, 0x5C, 0x59, 0x5E, 0x51, 0x5D, 0x5F];

/// 16 バイトに揃ったデータの置き場 (EBX が指す)。
const SLOT: u32 = DATA + 0x100;

/// 単精度の特別な値 (正規化数・±0・非正規化数・無限大・NaN・溢れる・下に溢れる値)。
const SINGLES: [f32; 12] = [1.5, -2.25, 0.0, -0.0, f32::MIN_POSITIVE / 4.0, f32::INFINITY, f32::NEG_INFINITY, f32::NAN, f32::MAX, f32::MIN_POSITIVE, 3.0, 1.0e-20];
/// 倍精度の特別な値。
const DOUBLES: [f64; 12] = [1.5, -2.25, 0.0, -0.0, f64::MIN_POSITIVE / 4.0, f64::INFINITY, f64::NEG_INFINITY, f64::NAN, f64::MAX, f64::MIN_POSITIVE, 3.0, 1.0e-300];

/// 速い経路 (PE が立った既定)、PE の無い既定 (初めの不正確な計算で抜ける)、0 への丸め、FTZ と DAZ。
const MXCSRS: [u32; 4] = [0x1FA0, 0x1F80, 0x7FA0, 0x9FE0];

/// パックの計算 `op` (`double` なら PD) の命令: 二つ目は XMM1 (`form` 0)、XMM0 自身 (1)、[EBX] (2)。
///
/// # 契約
/// - 後: 接頭辞 (PD は 66)、0F、`op`、ModRM のバイト列
fn instruction(op: u8, double: bool, form: u8) -> Vec<u8> {
    let modrm = match form {
        0 => 0xC1,
        1 => 0xC0,
        _ => 0x03,
    };
    let mut bytes = if double { vec![0x66] } else { Vec::new() };
    bytes.extend([0x0F, op, modrm]);
    bytes
}

/// 16 バイトの値を四つの単精度か二つの倍精度の値 (`values` から `pick` の順に選ぶ) で作る。
///
/// # 契約
/// - 後: 欄ごとに選んだ値のビットを並べた 128 ビットの値
fn vector(double: bool, pick: [usize; 4]) -> u128 {
    if double {
        let lane = |at: usize| DOUBLES[pick[at].checked_rem(DOUBLES.len()).unwrap()].to_bits();
        doubles([lane(0), lane(1)])
    } else {
        singles(pick.map(|at| SINGLES[at.checked_rem(SINGLES.len()).unwrap()].to_bits()))
    }
}

/// 四つの 32 ビットの欄 `lanes` (先頭が下位) を並べた 128 ビットの値。
///
/// # 契約
/// - 後: 欄 i のビットが 32*i ビット目から並ぶ
fn singles(lanes: [u32; 4]) -> u128 {
    let mut bytes = [0u8; 16];
    for (chunk, lane) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(lanes) {
        *chunk = lane.to_le_bytes();
    }
    u128::from_le_bytes(bytes)
}

/// 二つの 64 ビットの欄 `lanes` (先頭が下位) を並べた 128 ビットの値。
///
/// # 契約
/// - 後: 欄 i のビットが 64*i ビット目から並ぶ
fn doubles(lanes: [u64; 2]) -> u128 {
    u128::from(lanes[0]) | (u128::from(lanes[1]) << 64)
}

/// 16 バイトの値を四つの単精度か二つの倍精度 (`values` の初めの二つを倍精度へ広げた値) で作る。
///
/// # 契約
/// - 後: 欄ごとに値のビットを並べた 128 ビットの値
fn filled(double: bool, values: [f32; 4]) -> u128 {
    if double {
        doubles([f64::from(values[0]).to_bits(), f64::from(values[1]).to_bits()])
    } else {
        singles(values.map(f32::to_bits))
    }
}

/// `code` を CODE に、`data` を [`SLOT`] に置き、`start` から `budget` 命令を参照実行器と最適化の段 (二度目は上げた
/// ブロック) で走らせて全てが等しいことを確かめ、統括を返す。
///
/// # 契約
/// - 後: 二度とも参照実行器と止まり方・CPU・メモリが等しい (違えば落ちる)
fn matches(code: &[u8], data: u128, start: sake_cpu::Cpu, budget: u64) -> Jit {
    let mut ram = Ram::new(false);
    ram.bytes[..code.len()].copy_from_slice(code);
    let at = usize::try_from(SLOT - CODE).unwrap();
    ram.bytes[at..at.checked_add(16).unwrap()].copy_from_slice(&data.to_le_bytes());
    super::tier::ram_matches(&ram, start, budget)
}

/// 入口の CPU: XMM0・XMM1・XMM2 と MXCSR、EBX は揃った置き場。
///
/// # 契約
/// - 後: 指定の XMM と MXCSR の CPU
pub(super) fn start(xmm: impl IntoIterator<Item = u128>, mxcsr: u32) -> sake_cpu::Cpu {
    let mut cpu = sake_cpu::Cpu::new(CODE);
    cpu.set_reg(Reg::Esp, DATA + 0x1000);
    cpu.set_reg(Reg::Ebx, SLOT);
    for (index, value) in (0u8..).zip(xmm) {
        cpu.sse.set_xmm(index, value);
    }
    cpu.sse.set_mxcsr(mxcsr).unwrap();
    cpu
}

/// 一つのパックの計算と先頭への分岐の周を、全ての演算・大きさ・オペランドの形・MXCSR と、特別な値の欄の組で
/// 最適化の段で何周も走らせても参照実行器と等しい。正規化数だけで PE の立った既定の MXCSR なら抜けずに回る。
#[test]
fn packed_sse_runs_the_same_as_the_reference_in_the_optimizing_tier() {
    let mut fast_steps = 0u64;
    for op in OPS {
        for double in [false, true] {
            for form in 0u8..3 {
                let mut code = instruction(op, double, form);
                let back = u8::try_from(code.len().checked_add(2).unwrap()).unwrap().wrapping_neg();
                code.extend([0xEB, back]);
                for (round, mxcsr) in (0usize..).zip(MXCSRS) {
                    for first in 0..SINGLES.len() {
                        let a = vector(double, [first, first + 1 + round, first + 5, first + 7]);
                        let b = vector(double, [first + 3, first, first + 2 + round, first + 11]);
                        matches(&code, b, start([a, b, 0], mxcsr), 24);
                    }
                }
                // 何周しても正規化数のままの値: 速い経路で回り続ける (参照実行器へ抜けない)。
                let (ones, steps) = (filled(double, [1.0; 4]), filled(double, [1.0, 0.5, 2.0, 0.25]));
                let translator = matches(&code, steps, start([ones, steps, 0], 0x1FA0), 40);
                let stats = translator.stats();
                assert!(stats.interpreted <= 2, "{code:02x?}: 参照実行器が {} 命令", stats.interpreted);
                fast_steps = fast_steps.wrapping_add(stats.optimized_steps);
            }
        }
    }
    assert!(fast_steps > 1500, "最適化の段が実行したパックの命令が {fast_steps} 個");
}

/// パックの計算を続ける式 (`divps xmm0, xmm1; addps xmm0, xmm1; addps xmm0, xmm2; movaps xmm3, xmm0; addss xmm3, xmm1;
/// movups [ebx], xmm0; mulps xmm2, xmm1; jmp 先頭`) は、写しにだけある結果を、スカラーの計算・レジスタの移動・広い書き込み
/// の前と周の終わりに半分へ戻し、途中の番人で抜けても写しから記憶へ書く。XMM1 を 0.5 にすると XMM2 は周ごとに半分になり、
/// やがて非正規化数になって途中 (XMM0 の二つの計算の結果が写しにだけある所) で抜ける。XMM0 は周ごとに倍より大きくなり、
/// 大きな値から始めると溢れて抜ける。
#[test]
fn packed_chains_keep_the_vectors_and_the_halves_in_step() {
    let code = [
        0x0F, 0x5E, 0xC1, // divps xmm0, xmm1
        0x0F, 0x58, 0xC1, // addps xmm0, xmm1
        0x0F, 0x58, 0xC2, // addps xmm0, xmm2
        0x0F, 0x28, 0xD8, // movaps xmm3, xmm0
        0xF3, 0x0F, 0x58, 0xD9, // addss xmm3, xmm1
        0x0F, 0x11, 0x03, // movups [ebx], xmm0
        0x0F, 0x59, 0xD1, // mulps xmm2, xmm1
        0xEB, 0xE8, // jmp 先頭
    ];
    let half = filled(false, [0.5; 4]);
    for (scale, budget) in [(1.0f32, 60u64), (1.0e-30, 400), (3.0e30, 400)] {
        let lanes = |value: f32| singles([value, value * 2.0, value * 3.0, value * 4.0].map(f32::to_bits));
        for mxcsr in [0x1FA0, 0x1F80] {
            matches(&code, 0, start([lanes(scale), half, lanes(scale * 0.25)], mxcsr), budget);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

    /// 無作為な欄のビット (多くは正規化数の近く) と演算・大きさ・形・MXCSR で、パックの計算の周が参照実行器と等しい。
    #[test]
    fn packed_lanes_match_the_reference(lanes in any::<[u32; 8]>(), near in any::<bool>(), op in 0usize..7, double in any::<bool>(), form in 0u8..3, mxcsr in 0usize..4) {
        // near なら指数を正規化数の中ほどに寄せる (速い経路を多く通る)。
        let shape = |bits: u32| if near { (bits & 0x807F_FFFF) | 0x3F00_0000 } else { bits };
        let (low, high) = lanes.split_at(4);
        let value = |half: &[u32]| singles(<[u32; 4]>::try_from(half).unwrap().map(shape));
        let mut code = instruction(OPS[op], double, form);
        let back = u8::try_from(code.len().checked_add(2).unwrap()).unwrap().wrapping_neg();
        code.extend([0xEB, back]);
        let (a, b) = (value(low), value(high));
        matches(&code, b, start([a, b, 0], MXCSRS[mxcsr]), 16);
    }
}

/// `code` (と ret) を持ち上げて簡約したブロック。
fn lifted(code: &[u8]) -> sake_ssa::ir::Block {
    use sake_cpu::exec::Bus;
    let mut ram = sake_harness::Ram::new(true);
    ram.store(CODE, &[code, &[0xC3]].concat()).unwrap();
    sake_ssa::simplify::simplify(&sake_ssa::lift::lift(&mut ram, CODE, None, sake_cpu::exec::BlockLimit::MAX))
}

/// ブロック `block` を最適化の段で訳した module の命令の名前ごとの数。
fn operators(block: &sake_ssa::ir::Block) -> std::collections::BTreeMap<String, u32> {
    let head = sake_wasm::head::Head::new(sake_wasm::head::Imports::Memory);
    let wasm = sake_wasm::tier::module(&head, block).unwrap();
    let mut counts = std::collections::BTreeMap::new();
    for payload in wasmparser::Parser::new(0).parse_all(&wasm) {
        let wasmparser::Payload::CodeSectionEntry(entry) = payload.unwrap() else { continue };
        for op in entry.get_operators_reader().unwrap() {
            let name = format!("{:?}", op.unwrap());
            let name = name.split([' ', '{', '(']).next().unwrap().to_owned();
            let count = counts.entry(name).or_insert(0u32);
            *count = count.checked_add(1).unwrap();
        }
    }
    counts
}

/// XMM と受け渡しの領域を丸ごと読み書きする形は、欄に分けずに v128・i64 で読み書きする: ADDPS の二つ目が XMM なら
/// その XMM の v128、メモリなら受け渡しの領域の v128 (欄を組み立てない)、MOVSD xmm, m64 は受け渡しの領域の 8 バイト、
/// MOVAPS xmm, xmm は半分の i64 を写す (32 ビットの欄から組み立てない)。
#[test]
fn whole_xmm_moves_are_not_split_into_lanes() {
    let lanes = ["I32x4ReplaceLane", "I32x4Splat", "I64ExtendI32U", "I64Shl", "I64Or"];
    // addps xmm0, xmm1; addps xmm0, [ebx]; movsd xmm0, [ebx]; movaps xmm0, xmm1
    for code in [&[0x0F, 0x58, 0xC1][..], &[0x0F, 0x58, 0x03], &[0xF2, 0x0F, 0x10, 0x03], &[0x0F, 0x28, 0xC1]] {
        let counts = operators(&lifted(code));
        for name in lanes {
            assert!(!counts.contains_key(name), "{code:02X?}: {name} {counts:?}");
        }
    }
    // 二つ目の値の欄の読み出しが欄 0・1 を入れ替えて読む (XMM1 の欄・受け渡しの領域の欄の順でない) パックの計算は、
    // v128 を直に読まずに欄から組み立てる。
    let swapped = |lane: &mut u8| {
        if *lane < 2 {
            *lane ^= 1;
        }
    };
    for code in [&[0x0F, 0x58, 0xC1][..], &[0x0F, 0x58, 0x03]] {
        let mut block = lifted(code);
        let packed = block.effects.iter().position(|effect| matches!(effect, sake_ssa::ir::Effect::Float(sake_ssa::ir::Float::Packed { .. }))).unwrap();
        for effect in &mut block.effects[packed.checked_sub(4).unwrap()..packed] {
            let (sake_ssa::ir::Effect::LoadLane { lane, .. } | sake_ssa::ir::Effect::XmmLoad { lane, .. }) = effect else { panic!("{code:02X?}: 欄の読み出しでない {effect:?}") };
            swapped(lane);
        }
        assert!(block.well_formed());
        let counts = operators(&block);
        assert!(counts.contains_key("I32x4ReplaceLane"), "{code:02X?}: {counts:?}");
    }
}
