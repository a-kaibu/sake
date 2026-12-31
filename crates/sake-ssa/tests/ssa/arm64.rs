//! Arm64 のブロック: 持ち上げ・簡約・重複ロードの削減が、参照実行器 (sake-arm64) と止まり方・状態・メモリまで一致し、簡約の
//! 前後が全ての入口の状態で同値である。

use proptest::prelude::*;
use sake_ordered::BTreeSet;

use sake_arm64::exec::{fetch_decode, step};
use sake_arm64::inst::Inst;
use sake_arm64::fp::{Control, Status};
use sake_arm64::{Cpu, Gpr, Index, Nzcv, Reservation, Size, Span, Vreg};
use sake_cpu::exec::BlockLimit;
use sake_harness::wide::{CODE, Case, DATA, READ_ONLY};
use sake_harness::{Flat, Rng};
use sake_ssa::Rounding;
use sake_ssa::arm64::lift::{lift, outline, reach};
use sake_ssa::arm64::{Block, Input, with_values};
use sake_ssa::dedupe::dedupe_loads;
use sake_ssa::eval::wide::eval_watched;
use sake_ssa::ir::Stop;
use sake_ssa::ir::vector::Datum;
use sake_ssa::isa::Entry;
use sake_ssa::lift::Reach;
use sake_ssa::simplify::simplify;

use super::harness::length;
use super::wide::{outlines_agree, random_blocks_simplify, sweep};

/// 番地 `start` からの、多くて `limit` 個の命令のブロック。
pub(super) fn block(ram: &mut Flat, start: u64, limit: BlockLimit) -> Block {
    lift(ram, start, None, limit, Rounding::Rounded)
}

/// 命令の種類の名前 (群の名前と、その中の種類の名前)。
pub(super) fn kind(inst: Inst) -> String {
    let text = format!("{inst:?}");
    text.split([' ', '{', '}', ')', ',']).next().unwrap_or_default().to_owned()
}

/// 先頭から `count` 個までの命令。
fn instructions(case: &Case<Cpu>, count: usize) -> Vec<Inst> {
    let mut ram = case.ram.clone();
    (CODE..).step_by(4).take(count).map(|pc| fetch_decode(&mut ram, pc).unwrap()).collect()
}

/// 無作為な命令の列を持ち上げたブロックと、それを簡約・重複ロードの削減をしたブロックは、参照実行器と同じに動く。
#[test]
fn arm64_blocks_and_their_rewrites_match_the_reference() {
    let mut seen = BTreeSet::new();
    let tally = sweep(block, 0..6000, |seed| length(seed, 16), |case, steps| seen.extend(instructions(case, steps).into_iter().map(kind)));
    let [lifted, kept, completed, left, rewritten, branches] = tally;
    assert!(completed > 20_000 && left > 200 && rewritten > 20 && branches > 200, "偏っている: {tally:?}");
    assert!(kept.wrapping_mul(10) < lifted.wrapping_mul(8), "値 {lifted} 個が {kept} 個にしか減らない");
    let kinds = [
        "Data(Address", "Data(AddSub", "Data(AddSubCarry", "Data(Logic", "Data(MoveWide", "Data(Bitfield", "Data(Extract", "Data(ShiftBy", "Data(Divide", "Data(Unary", "Data(MultiplyAdd",
        "Data(MultiplyAddLong", "Data(MultiplyHigh", "Data(Select", "Data(Compare", "Data(Crc", "Branch(Always", "Branch(If", "Branch(Compare", "Branch(Test", "Branch(Register", "Memory(Load", "Memory(Store",
        "Memory(LoadPair", "Memory(StorePair", "Memory(LoadAcquire", "Memory(StoreRelease", "Memory(LoadExclusive", "Memory(LoadExclusivePair", "Memory(StoreExclusive", "Memory(StoreExclusivePair",
        "Memory(Atomic", "Memory(CompareSwap", "Memory(CompareSwapPair", "System(Hint(Nop", "System(Barrier(Memory", "System(ClearExclusive", "System(Read", "System(Write", "System(DataCache", "System(ZeroBlock",
        "Vector(Logic", "Vector(Lanes", "Vector(Pairs", "Vector(Across", "Vector(AcrossLong", "Vector(PairsLong", "Vector(Unary", "Vector(Shift", "Vector(Narrow", "Vector(NarrowHigh", "Vector(Widen",
        "Vector(Long", "Vector(Wide", "Arrange(Reverse", "Arrange(Permute", "Arrange(Extract", "Arrange(Table", "Arrange(Duplicate", "Arrange(FromGpr", "Arrange(InsertGpr", "Arrange(InsertLane",
        "Arrange(ToGpr", "Arrange(Immediate", "Arrange(LogicImmediate", "VectorMemory(Load", "VectorMemory(Store", "VectorMemory(LoadPair", "VectorMemory(StorePair", "VectorMemory(LoadStructure",
        "VectorMemory(StoreStructure", "Float(Unary", "Float(Select", "Float(Lanes", "Float(Pairs", "Float(Across", "Float(Fused", "Float(Convert", "Float(Compare", "Float(ConditionalCompare",
        "Float(ToGpr", "Float(FromGpr",
    ];
    // 不正確の印が立っていないという仮定が当たっても外れても、同じに動く。
    sweep(|ram, start, limit| lift(ram, start, None, limit, Rounding::Exact), 0..2000, |seed| length(seed, 16), |_, _| {});
    // レジスタを一つ持つ命令の名前は、その番号まで続く。
    let missing: Vec<&str> = kinds.into_iter().filter(|kind| !seen.iter().any(|name: &String| name.strip_prefix(kind).is_some_and(|rest| rest.is_empty() || rest.starts_with('(')))).collect();
    assert!(missing.is_empty(), "生成が届かない命令: {missing:?} ({seen:?})");
}

/// 解読だけで求めた外形は、持ち上げたブロックと合う。
#[test]
fn an_arm64_outline_agrees_with_the_lifted_block() {
    outlines_agree(lift, outline);
}

/// 無作為な命令の列のブロックで、簡約の前後は全ての入口の状態で同値である。
#[test]
fn simplify_is_equivalent_on_arm64_blocks() {
    random_blocks_simplify(block);
}

/// 命令 `words` を先頭に置いたメモリ。
fn program(words: &[u32]) -> Flat {
    let mut bytes = vec![0; 0x6000];
    for (slot, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        slot.copy_from_slice(&word.to_le_bytes());
    }
    Flat { base: CODE, read_only: READ_ONLY, bytes }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// ベクトルの CLZ・CLS・PMUL・PMULL の全ての幅の持ち上げは、簡約の後も参照実行器と同じ値になる。
    #[test]
    fn arm64_vector_bit_operations_match_the_reference(old in any::<u128>(), n in any::<u128>(), m in any::<u128>()) {
        // v0 へ、v1 (と v2) から。CLZ と CLS は B・H・S、PMUL は B、PMULL は B から H。Q のビットは両方。
        let counts = [0x2E20_4820u32, 0x0E20_4820].into_iter().flat_map(|word| (0..3).map(move |size| word | size << 22));
        let products = [0x2E22_9C20, 0x0E22_E020];
        for word in counts.chain(products).flat_map(|word| [word, word | 1 << 30]) {
            let ram = program(&[word]);
            let lifted = simplify(&block(&mut ram.clone(), CODE, BlockLimit::ONE));
            prop_assert_eq!(lifted.steps.len(), 1, "{:#010x}", word);
            let mut cpu = Cpu::new(CODE);
            for (index, value) in [old, n, m].into_iter().enumerate() {
                cpu.set_vector(Vreg::new(u8::try_from(index).unwrap()), value);
            }
            let entry = cpu;
            step(&mut cpu, &mut ram.clone()).unwrap();
            prop_assert_eq!(eval_watched(&lifted, &entry, &mut ram.clone(), |_| false).unwrap().cpu, cpu, "{:#010x}", word);
        }
    }

    /// レジスタで量を決めるシフトの全ての種類と幅の持ち上げは、値も QC も参照実行器と同じ。
    #[test]
    fn arm64_vector_shifts_by_register_match_the_reference(n in any::<u128>(), m in any::<u128>(), near in any::<bool>()) {
        // 量の多くが要素の幅の近くになるように、下位 8 ビットを -70 から 70 へ寄せた値も使う。
        let m = if near { u128::from_le_bytes(m.to_le_bytes().map(|byte| (byte % 141).wrapping_sub(70))) } else { m };
        // SSHL・SQSHL・SRSHL・SQRSHL の v0, v1, v2。U (bit 29) と Q (bit 30) と幅 (bit 22 と 23) を全て回し、後にスカラの形も。
        let vector = [0x0E22_4420u32, 0x0E22_4C20, 0x0E22_5420, 0x0E22_5C20].into_iter().flat_map(|word| (0..4).map(move |size| word | size << 22));
        let scalar = [0x5EE2_4420u32, 0x5E22_4C20, 0x5EE2_5420, 0x5E22_5C20];
        let words = vector.flat_map(|word| [word, word | 1 << 30]).chain(scalar).flat_map(|word| [word, word | 1 << 29]);
        for word in words {
            let ram = program(&[word]);
            if step(&mut Cpu::new(CODE), &mut ram.clone()).is_err() {
                continue;
            }
            let lifted = simplify(&block(&mut ram.clone(), CODE, BlockLimit::ONE));
            prop_assert_eq!(lifted.steps.len(), 1, "{:#010x}", word);
            let mut cpu = Cpu::new(CODE);
            cpu.set_vector(Vreg::new(1), n);
            cpu.set_vector(Vreg::new(2), m);
            let entry = cpu;
            step(&mut cpu, &mut ram.clone()).unwrap();
            prop_assert_eq!(eval_watched(&lifted, &entry, &mut ram.clone(), |_| false).unwrap().cpu, cpu, "{:#010x}", word);
        }
    }

    /// 符号を混ぜた飽和の足し算 (SUQADD・USQADD) と整数の逆数の見積もり (URECPE・URSQRTE) の持ち上げは、値も QC も参照実行器と同じ。
    #[test]
    fn arm64_vector_mixed_adds_and_estimates_match_the_reference(old in any::<u128>(), n in any::<u128>(), edge in any::<bool>()) {
        // 飽和の境目に当たるように、バイトを端の値へ寄せた組も使う。
        let [old, n] = [old, n].map(|value| if edge { u128::from_le_bytes(value.to_le_bytes().map(|byte| [0, 1, 0x7F, 0x80, 0xFF][usize::from(byte % 5)])) } else { value });
        // SUQADD と USQADD (bit 29) の v0, v1 の全ての幅とスカラの形、URECPE と URSQRTE の .2s と .4s。
        let adds = (0..4).flat_map(|size| [0x0E20_3820u32, 0x4E20_3820, 0x5E20_3820].map(|word| word | size << 22)).flat_map(|word| [word, word | 1 << 29]);
        let estimates = [0x0EA1_C820, 0x4EA1_C820, 0x2EA1_C820, 0x6EA1_C820];
        let mut ran = Vec::new();
        for word in adds.chain(estimates) {
            let ram = program(&[word]);
            if step(&mut Cpu::new(CODE), &mut ram.clone()).is_err() {
                continue;
            }
            ran.push(word);
            let lifted = simplify(&block(&mut ram.clone(), CODE, BlockLimit::ONE));
            prop_assert_eq!(lifted.steps.len(), 1, "{:#010x}", word);
            let mut cpu = Cpu::new(CODE);
            cpu.set_vector(Vreg::new(0), old);
            cpu.set_vector(Vreg::new(1), n);
            let entry = cpu;
            step(&mut cpu, &mut ram.clone()).unwrap();
            prop_assert_eq!(eval_watched(&lifted, &entry, &mut ram.clone(), |_| false).unwrap().cpu, cpu, "{:#010x}", word);
        }
        // 予約の形 (64 ビットの要素の 8 バイトの形) の二つの他は全て動く。
        prop_assert_eq!(ran.len(), 26);
    }

    /// CRC32 と CRC32C の全ての幅の持ち上げは、簡約の後も参照実行器と同じ値になる。
    #[test]
    fn arm64_crc32_matches_the_reference(crc in any::<u64>(), value in any::<u64>()) {
        // crc32b/h/w/x と crc32cb/ch/cw/cx の w0, w1, (w か x)2
        for word in [0x1AC2_4020u32, 0x1AC2_4420, 0x1AC2_4820, 0x9AC2_4C20, 0x1AC2_5020, 0x1AC2_5420, 0x1AC2_5820, 0x9AC2_5C20] {
            let ram = program(&[word]);
            let lifted = simplify(&block(&mut ram.clone(), CODE, BlockLimit::ONE));
            prop_assert_eq!(lifted.steps.len(), 1);
            let mut cpu = Cpu::new(CODE);
            cpu.set(Gpr::X(Index::new(1).unwrap()), Size::X, crc);
            cpu.set(Gpr::X(Index::new(2).unwrap()), Size::X, value);
            let entry = cpu;
            step(&mut cpu, &mut ram.clone()).unwrap();
            prop_assert_eq!(eval_watched(&lifted, &entry, &mut ram.clone(), |_| false).unwrap().cpu, cpu);
        }
    }
}

/// 命令の種類だけで決めた区切りは、持ち上げが実際に終わる所と同じ。
#[test]
fn the_arm64_reach_is_where_the_lifter_ends() {
    let mut rng = Rng::new(0xA64);
    let (mut inside, mut last, mut before) = (0, 0, 0);
    for _ in 0..1_200_000 {
        let Some(reach) = reach_ends(&mut rng) else { continue };
        *match reach {
            Reach::Inside => &mut inside,
            Reach::Last => &mut last,
            Reach::Before(_) => &mut before,
        } += 1;
    }
    assert!(inside > 100_000 && last > 10_000 && before > 2_000, "偏っている: {inside} {last} {before}");
}

/// 入口の状態の番号は一対一で、どれも一度ずつ並ぶ。
#[test]
fn arm64_inputs_are_numbered_once() {
    let all: Vec<Input> = Input::all().collect();
    assert_eq!(all.len(), 71);
    for (at, input) in all.into_iter().enumerate() {
        let at = u8::try_from(at).unwrap();
        assert_eq!((input.number(), Input::numbered(at)), (at, Some(input)));
    }
    assert_eq!(Input::numbered(71), None);
}

/// 状態は、入口の状態ごとの値から元に戻る。印の大きさが知らない値なら戻さない。
#[test]
fn arm64_states_round_trip_through_their_words() {
    let mut cpu = Cpu::new(CODE);
    for (index, value) in (0..=30).filter_map(Index::new).zip(100..) {
        cpu.set(Gpr::X(index), Size::X, value);
    }
    for (reg, value) in (0..32).map(Vreg::new).zip(1u128 << 100..) {
        cpu.set_vector(reg, value);
    }
    (cpu.sp, cpu.nzcv, cpu.tpidr, cpu.tpidrro) = (7, Nzcv::from_bits(0b1010), 8, 9);
    (cpu.status, cpu.control) = (Status::from_register(0x0800_0011), Control::from_register(0x0100_0000));
    for span in [None, Some(Span::B1), Some(Span::B2), Some(Span::B4), Some(Span::B8), Some(Span::B16)] {
        cpu.reservation = span.map(|span| Reservation { addr: DATA, span });
        let mut blank = Cpu::new(CODE);
        (blank.tpidrro, blank.control) = (cpu.tpidrro, cpu.control);
        assert_eq!(with_values(&blank, |input| Some(input.read(&cpu))), Some(cpu));
        for input in Input::all().filter(|input| !matches!(input, Input::TpidrRo | Input::FloatControl)) {
            assert_eq!(with_values(&blank, |other| (other != input).then(|| other.read(&cpu))), None, "{input:?}");
        }
    }
    assert_eq!(with_values(&cpu, |input| Some(match input { Input::HeldBytes => Datum::Word(3), Input::V(_) => Datum::Vector(0), Input::X(_) | Input::Sp | Input::Nzcv | Input::Tpidr | Input::TpidrRo | Input::HeldAddr | Input::FloatStatus | Input::FloatControl => Datum::Word(0) })), None);
}

/// 条件つきの命令は、フラグが入口のもの・足し算・引き算・論理・条件つき比較・NZCV への書き込みのどれから来ても、境の値で参照実行器と同じに決まる。
#[test]
fn arm64_conditions_match_the_reference_for_every_flag_source() {
    const EDGES: [u64; 8] = [0, 1, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF, i64::MAX.cast_unsigned(), i64::MIN.cast_unsigned(), u64::MAX];
    // nop; adds x5,x1,x2; cmn w1,w2; cmp x1,x2; cmp w1,w2; ands x5,x1,x2; tst w1,w2; adcs x5,x1,x2; sbcs w5,w1,w2; ccmp x1,x2,#5,hi; ccmn w1,w2,#10,lt; msr nzcv,x1
    let sources = [0xD503_201F, 0xAB02_0025, 0x2B02_003F, 0xEB02_003F, 0x6B02_003F, 0xEA02_0025, 0x6A02_003F, 0xBA02_0025, 0x7A02_0025, 0xFA42_8025, 0x3A42_B02A, 0xD51B_4201];
    for source in sources {
        // 全ての条件の cset x(6+n),cond と、最後に mrs x24,nzcv。
        let mut words = vec![source];
        words.extend((0..15u32).map(|cond| 0x9A9F_07E0 | (cond ^ 1) << 12 | (6 + cond)));
        words.push(0xD53B_4218);
        let ram = program(&words);
        let whole = block(&mut ram.clone(), CODE, BlockLimit::MAX);
        let small = simplify(&whole);
        assert_eq!(whole.steps.len(), 17);
        for (x, y) in EDGES.into_iter().flat_map(|x| EDGES.into_iter().map(move |y| (x, y))) {
            for flags in 0..16 {
                let mut cpu = Cpu::new(CODE);
                cpu.set(Gpr::X(Index::new(1).unwrap()), Size::X, x);
                cpu.set(Gpr::X(Index::new(2).unwrap()), Size::X, y);
                cpu.nzcv = Nzcv::from_bits(flags);
                let entry = cpu;
                for _ in 0..17 {
                    step(&mut cpu, &mut ram.clone()).unwrap();
                }
                for block in [&whole, &small] {
                    assert_eq!(eval_watched(block, &entry, &mut ram.clone(), |_| false).unwrap().cpu, cpu, "{source:#x} {x:#x} {y:#x} {flags:#x}");
                }
            }
        }
    }
}

/// 同じ番地の読み出しは一度にまとめるが、間に順序つきのアクセスか壁があればまとめない。
#[test]
fn arm64_loads_are_not_reused_across_ordered_accesses() {
    // ldr x1,[x0]; (間の命令); ldr x2,[x0]
    let loads = |between: u32| {
        let block = simplify(&dedupe_loads(&simplify(&block(&mut program(&[0xF940_0001, between, 0xF940_0002]), CODE, BlockLimit::MAX))));
        assert_eq!(block.steps.len(), 3);
        block.effects.len()
    };
    // nop; add x3,x3,#1; clrex
    for between in [0xD503_201F, 0x9100_0463, 0xD503_3F5F] {
        assert_eq!(loads(between), 1, "{between:#x}");
    }
    // dmb ish; isb; (ldar x3,[x4]・stlr x3,[x4]・ldxr x3,[x4]・ldadd x3,x5,[x4]・cas x3,x5,[x4] は、揃っているかの確かめと自分のアクセスを足す)
    for (between, own) in [(0xD503_3BBF, 0), (0xD503_3FDF, 0), (0xC8DF_FC83, 2), (0xC89F_FC83, 2), (0xC85F_7C83, 2), (0xF823_0085, 3), (0xC8A3_7C85, 3)] {
        assert_eq!(loads(between), 2 + own, "{between:#x}");
    }
}

/// 無作為な命令一つの区切りが、持ち上げの終わりと同じ。解読できなければ `None`。
pub(super) fn reach_ends(rng: &mut Rng) -> Option<Reach> {
    let word = if rng.chance() { rng.word() } else { sake_harness::arm64::word(rng, None) };
    let mut ram = Flat { base: CODE, read_only: u64::MAX, bytes: word.to_le_bytes().into() };
    let inst = fetch_decode(&mut ram, CODE).ok()?;
    let block = block(&mut ram, CODE, BlockLimit::ONE);
    let expected = match reach(inst) {
        Reach::Inside => (1, Stop::Limit),
        Reach::Last => (1, Stop::Branch),
        Reach::Before(stop) => (0, stop),
    };
    assert_eq!((block.steps.len(), block.stop), expected, "{inst:?}");
    Some(reach(inst))
}
