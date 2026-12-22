//! 64 ビットの x86 のブロック: 持ち上げ・簡約・重複ロードの削減が、参照実行器 (sake-x64) と止まり方・状態・メモリまで
//! 一致し、簡約の前後が全ての入口の状態で同値である。

use sake_cpu::exec::BlockLimit;
use sake_cpu::ieee::Size;
use sake_cpu::sse::Mxcsr;
use sake_harness::wide::{CODE, Case, Guest, plain};
use sake_harness::x64::STEADY;
use sake_harness::{Flat, Rng};
use sake_ssa::eval::wide::eval_watched;
use sake_ssa::ir::Stop;
use sake_ssa::lift::Reach;
use sake_ssa::x64::Block;
use sake_ssa::x64::lift::{lift, reach};
use sake_x64::{Cpu, Reg, XmmReg};
use sake_x64::exec::fetch_decode;
use sake_x64::inst::sse::{Binary, Sse};
use sake_x64::inst::Op;

use super::harness::{kind, length};
use super::wide::{random_blocks_simplify, sweep};

/// 番地 `start` からの、多くて `limit` 個の命令のブロック。
fn block(ram: &mut Flat, start: u64, limit: BlockLimit) -> Block {
    lift(ram, start, None, limit)
}

/// 先頭から続く `count` 個までの命令 (解読できない所で終わる)。
fn instructions(case: &Case<Cpu>, count: usize) -> Vec<Op> {
    let mut ram = case.ram.clone();
    core::iter::successors(fetch_decode(&mut ram.clone(), CODE).ok().map(|inst| (CODE, inst)), |(rip, inst)| {
        let next = rip.wrapping_add(u64::from(inst.len));
        fetch_decode(&mut ram, next).ok().map(|inst| (next, inst))
    })
    .map(|(_, inst)| inst.op)
    .take(count)
    .collect()
}

/// 命令の種類。SSE は、その中の種類と、二つの XMM の演算の種類も。
fn names(op: &Op) -> Vec<String> {
    let mut names = vec![kind(op)];
    if let Op::Sse(op) = op {
        names.push(format!("Sse.{}", kind(op)));
        if let Sse::Binary { op, .. } = op {
            names.push(format!("Binary.{}", kind(op)));
            match op {
                Binary::Int(op, lane) => names.push(format!("{op:?}.{lane:?}")),
                Binary::Mix(op) => names.push(format!("{op:?}")),
                Binary::Shift(op, lane) => names.push(format!("{op:?}.{lane:?}")),
                Binary::Shuffle(op, _) => names.push(format!("{op:?}")),
                Binary::Bits(op) => names.push(format!("{op:?}")),
                Binary::Float(op, lanes) => names.push(format!("{}.{lanes:?}", kind(op))),
                Binary::Resize(from) => names.push(format!("Resize.{from:?}")),
                Binary::Convert(kind) => names.push(format!("{kind:?}")),
            }
        }
    }
    names
}

/// 無作為な命令の列を持ち上げたブロックと、それを簡約・重複ロードの削減をしたブロックは、参照実行器と同じに動く。
#[test]
fn x64_blocks_and_their_rewrites_match_the_reference() {
    let mut seen = std::collections::BTreeSet::new();
    let tally = sweep(block, 0..6000, |seed| length(seed, 16), |case, steps| seen.extend(instructions(case, steps).iter().flat_map(names)));
    let [lifted, kept, completed, left, rewritten, branches] = tally;
    assert!(completed > 20_000 && left > 200 && rewritten > 20 && branches > 200, "偏っている: {tally:?}");
    assert!(kept.wrapping_mul(3) < lifted.wrapping_mul(2), "値 {lifted} 個が {kept} 個にしか減らない");
    let kinds = [
        "Alu", "Test", "Mov", "MovExtend", "Lea", "Xchg", "Unary", "MulDiv", "Imul", "Shift", "DoubleShift", "Bit", "BitScan", "Bswap", "Xadd", "Cmpxchg", "Setcc", "Cmov", "Push", "Pop", "Leave",
        "Lahf", "Sahf", "Flag", "Extend", "SignSplit", "Xlat", "Nop", "Jmp", "Jcc", "Call", "Ret", "Loop",
    ];
    let vectors = [
        "Sse.Move", "Sse.MoveScalar", "Sse.MoveHalf", "Sse.MoveQuad", "Sse.FromInt", "Sse.ToInt", "Sse.Shift", "Sse.ShiftBytes", "Sse.MoveMask", "Sse.ExtractWord", "Sse.InsertWord", "Sse.StoreControl",
        "Sse.Flush", "Sse.Fence", "And", "AndNot", "Or", "Xor", "Add.B", "Add.W", "Add.D", "Add.Q", "Sub.B", "Sub.W", "Sub.D", "Sub.Q", "AddSigned.B", "AddSigned.W", "AddUnsigned.B", "AddUnsigned.W",
        "SubSigned.B", "SubSigned.W", "SubUnsigned.B", "SubUnsigned.W", "Equal.B", "Equal.W", "Equal.D", "Greater.B", "Greater.W", "Greater.D", "MulLow.W", "MulHigh.W", "MulHighUnsigned.W", "Average.B",
        "Average.W", "MinUnsigned.B", "MaxUnsigned.B", "MinSigned.W", "MaxSigned.W", "UnpackLow(B)", "UnpackLow(W)", "UnpackLow(D)", "UnpackLow(Q)", "UnpackHigh(B)", "UnpackHigh(W)", "UnpackHigh(D)",
        "UnpackHigh(Q)", "PackSigned(W)", "PackSigned(D)", "PackUnsigned", "MulWide", "MulAdd", "SumAbsDiff", "Left.W", "Left.D", "Left.Q", "Right.W", "Right.D", "Right.Q", "Arithmetic.W", "Arithmetic.D",
        "Singles", "Doubles", "Dwords", "LowWords", "HighWords",
        "Add.Ps", "Add.Pd", "Add.Ss", "Add.Sd", "Sub.Ps", "Sub.Pd", "Sub.Ss", "Sub.Sd", "Mul.Ps", "Mul.Pd", "Mul.Ss", "Mul.Sd", "Div.Ps", "Div.Pd", "Div.Ss", "Div.Sd", "Sqrt.Ps", "Sqrt.Pd", "Sqrt.Ss", "Sqrt.Sd",
        "Min.Ps", "Min.Pd", "Min.Ss", "Min.Sd", "Max.Ps", "Max.Pd", "Max.Ss", "Max.Sd", "Compare.Ps", "Compare.Pd", "Compare.Ss", "Compare.Sd", "Resize.Single", "Resize.Double", "Packed(Single)",
        "Packed(Double)", "IntsToSingles", "IntsToDoubles", "SinglesToInts(true)", "SinglesToInts(false)", "DoublesToInts(true)", "DoublesToInts(false)", "Sse.CompareFlags", "Sse.ConvertFromInt",
        "Sse.ConvertToInt",
    ];
    let missing: Vec<&str> = kinds.into_iter().chain(vectors).filter(|kind| !seen.contains(*kind)).collect();
    assert!(missing.is_empty(), "生成が届かない命令: {missing:?}");
}

/// 浮動小数点の計算・比較・変換の命令 (xmm0 か eax へ、xmm1 か ecx から) を全て、一つずつのブロックにする。
fn float_blocks() -> Vec<(Flat, Block)> {
    let numbers = [0x51, 0x58, 0x59, 0x5A, 0x5B, 0x5C, 0x5D, 0x5E, 0x5F, 0x2A, 0x2C, 0x2D, 0x2E, 0x2F, 0xE6].map(|number| (number, 0)).into_iter().chain((0..8).map(|predicate| (0xC2, predicate)));
    let mut blocks = Vec::new();
    for (number, predicate) in numbers {
        for prefix in [None, Some(0x66), Some(0xF3), Some(0xF2)] {
            for rex in [0x40, 0x48] {
                let code: Vec<u8> = prefix.into_iter().chain([rex, 0x0F, number, 0xC1, predicate]).collect();
                let mut ram = Flat { base: CODE, read_only: u64::MAX, bytes: vec![0; 0x20] };
                ram.bytes[..code.len()].copy_from_slice(&code);
                let block = lift(&mut ram, CODE, None, BlockLimit::ONE);
                if block.steps.len() == 1 && Cpu::new(CODE).declines(&mut ram) {
                    blocks.push((ram, block));
                }
            }
        }
    }
    assert!(blocks.len() > 100, "{}", blocks.len());
    blocks
}

/// 命令一つのブロックを動かす。参照実行器と違えば失敗し、命令がブロックの中で終わったかを返す。
fn stays((ram, block): &(Flat, Block), cpu: &Cpu) -> bool {
    let got = eval_watched(block, cpu, &mut ram.clone(), |_| false).unwrap();
    let mut expected = *cpu;
    let completed = !got.left && expected.step(&mut ram.clone());
    assert!(got.cpu == expected, "{:x?} 入口 {}\n参照 {}\nブロック {}", &ram.bytes[..8], cpu.shown(), expected.shown(), got.cpu.shown());
    completed
}

/// 普通の大きさの値の計算・比較・変換は、MXCSR が計算してよい形なら、参照実行器へ戻らずにブロックの中で終わる。
#[test]
fn ordinary_x64_floats_stay_in_the_block() {
    let mut rng = Rng::new(0xF10A7);
    for block in &float_blocks() {
        // 命令の読む欄の大きさの値なら、いつも終わる。
        let size = [Size::Single, Size::Double].into_iter().find(|size| {
            (0..50).all(|_| {
                let mut cpu = Cpu::new(CODE);
                for reg in XmmReg::ALL {
                    cpu.set_xmm(reg, plain(&mut rng, *size));
                }
                cpu.set_reg(Reg::Rcx, rng.next());
                cpu.mxcsr = Mxcsr::from_bits(STEADY);
                stays(block, &cpu)
            })
        });
        assert!(size.is_some(), "{:x?} が戻る", &block.0.bytes[..8]);
    }
}

/// 境界の値どうしの計算・比較・変換は、ブロックの中で終わるなら、値も MXCSR の印も参照実行器と同じ。最小の正規化数へ切り上がる積・
/// 商・変換と、下に溢れて 0 になるもの、整数の範囲の端を含む。
#[test]
fn x64_floats_match_the_reference_at_the_edges() {
    // 1 のすぐ下、1 のすぐ上、最小の正規化数、その二倍、最大の非正規化数、最大の正規化数、単精度の最小の正規化数へ切り上がる値、整数の範囲の端。
    let doubles = [
        0, 1 << 63, 0x3FEF_FFFF_FFFF_FFFF, 0x3FF0_0000_0000_0000, 0x3FF0_0000_0000_0001, 0x0010_0000_0000_0000, 0x0010_0000_0000_0001, 0x0020_0000_0000_0000, 0x000F_FFFF_FFFF_FFFF, 1, 0x7FEF_FFFF_FFFF_FFFF,
        0x380F_FFFF_FFFF_FFFF, 0x380F_FFFF_C000_0000, 0x3810_0000_0000_0000, 0x47EF_FFFF_E000_0000, 0x47EF_FFFF_F000_0000, 0x3690_0000_0000_0000, 0x41DF_FFFF_FFC0_0000, 0x41DF_FFFF_FFE0_0000,
        0x41E0_0000_0000_0000, 0xC1E0_0000_0000_0000, 0xC1E0_0000_0010_0000, 0xC1E0_0000_0020_0000, 0x43DF_FFFF_FFFF_FFFF, 0x43E0_0000_0000_0000, 0xC3E0_0000_0000_0000, 0xC3E0_0000_0000_0001,
        0x7FF0_0000_0000_0000, 0xFFF0_0000_0000_0000, 0x7FF8_0000_0000_0000, 0x7FF0_0000_0000_0001, 0x4000_0000_0000_0000,
    ];
    let singles: [u32; 24] = [
        0, 1 << 31, 0x3F7F_FFFF, 0x3F80_0000, 0x3F80_0001, 0x0080_0000, 0x0080_0001, 0x0100_0000, 0x007F_FFFF, 1, 0x7F7F_FFFF, 0x4EFF_FFFF, 0x4F00_0000, 0xCF00_0000, 0xCF00_0001, 0x5EFF_FFFF, 0x5F00_0000,
        0xDF00_0000, 0xDF00_0001, 0x7F80_0000, 0xFF80_0000, 0x7FC0_0000, 0x7F80_0001, 0x4000_0000,
    ];
    let doubles = doubles.map(|bits: u64| u128::from(bits) << 64 | u128::from(bits));
    let singles = singles.map(|bits| (0..4).fold(0, |value, _| value << 32 | u128::from(bits)));
    let mut inside = 0;
    for block in &float_blocks() {
        for values in [doubles.as_slice(), &singles] {
            for a in values {
                for b in values {
                    let mut cpu = Cpu::new(CODE);
                    cpu.set_xmm(XmmReg::ALL[0], *a);
                    cpu.set_xmm(XmmReg::ALL[1], *b);
                    cpu.set_reg(Reg::Rcx, u64::from_le_bytes(core::array::from_fn(|at| b.to_le_bytes()[at])));
                    cpu.mxcsr = Mxcsr::from_bits(STEADY);
                    inside += usize::from(stays(block, &cpu));
                }
            }
        }
    }
    assert!(inside > 50_000, "{inside}");
}

/// 無作為な命令の列のブロックで、簡約の前後は全ての入口の状態で同値である。
#[test]
fn simplify_is_equivalent_on_x64_blocks() {
    random_blocks_simplify(block);
}

/// 命令の種類だけで決めた区切りは、持ち上げが実際に終わる所と同じ。
#[test]
fn the_x64_reach_is_where_the_lifter_ends() {
    let mut rng = Rng::new(0x64);
    let (mut inside, mut last, mut before) = (0, 0, 0);
    // 正準な番地の端に置いた分岐は、直接の分岐先が正準でないことがある。
    for start in [CODE, 0x7FFF_FFFF_F000] {
        for _ in 0..200_000 {
            let mut ram = Flat { base: start, read_only: u64::MAX, bytes: (0..32).map(|_| rng.byte()).collect() };
            if rng.chance() {
                ram.bytes[0] = 0x0F;
            }
            let Ok(inst) = fetch_decode(&mut ram, start) else { continue };
            let block = lift(&mut ram, start, None, BlockLimit::ONE);
            let expected = match reach(inst.op) {
                Reach::Inside => (1, Stop::Limit),
                Reach::Last => (1, Stop::Branch),
                Reach::Before(stop) => (0, stop),
            };
            assert_eq!((block.steps.len(), block.stop), expected, "{inst:?}");
            *match reach(inst.op) {
                Reach::Inside => &mut inside,
                Reach::Last => &mut last,
                Reach::Before(_) => &mut before,
            } += 1;
        }
    }
    assert!(inside > 50_000 && last > 10_000 && before > 10_000, "偏っている: {inside} {last} {before}");
}
