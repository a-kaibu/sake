//! 最適化の段の MMX の命令 ([`Unit::Mmx`](sake_ssa::ir::Unit::Mmx)): MM レジスタの v128 の局所変数 ([`crate::tier::mmx`]) の
//! 下の 64 ビットで計算する。上の 64 ビットは決まらないので、上の欄が結果の下に混ざる命令は使わない。

use sake_cpu::Width;
use sake_cpu::inst::Place;
use sake_cpu::inst::mmx::{Mm, MmCount, Mmx};
use sake_cpu::inst::sse::{Bits, Int, Lane, Mix, Shift, Way};
use sake_ssa::ir::{LiftedMmx, Step, X87Step};
use wasm_encoder::Instruction;

use super::super::Tier;
use super::x87::Bytes;
use crate::abi::{self, Code};
use crate::emit::at;

/// 二つの v128 (一つ目、二つ目の順に積んである) から一つの v128 を作る命令の列。無ければ、その幅の命令は x86 に無い。
pub(super) type Pair = Option<&'static [Instruction<'static>]>;

/// 16 ビットの欄の積の上位を下の 64 ビットへ集める並べ替え (4 つの 32 ビットの積の上の 16 ビット)。
const HIGH_WORDS: Instruction<'static> = Instruction::I8x16Shuffle([2, 3, 6, 7, 10, 11, 14, 15, 2, 3, 6, 7, 10, 11, 14, 15]);
/// 二つの v128 の下の 64 ビットを並べる (飽和して詰める命令の前)。
const JOIN: Instruction<'static> = Instruction::I8x16Shuffle([0, 1, 2, 3, 4, 5, 6, 7, 16, 17, 18, 19, 20, 21, 22, 23]);

/// 欄ごとの整数の演算 `op` (欄の幅 `lane`) の命令の列。
///
/// # 契約
/// - 拒む: x86 の MMX に無い幅の組なら `None`
/// - 後: 下の 64 ビットの各欄が参照実行器の lanes::int と同じ値になる命令の列 @test(every_mmx_instruction_is_computed_in_the_optimizing_tier)
pub(super) const fn int(op: Int, lane: Lane) -> Pair {
    use Instruction as I;
    Some(match (op, lane) {
        (Int::Add, Lane::B) => &[I::I8x16Add],
        (Int::Add, Lane::W) => &[I::I16x8Add],
        (Int::Add, Lane::D) => &[I::I32x4Add],
        (Int::Add, Lane::Q) => &[I::I64x2Add],
        (Int::Sub, Lane::B) => &[I::I8x16Sub],
        (Int::Sub, Lane::W) => &[I::I16x8Sub],
        (Int::Sub, Lane::D) => &[I::I32x4Sub],
        (Int::Sub, Lane::Q) => &[I::I64x2Sub],
        (Int::AddSigned, Lane::B) => &[I::I8x16AddSatS],
        (Int::AddSigned, Lane::W) => &[I::I16x8AddSatS],
        (Int::AddUnsigned, Lane::B) => &[I::I8x16AddSatU],
        (Int::AddUnsigned, Lane::W) => &[I::I16x8AddSatU],
        (Int::SubSigned, Lane::B) => &[I::I8x16SubSatS],
        (Int::SubSigned, Lane::W) => &[I::I16x8SubSatS],
        (Int::SubUnsigned, Lane::B) => &[I::I8x16SubSatU],
        (Int::SubUnsigned, Lane::W) => &[I::I16x8SubSatU],
        (Int::Equal, Lane::B) => &[I::I8x16Eq],
        (Int::Equal, Lane::W) => &[I::I16x8Eq],
        (Int::Equal, Lane::D) => &[I::I32x4Eq],
        (Int::Greater, Lane::B) => &[I::I8x16GtS],
        (Int::Greater, Lane::W) => &[I::I16x8GtS],
        (Int::Greater, Lane::D) => &[I::I32x4GtS],
        (Int::MulLow, Lane::W) => &[I::I16x8Mul],
        (Int::MulHigh, Lane::W) => &[I::I32x4ExtMulLowI16x8S, I::V128Const(0), HIGH_WORDS],
        (Int::MulHighUnsigned, Lane::W) => &[I::I32x4ExtMulLowI16x8U, I::V128Const(0), HIGH_WORDS],
        (Int::Average, Lane::B) => &[I::I8x16AvgrU],
        (Int::Average, Lane::W) => &[I::I16x8AvgrU],
        (Int::MinUnsigned, Lane::B) => &[I::I8x16MinU],
        (Int::MaxUnsigned, Lane::B) => &[I::I8x16MaxU],
        (Int::MinSigned, Lane::W) => &[I::I16x8MinS],
        (Int::MaxSigned, Lane::W) => &[I::I16x8MaxS],
        (Int::AddSigned | Int::AddUnsigned | Int::SubSigned | Int::SubUnsigned | Int::Average, Lane::D | Lane::Q)
        | (Int::Equal | Int::Greater, Lane::Q)
        | (Int::MulLow | Int::MulHigh | Int::MulHighUnsigned | Int::MinSigned | Int::MaxSigned, Lane::B | Lane::D | Lane::Q)
        | (Int::MinUnsigned | Int::MaxUnsigned, Lane::W | Lane::D | Lane::Q) => return None,
    })
}

/// 並べ替える・混ぜる・詰める演算 `op` の命令の列。
///
/// # 契約
/// - 拒む: x86 の MMX に無い幅の組なら `None`
/// - 後: 下の 64 ビットが参照実行器の lanes::mix (64 ビットの幅) と同じ値になる命令の列 @test(every_mmx_instruction_is_computed_in_the_optimizing_tier)
const fn mix(op: Mix) -> Pair {
    use Instruction as I;
    Some(match op {
        Mix::UnpackLow(Lane::B) => &[I::I8x16Shuffle([0, 16, 1, 17, 2, 18, 3, 19, 0, 16, 1, 17, 2, 18, 3, 19])],
        Mix::UnpackLow(Lane::W) => &[I::I8x16Shuffle([0, 1, 16, 17, 2, 3, 18, 19, 0, 1, 16, 17, 2, 3, 18, 19])],
        Mix::UnpackLow(Lane::D) => &[I::I8x16Shuffle([0, 1, 2, 3, 16, 17, 18, 19, 0, 1, 2, 3, 16, 17, 18, 19])],
        Mix::UnpackHigh(Lane::B) => &[I::I8x16Shuffle([4, 20, 5, 21, 6, 22, 7, 23, 4, 20, 5, 21, 6, 22, 7, 23])],
        Mix::UnpackHigh(Lane::W) => &[I::I8x16Shuffle([4, 5, 20, 21, 6, 7, 22, 23, 4, 5, 20, 21, 6, 7, 22, 23])],
        Mix::UnpackHigh(Lane::D) => &[I::I8x16Shuffle([4, 5, 6, 7, 20, 21, 22, 23, 4, 5, 6, 7, 20, 21, 22, 23])],
        Mix::PackSigned(Lane::W) => &[JOIN, I::V128Const(0), I::I8x16NarrowI16x8S],
        Mix::PackSigned(Lane::D) => &[JOIN, I::V128Const(0), I::I16x8NarrowI32x4S],
        Mix::PackUnsigned => &[JOIN, I::V128Const(0), I::I8x16NarrowI16x8U],
        Mix::MulWide => &[I::I64x2ExtMulLowI32x4U],
        Mix::MulAdd => &[I::I32x4DotI16x8S],
        Mix::UnpackLow(Lane::Q) | Mix::UnpackHigh(Lane::Q) | Mix::PackSigned(Lane::B | Lane::Q) | Mix::SumAbsDiff => return None,
    })
}

/// 欄ごとのシフト `op` (欄の幅 `lane`、量は i32) の命令。
///
/// # 契約
/// - 後: 量が欄の幅より小さければ、各欄が参照実行器の lanes::shift と同じ値になる命令 @test(every_mmx_instruction_is_computed_in_the_optimizing_tier)
pub(super) const fn shift(op: Shift, lane: Lane) -> Instruction<'static> {
    match (op, lane) {
        (Shift::Left, Lane::B) => Instruction::I8x16Shl,
        (Shift::Left, Lane::W) => Instruction::I16x8Shl,
        (Shift::Left, Lane::D) => Instruction::I32x4Shl,
        (Shift::Left, Lane::Q) => Instruction::I64x2Shl,
        (Shift::Right, Lane::B) => Instruction::I8x16ShrU,
        (Shift::Right, Lane::W) => Instruction::I16x8ShrU,
        (Shift::Right, Lane::D) => Instruction::I32x4ShrU,
        (Shift::Right, Lane::Q) => Instruction::I64x2ShrU,
        (Shift::Arithmetic, Lane::B) => Instruction::I8x16ShrS,
        (Shift::Arithmetic, Lane::W) => Instruction::I16x8ShrS,
        (Shift::Arithmetic, Lane::D) => Instruction::I32x4ShrS,
        (Shift::Arithmetic, Lane::Q) => Instruction::I64x2ShrS,
    }
}

/// PSHUFW の即値 `order` の並べ替え (一つの v128 を二つの引数にして使う)。
///
/// # 契約
/// - 後: 下の 64 ビットの 16 ビットの欄 i が、元の欄 (order >> 2i) & 3 になるバイトの並び @test(every_mmx_instruction_is_computed_in_the_optimizing_tier)
///
/// 篩型で絞らない: 即値は 8 ビットの全ての値を受け付け、並びは下位 2 ビットずつで決まる
#[flux_rs::spec(fn(u8) -> [u8; 16])]
fn words(order: u8) -> [u8; 16] {
    let mut bytes = [0u8; 16];
    for (at, pair) in (0u32..).zip(bytes.as_chunks_mut::<2>().0) {
        let from = order.checked_shr(at.wrapping_rem(4).wrapping_mul(2)).unwrap_or(0) & 3;
        *pair = [from << 1, from << 1 | 1];
    }
    bytes
}

impl Tier<'_> {
    /// MM レジスタ `reg` の値を積む。
    ///
    /// # 契約
    /// - 後: 局所変数を積む命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, sake_cpu::RegBits) -> ())]
    fn mm(&mut self, reg: sake_cpu::RegBits) {
        self.op(Instruction::LocalGet(self.mmx.register(reg)));
    }

    /// 相手 `src` の値を積む: MM レジスタか、作用 `k` の読んだ 64 ビット。
    ///
    /// # 契約
    /// - 前: メモリの相手なら、読んだ欄 (x.src) は計算してあるか、受け渡しの領域にある ([`crate::tier::xmm::Plan::vector`]) @caller
    /// - 後: v128 (下の 64 ビットが相手の値) を積む命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, X87Step, Mm) -> ())]
    fn mmx_source(&mut self, k: u32, x: X87Step, src: Mm) {
        let direct = usize::try_from(k).ok().and_then(|k| self.xmm.vector.get(k)).copied().flatten().is_some();
        match src {
            Mm::Reg(reg) => self.mm(reg),
            Mm::Mem(_) if direct => {
                self.konst(0);
                self.op(Instruction::V128Load64Zero(at(abi::SCRATCH, 3)));
            }
            Mm::Mem(_) => {
                let [low, high, _] = x.src;
                self.value(low);
                self.op(Instruction::I32x4Splat);
                self.value(high);
                self.op(Instruction::I32x4ReplaceLane(1));
            }
        }
    }

    /// MMX の命令 `op` (作用 `k`、計算 `x`)。
    ///
    /// # 契約
    /// - 前: 読む値 (x.src) と書く番地は計算してある @caller
    /// - 後: 入口の確かめが成り立てば v128 で計算して翻訳の途中の状態を命令の後にし (メモリへ書く命令は書き、レジスタへ書く命令は値を作用の値にする)、成り立たないか Wasm の命令の無い形なら `before` で Interpret で抜ける @test(mmx_blocks_run_the_same_as_the_reference_in_the_optimizing_tier) @test(every_mmx_instruction_is_computed_in_the_optimizing_tier)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩み・欄の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, LiftedMmx, X87Step, Option<Step>, u32, Step) -> ())]
    pub(in crate::tier) fn mmx(&mut self, k: u32, op: LiftedMmx, x: X87Step, before: Option<Step>, step: u32, after: Step) {
        self.mmx_enter(before, step);
        match op.get() {
            Mmx::MoveToMm { .. } => {
                self.value(x.src[0]);
                self.op(Instruction::I64ExtendI32U);
                self.op(Instruction::I64x2Splat);
            }
            Mmx::MoveFromMm { dst, mm } => {
                self.mm(mm);
                self.op(Instruction::I32x4ExtractLane(0));
                match dst {
                    Place::Reg(_) => self.yielded(k),
                    Place::Mem(_) => {
                        self.op(Instruction::LocalSet(self.status));
                        return self.unit_store(x.addr, Bytes::Word(Width::W32, self.status), before, step, after, |tier| tier.mmx.done(op));
                    }
                }
            }
            Mmx::Move { way: Way::Store, mm, other: Mm::Mem(_) } => {
                let wide = self.mmx.plan.wide;
                self.mm(mm);
                self.op(Instruction::I64x2ExtractLane(0));
                self.op(Instruction::LocalSet(wide));
                return self.unit_store(x.addr, Bytes::Quad(wide), before, step, after, |tier| tier.mmx.done(op));
            }
            Mmx::Move { way: Way::Store, mm, other: Mm::Reg(_) } => self.mm(mm),
            Mmx::Move { way: Way::Load, mm: _, other } => self.mmx_source(k, x, other),
            Mmx::Bits { op: Bits::AndNot, dst, src } => {
                // Wasm の andnot は「一つ目 & !二つ目」。
                self.mmx_source(k, x, src);
                self.mm(dst);
                self.op(Instruction::V128AndNot);
            }
            Mmx::Bits { op, dst, src } => {
                self.mm(dst);
                self.mmx_source(k, x, src);
                self.op(match op {
                    Bits::And | Bits::AndNot => Instruction::V128And,
                    Bits::Or => Instruction::V128Or,
                    Bits::Xor => Instruction::V128Xor,
                });
            }
            Mmx::Int { op, lane, dst, src } => {
                let Some(sequence) = int(op, lane) else { return self.exit(before, step, Code::Interpret) };
                self.mmx_pair(k, x, dst, src, sequence);
            }
            Mmx::Mix { op: Mix::SumAbsDiff, dst, src } => self.mmx_differences(k, x, dst, src),
            Mmx::Mix { op, dst, src } => {
                let Some(sequence) = mix(op) else { return self.exit(before, step, Code::Interpret) };
                self.mmx_pair(k, x, dst, src, sequence);
            }
            Mmx::Shift { op, lane, dst, count } => self.mmx_shift(k, x, (op, lane), dst, count),
            Mmx::Shuffle { order, dst: _, src } => {
                self.mmx_source(k, x, src);
                self.op(Instruction::V128Const(0));
                self.op(Instruction::I8x16Shuffle(words(order)));
            }
            Mmx::MoveMask { dst: _, src } => {
                self.mm(src);
                self.op(Instruction::I8x16Bitmask);
                self.konst(0xFF);
                self.op(Instruction::I32And);
                self.yielded(k);
            }
            Mmx::ExtractWord { dst: _, src, index } => {
                self.mm(src);
                self.op(Instruction::I16x8ExtractLaneU(index & 3));
                self.yielded(k);
            }
            Mmx::InsertWord { dst, src: _, index } => {
                self.mm(dst);
                self.value(x.src[0]);
                self.op(Instruction::I16x8ReplaceLane(index & 3));
            }
            // EMMS は印だけを変える。残りは持ち上げない命令 (LiftedMmx が包まない)。
            Mmx::Empty | Mmx::MaskedStore { .. } | Mmx::ToXmm { .. } | Mmx::FromXmm { .. } | Mmx::FromInts { .. } | Mmx::ToInts { .. } => {}
        }
        if let Some(reg) = op.writes() {
            self.op(Instruction::LocalSet(self.mmx.register(reg)));
        }
        self.mmx.done(op);
    }

    /// `dst` と `src` を積み、命令の列 `sequence` で一つにする。
    ///
    /// # 契約
    /// - 後: 二つの相手をこの順に積んで sequence を続ける命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, X87Step, sake_cpu::RegBits, Mm, &[Instruction]) -> ())]
    fn mmx_pair(&mut self, k: u32, x: X87Step, dst: sake_cpu::RegBits, src: Mm, sequence: &[Instruction<'static>]) {
        self.mm(dst);
        self.mmx_source(k, x, src);
        for instruction in sequence {
            self.op(instruction.clone());
        }
    }

    /// PSADBW: 下の 8 バイトの差の絶対値の和を積む (大きい方から小さい方を引き、二つずつ足して広げる)。
    ///
    /// # 契約
    /// - 後: 下の 64 ビットが参照実行器の PSADBW と同じ値の v128 を積む命令を足す @test(every_mmx_instruction_is_computed_in_the_optimizing_tier)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, X87Step, sake_cpu::RegBits, Mm) -> ())]
    fn mmx_differences(&mut self, k: u32, x: X87Step, dst: sake_cpu::RegBits, src: Mm) {
        self.mmx_pair(k, x, dst, src, &[Instruction::I8x16MaxU]);
        self.mmx_pair(k, x, dst, src, &[Instruction::I8x16MinU, Instruction::I8x16Sub]);
        self.sum_bytes();
    }

    /// 積んである v128 の 8 バイトごとの和を、64 ビットの欄ごとに積む。
    ///
    /// # 契約
    /// - 前: v128 が積んである @caller
    /// - 後: 64 ビットの欄ごとに、その 8 バイトの符号なしの和の v128 にする命令を足す @test(every_mmx_instruction_is_computed_in_the_optimizing_tier) @test(every_integer_instruction_stays_in_the_module)
    /// - 変える: self.code
    pub(super) fn sum_bytes(&mut self) {
        self.op(Instruction::I16x8ExtAddPairwiseI8x16U);
        self.op(Instruction::I32x4ExtAddPairwiseI16x8U);
        // 二つの 32 ビットの和 (一方の欄は 1 を掛け、もう一方と足す: 積は 2^32 を越えない)。
        self.op(Instruction::I64Const(0x0000_0001_0000_0001));
        self.op(Instruction::I64x2Splat);
        self.op(Instruction::I64x2Mul);
        self.konst(32);
        self.op(Instruction::I64x2ShrU);
    }

    /// 欄ごとのシフト: 即値の量はここで決め、MM レジスタかメモリの量は 64 ビットで欄の幅と比べる。
    ///
    /// # 契約
    /// - 後: 各欄が参照実行器の lanes::shift と同じ値 (欄の幅以上の量は、論理なら 0、算術なら符号で埋める) の v128 を積む命令を足す @test(every_mmx_instruction_is_computed_in_the_optimizing_tier)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, X87Step, (Shift, Lane), sake_cpu::RegBits, MmCount) -> ())]
    fn mmx_shift(&mut self, k: u32, x: X87Step, (op, lane): (Shift, Lane), dst: sake_cpu::RegBits, count: MmCount) {
        let most = lane.bits().saturating_sub(1);
        let wide = self.mmx.plan.wide;
        match (count, op) {
            (MmCount::Imm(count), Shift::Left | Shift::Right) if u32::from(count) > most => self.op(Instruction::V128Const(0)),
            (MmCount::Imm(count), Shift::Left | Shift::Right | Shift::Arithmetic) => {
                self.mm(dst);
                self.konst(u32::from(count).min(most));
                self.op(shift(op, lane));
            }
            (MmCount::Mm(src), _) => {
                self.mmx_source(k, x, src);
                self.op(Instruction::I64x2ExtractLane(0));
                self.op(Instruction::LocalSet(wide));
                self.mm(dst);
                self.op(Instruction::LocalGet(wide));
                self.op(Instruction::I64Const(i64::from(most)));
                self.select_within(most);
                self.op(Instruction::I32WrapI64);
                self.op(shift(op, lane));
                if op != Shift::Arithmetic {
                    self.op(Instruction::V128Const(0));
                    self.select_within(most);
                }
            }
        }
    }

    /// 積んである二つの値から、シフトの量 (作業用の i64) が `most` 以下なら一つ目、越えれば二つ目を選ぶ。
    ///
    /// # 契約
    /// - 後: 量を `most` と符号なしで比べて選ぶ命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 量の上限はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    fn select_within(&mut self, most: u32) {
        self.op(Instruction::LocalGet(self.mmx.plan.wide));
        self.op(Instruction::I64Const(i64::from(most)));
        self.op(Instruction::I64LeU);
        self.op(Instruction::Select);
    }
}
