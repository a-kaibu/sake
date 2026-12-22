//! 64 ビットの x86 のブロック: 持ち上げ・簡約・重複ロードの削減が、参照実行器 (sake-x64) と止まり方・状態・メモリまで
//! 一致し、簡約の前後が全ての入口の状態で同値である。

use sake_cpu::exec::BlockLimit;
use sake_harness::wide::{CODE, Case};
use sake_harness::{Flat, Rng};
use sake_ssa::ir::Stop;
use sake_ssa::lift::Reach;
use sake_ssa::x64::Block;
use sake_ssa::x64::lift::{lift, reach};
use sake_x64::Cpu;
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
                Binary::Float(..) | Binary::Resize(_) | Binary::Convert(_) => {}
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
    ];
    let missing: Vec<&str> = kinds.into_iter().chain(vectors).filter(|kind| !seen.contains(*kind)).collect();
    assert!(missing.is_empty(), "生成が届かない命令: {missing:?}");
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
