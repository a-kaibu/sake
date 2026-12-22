//! 最適化の段の MMX の命令 ([`Effect::Mmx`](sake_ssa::ir::Effect::Mmx)): MM は v128 の局所変数の下位 64 ビット
//! ([`crate::tier::mmx`])。
//!
//! 欄ごとの計算は同じ幅の Wasm の SIMD の命令がそのまま下位の欄を正しく計算する。欄の位置を移す計算 (並べる・詰める・
//! 広げて掛ける) は、二つのオペランドの下位 64 ビットだけを読む形を選ぶ。

use sake_cpu::Width;
use sake_cpu::inst::Place;
use sake_cpu::inst::mmx::{Mm, MmCount, Mmx};
use sake_cpu::inst::sse::{Bits, Int, Lane, Mix, Shift, Way};
use sake_ssa::ir::{MmxStep, Step, Value};
use wasm_encoder::Instruction;

use super::super::mmx::{Fixed, fixed};
use super::super::{Tier, local};
use crate::abi::{self, Code, Import};
use crate::emit::at;
use crate::fast::{Access, Low};

/// 二つの v128 の下位 64 ビットを交互に並べるバイトの番号 (欄の幅 `bytes`。0 から 15 が一つ目、16 から 31 が二つ目)。
///
/// # 契約
/// - 後: 欄 2i が一つ目の欄 i、欄 2i + 1 が二つ目の欄 i になる並び (幅 1・2・4 は PUNPCKL、幅 8 は二つの下位 64 ビットを続けた並び) @test(mmx_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
///
/// 篩型で絞らない: 番号は 32 未満 (幅が 8 以下のとき)
#[flux_rs::spec(fn(u8) -> [u8; 16])]
fn interleaved(bytes: u8) -> [u8; 16] {
    let mut order = [0u8; 16];
    for (at, slot) in (0u8..).zip(&mut order) {
        let (lane, within) = (at.checked_div(bytes).unwrap_or(0), at.checked_rem(bytes).unwrap_or(0));
        *slot = (lane >> 1).saturating_mul(bytes).saturating_add(within).saturating_add(if lane & 1 == 0 { 0 } else { 16 });
    }
    order
}

/// 上位 64 ビットを下位へ移すバイトの番号。
const UPPER: [u8; 16] = [8, 9, 10, 11, 12, 13, 14, 15, 8, 9, 10, 11, 12, 13, 14, 15];
/// 四つの 32 ビットの欄の上位 16 ビットを下位 64 ビットへ集めるバイトの番号。
const HIGH_WORDS: [u8; 16] = [2, 3, 6, 7, 10, 11, 14, 15, 2, 3, 6, 7, 10, 11, 14, 15];

/// 欄の幅のバイト数。
///
/// # 契約
/// - 後: 1・2・4・8
#[flux_rs::spec(fn(Lane) -> u8{v: v == 1 || v == 2 || v == 4 || v == 8})]
const fn width(lane: Lane) -> u8 {
    match lane {
        Lane::B => 1,
        Lane::W => 2,
        Lane::D => 4,
        Lane::Q => 8,
    }
}

/// 即値 `order` で 16 ビットの欄を選ぶ PSHUFW のバイトの番号 (上位 64 ビットはそのまま)。
///
/// # 契約
/// - 後: 欄 i (0 から 3) が欄 (order >> 2i) & 3 @test(mmx_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
///
/// 篩型で絞らない: 即値はどの値でも (2 ビットずつ読む)
#[flux_rs::spec(fn(u8) -> [u8; 16])]
fn picked(order: u8) -> [u8; 16] {
    let mut bytes = [0u8, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    for (at, slot) in (0u32..8).zip(&mut bytes) {
        let from = (order >> ((at >> 1) << 1)) & 3;
        *slot = (from << 1) | u8::from(at & 1 != 0);
    }
    bytes
}

/// 欄ごとの整数の演算が Wasm の一つの命令なら、その命令 (一つ目、二つ目の順に積む)。
///
/// # 契約
/// - 拒む: PMULHW・PMULHUW (上位の半分を集める) と、持ち上げない演算と幅の組なら `None`
/// - 後: 幅 `lane` の欄ごとに演算 `op` をする命令 @test(mmx_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
const fn single(op: Int, lane: Lane) -> Option<Instruction<'static>> {
    Some(match (op, lane) {
        (Int::Add, Lane::B) => Instruction::I8x16Add,
        (Int::Add, Lane::W) => Instruction::I16x8Add,
        (Int::Add, Lane::D) => Instruction::I32x4Add,
        (Int::Add, Lane::Q) => Instruction::I64x2Add,
        (Int::Sub, Lane::B) => Instruction::I8x16Sub,
        (Int::Sub, Lane::W) => Instruction::I16x8Sub,
        (Int::Sub, Lane::D) => Instruction::I32x4Sub,
        (Int::Sub, Lane::Q) => Instruction::I64x2Sub,
        (Int::AddSigned, Lane::B) => Instruction::I8x16AddSatS,
        (Int::AddSigned, Lane::W) => Instruction::I16x8AddSatS,
        (Int::AddUnsigned, Lane::B) => Instruction::I8x16AddSatU,
        (Int::AddUnsigned, Lane::W) => Instruction::I16x8AddSatU,
        (Int::SubSigned, Lane::B) => Instruction::I8x16SubSatS,
        (Int::SubSigned, Lane::W) => Instruction::I16x8SubSatS,
        (Int::SubUnsigned, Lane::B) => Instruction::I8x16SubSatU,
        (Int::SubUnsigned, Lane::W) => Instruction::I16x8SubSatU,
        (Int::Equal, Lane::B) => Instruction::I8x16Eq,
        (Int::Equal, Lane::W) => Instruction::I16x8Eq,
        (Int::Equal, Lane::D) => Instruction::I32x4Eq,
        (Int::Greater, Lane::B) => Instruction::I8x16GtS,
        (Int::Greater, Lane::W) => Instruction::I16x8GtS,
        (Int::Greater, Lane::D) => Instruction::I32x4GtS,
        (Int::MulLow, Lane::W) => Instruction::I16x8Mul,
        (Int::Average, Lane::B) => Instruction::I8x16AvgrU,
        (Int::Average, Lane::W) => Instruction::I16x8AvgrU,
        (Int::MinUnsigned, Lane::B) => Instruction::I8x16MinU,
        (Int::MaxUnsigned, Lane::B) => Instruction::I8x16MaxU,
        (Int::MinSigned, Lane::W) => Instruction::I16x8MinS,
        (Int::MaxSigned, Lane::W) => Instruction::I16x8MaxS,
        (Int::MulHigh | Int::MulHighUnsigned, _)
        | (Int::AddSigned | Int::AddUnsigned | Int::SubSigned | Int::SubUnsigned | Int::Average, Lane::D | Lane::Q)
        | (Int::Equal | Int::Greater, Lane::Q)
        | (Int::MulLow | Int::MinSigned | Int::MaxSigned, Lane::B | Lane::D | Lane::Q)
        | (Int::MinUnsigned | Int::MaxUnsigned, Lane::W | Lane::D | Lane::Q) => return None,
    })
}

/// 欄ごとのシフトの Wasm の命令 (ずらす値、量の i32 の順に積む。量は欄の幅で割った余りになる)。
///
/// # 契約
/// - 後: 向き `op`・幅 `lane` の欄ごとのシフト
const fn shifted(op: Shift, lane: Lane) -> Instruction<'static> {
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

/// 命令の作用の番号と、前後の状態。
#[derive(Clone, Copy)]
struct Site {
    k: u32,
    before: Option<Step>,
    step: u32,
    after: Step,
}

impl Tier<'_> {
    /// MMX の命令 `x` (作用 `k`)。
    ///
    /// # 契約
    /// - 前: 番地と読む汎用レジスタの値は計算してある @caller
    /// - 後: 入口の確かめが成り立てば v128 で計算して MM の局所変数・汎用レジスタの値・メモリへ書き、翻訳の途中の状態を命令の後にする。メモリを読めないか書けなければ `before` で Fault で抜け (書けなければ TOP を 0 にする)、確かめが成り立たなければ `before` で Interpret で抜ける @test(mmx_blocks_run_the_same_as_the_reference_in_the_optimizing_tier) @test(mmx_loops_stay_in_the_optimizing_tier)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数・歩みの番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, MmxStep, Option<Step>, u32, Step) -> ())]
    pub(in crate::tier) fn mmx(&mut self, k: u32, x: MmxStep, before: Option<Step>, step: u32, after: Step) {
        self.mmx_enter(before, step);
        let op = x.op.get();
        let place = Site { k, before, step, after };
        match (op, x.memory()) {
            (Mmx::MoveFromMm { mm, .. } | Mmx::Move { way: Way::Store, mm, .. }, Some((Way::Store, bytes))) => {
                let low = if bytes == 4 { Low::Four } else { Low::Eight };
                self.mm_write(op, mm, low, x.addr, place);
            }
            _ => self.mm_compute(op, x, place),
        }
        self.mmx_done(op);
    }

    /// MM`mm` の下位の `low` をメモリの `addr` へ書く。
    ///
    /// # 契約
    /// - 前: 番地は計算してある @caller
    /// - 後: 速い経路で、外れたら import で書く命令を足す。書けなければ TOP を 0 にして Fault で、実行中のブロックの命令を書き換えたら命令の後の状態で Next で抜ける
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Mmx, u8, Low, Value, Site) -> ())]
    fn mm_write(&mut self, op: Mmx, mm: u8, low: Low, addr: Value, place: Site) {
        let value = self.mm_local(mm);
        crate::fast::open(&mut self.code, Access::StoreLow(low, value), local(self.block, addr), self.entry, self.bases);
        self.konst(0);
        self.op(Instruction::LocalGet(value));
        self.op(low.writing(at(abi::SCRATCH, 2)));
        self.transfer_with(addr, low.bytes(), place.before, place.step, place.after, (Self::mmx_clear_top, |tier: &mut Self| tier.mmx_done(op)));
        crate::fast::close(&mut self.code);
    }

    /// メモリの `addr` の `access` を読んで積む。
    ///
    /// # 契約
    /// - 前: 番地は計算してある @caller
    /// - 後: 速い経路で、外れたら import で読んで値を積む命令を足す。読めなければ `before` で Fault で抜ける
    /// - 変える: self
    ///
    /// 篩型で絞らない: 作用の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Access, Value, Instruction, Site) -> ())]
    fn mm_read(&mut self, access: Access, addr: Value, scratch: Instruction<'static>, place: Site) {
        crate::fast::open(&mut self.code, access, local(self.block, addr), self.entry, self.bases);
        self.op(Instruction::LocalGet(local(self.block, addr)));
        self.konst(access.bytes());
        self.op(Instruction::Call(Import::Load.index()));
        self.exit_if(place.before, place.step, Code::Fault);
        self.konst(0);
        self.op(scratch);
        crate::fast::close(&mut self.code);
    }

    /// 二つ目のオペランドの v128 の局所変数 (メモリなら読んで作業用の局所変数へ置く)。
    ///
    /// # 契約
    /// - 前: 番地は計算してある @caller
    /// - 後: MM の局所変数か、8 バイトを読んだ作業用の局所変数
    /// - 変える: self
    ///
    /// 篩型で絞らない: 局所変数の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Mm, Value, Site) -> u32)]
    fn mm_source(&mut self, src: Mm, addr: Value, place: Site) -> u32 {
        match src {
            Mm::Reg(reg) => self.mm_local(reg),
            Mm::Mem(_) => {
                self.mm_read(Access::LoadLow(Low::Eight), addr, Low::Eight.reading(at(abi::SCRATCH, 3)), place);
                let work = self.mm_work();
                self.op(Instruction::LocalSet(work));
                work
            }
        }
    }

    /// 積んだ v128 を MM`dst` にする。
    ///
    /// # 契約
    /// - 前: スタックの上に v128 がある @caller
    /// - 後: MM`dst` の局所変数へ置く命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u8) -> ())]
    fn mm_set(&mut self, dst: u8) {
        let target = self.mm_local(dst);
        self.op(Instruction::LocalSet(target));
    }

    /// 二つの v128 の局所変数を積む。
    ///
    /// # 契約
    /// - 後: a、b の順に積む命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> ())]
    fn mm_both(&mut self, a: u32, b: u32) {
        self.op(Instruction::LocalGet(a));
        self.op(Instruction::LocalGet(b));
    }

    /// 積んだ v128 を作業用の局所変数に置き、その 2 つを積む。
    ///
    /// # 契約
    /// - 前: スタックの上に v128 がある @caller
    /// - 後: 同じ v128 を二つ積む命令を足す
    /// - 変える: self.code
    fn mm_twice(&mut self) {
        let work = self.mm_work();
        self.op(Instruction::LocalTee(work));
        self.op(Instruction::LocalGet(work));
    }

    /// メモリへ書かない命令。
    ///
    /// # 契約
    /// - 前: 番地と読む汎用レジスタの値は計算してある @caller
    /// - 後: MM の局所変数か、作用の値を命令の結果にする命令を足す
    /// - 変える: self
    fn mm_compute(&mut self, op: Mmx, x: MmxStep, place: Site) {
        if let Some(fixed) = fixed(op) {
            self.op(Instruction::V128Const(match fixed {
                Fixed::Zeros => 0,
                Fixed::Ones => -1,
            }));
            if let Mmx::Int { dst, .. } | Mmx::Bits { dst, .. } = op {
                self.mm_set(dst);
            }
            return;
        }
        match op {
            Mmx::MoveToMm { mm, src } => {
                match src {
                    Place::Reg(_) => {
                        self.value(x.value);
                        self.op(Instruction::I64ExtendI32U);
                        self.op(Instruction::I64x2Splat);
                    }
                    Place::Mem(_) => self.mm_read(Access::LoadLow(Low::Four), x.addr, Low::Four.reading(at(abi::SCRATCH, 2)), place),
                }
                self.mm_set(mm);
            }
            Mmx::MoveFromMm { mm, dst: _ } => {
                self.op(Instruction::LocalGet(self.mm_local(mm)));
                self.op(Instruction::I32x4ExtractLane(0));
                self.yielded(place.k);
            }
            Mmx::Move { way: Way::Load, mm, other: Mm::Mem(_) } => {
                self.mm_read(Access::LoadLow(Low::Eight), x.addr, Low::Eight.reading(at(abi::SCRATCH, 3)), place);
                self.mm_set(mm);
            }
            Mmx::Move { way: Way::Load, mm: to, other: Mm::Reg(from) } | Mmx::Move { way: Way::Store, mm: from, other: Mm::Reg(to) } => {
                self.op(Instruction::LocalGet(self.mm_local(from)));
                self.mm_set(to);
            }
            Mmx::Int { op, lane, dst, src } => {
                let b = self.mm_source(src, x.addr, place);
                self.mm_both(self.mm_local(dst), b);
                if let Some(instruction) = single(op, lane) {
                    self.op(instruction);
                } else {
                    // 16 ビットの積の上位 16 ビット: 四つの 32 ビットの積の上位の半分を集める。
                    self.op(if op == Int::MulHigh { Instruction::I32x4ExtMulLowI16x8S } else { Instruction::I32x4ExtMulLowI16x8U });
                    self.mm_twice();
                    self.op(Instruction::I8x16Shuffle(HIGH_WORDS));
                }
                self.mm_set(dst);
            }
            Mmx::Bits { op, dst, src } => {
                let b = self.mm_source(src, x.addr, place);
                let a = self.mm_local(dst);
                // PANDN は !a & b で、Wasm の andnot は 一つ目 & !二つ目。
                if op == Bits::AndNot {
                    self.mm_both(b, a);
                } else {
                    self.mm_both(a, b);
                }
                self.op(match op {
                    Bits::And => Instruction::V128And,
                    Bits::AndNot => Instruction::V128AndNot,
                    Bits::Or => Instruction::V128Or,
                    Bits::Xor => Instruction::V128Xor,
                });
                self.mm_set(dst);
            }
            Mmx::Mix { op, dst, src } => {
                let b = self.mm_source(src, x.addr, place);
                self.mm_mix(op, self.mm_local(dst), b);
                self.mm_set(dst);
            }
            Mmx::Shift { op, lane, dst, count: MmCount::Imm(count) } => {
                self.mm_shift_by(op, lane, self.mm_local(dst), count);
                self.mm_set(dst);
            }
            Mmx::Shift { op, lane, dst, count: MmCount::Mm(src) } => {
                let count = self.mm_source(src, x.addr, place);
                self.mm_shift(op, lane, self.mm_local(dst), count);
                self.mm_set(dst);
            }
            Mmx::Shuffle { order, dst, src } => {
                let b = self.mm_source(src, x.addr, place);
                self.mm_both(b, b);
                self.op(Instruction::I8x16Shuffle(picked(order)));
                self.mm_set(dst);
            }
            Mmx::MoveMask { src, dst: _ } => {
                self.op(Instruction::LocalGet(self.mm_local(src)));
                self.op(Instruction::I8x16Bitmask);
                self.konst(0xFF);
                self.op(Instruction::I32And);
                self.yielded(place.k);
            }
            Mmx::ExtractWord { src, index, dst: _ } => {
                self.op(Instruction::LocalGet(self.mm_local(src)));
                self.op(Instruction::I16x8ExtractLaneU(index & 3));
                self.yielded(place.k);
            }
            Mmx::InsertWord { dst, src, index } => {
                self.op(Instruction::LocalGet(self.mm_local(dst)));
                match src {
                    Place::Reg(_) => self.value(x.value),
                    Place::Mem(_) => self.mm_read(Access::Load(Width::W16), x.addr, Instruction::I32Load16U(at(abi::SCRATCH, 1)), place),
                }
                self.op(Instruction::I16x8ReplaceLane(index & 3));
                self.mm_set(dst);
            }
            // EMMS は空きの印と TOP だけ (抜け道が書く)。
            Mmx::Empty => {}
            // メモリへ書く形は mm_write が書き、XMM に触れる命令と MASKMOVQ は持ち上げない (LiftedMmx が包まない)。
            Mmx::Move { way: Way::Store, other: Mm::Mem(_), .. } | Mmx::MaskedStore { .. } | Mmx::ToXmm { .. } | Mmx::FromXmm { .. } | Mmx::FromInts { .. } | Mmx::ToInts { .. } => {
                self.exit(place.before, place.step, Code::Interpret);
            }
        }
    }

    /// 欄を並べ替える・混ぜる・詰める演算の結果を積む。
    ///
    /// # 契約
    /// - 後: 局所変数 `a`・`b` の下位 64 ビットの MMX の演算 `op` の結果を下位 64 ビットに持つ v128 を積む命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 局所変数の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Mix, u32, u32) -> ())]
    fn mm_mix(&mut self, op: Mix, a: u32, b: u32) {
        self.mm_both(a, b);
        match op {
            Mix::UnpackLow(lane) => self.op(Instruction::I8x16Shuffle(interleaved(width(lane)))),
            // 上半分の欄は、下位 64 ビットどうしを交互に並べた 128 ビットの上位 64 ビット。
            Mix::UnpackHigh(lane) => {
                self.op(Instruction::I8x16Shuffle(interleaved(width(lane))));
                self.mm_twice();
                self.op(Instruction::I8x16Shuffle(UPPER));
            }
            // 二つの下位 64 ビットを続けてから詰める (結果の下位 64 ビットが一つ目、二つ目の順)。
            Mix::PackSigned(lane) => {
                self.op(Instruction::I8x16Shuffle(interleaved(8)));
                self.mm_twice();
                self.op(if matches!(lane, Lane::D) { Instruction::I16x8NarrowI32x4S } else { Instruction::I8x16NarrowI16x8S });
            }
            Mix::PackUnsigned => {
                self.op(Instruction::I8x16Shuffle(interleaved(8)));
                self.mm_twice();
                self.op(Instruction::I8x16NarrowI16x8U);
            }
            Mix::MulWide => self.op(Instruction::I64x2ExtMulLowI32x4U),
            Mix::MulAdd => self.op(Instruction::I32x4DotI16x8S),
            // |a - b| = max - min を二つずつ足し合わせ、下位の二つの 32 ビットの和を 64 ビットに 0 で広げる。
            Mix::SumAbsDiff => {
                self.op(Instruction::I8x16MaxU);
                self.mm_both(a, b);
                self.op(Instruction::I8x16MinU);
                self.op(Instruction::I8x16Sub);
                self.op(Instruction::I16x8ExtAddPairwiseI8x16U);
                self.op(Instruction::I32x4ExtAddPairwiseI16x8U);
                self.mm_twice();
                self.konst(32);
                self.op(Instruction::I64x2ShrU);
                self.op(Instruction::I32x4Add);
                self.op(Instruction::V128Const(0xFFFF_FFFF));
                self.op(Instruction::V128And);
            }
        }
    }

    /// 局所変数 `a` の欄を即値 `count` だけずらした結果を積む (欄の幅以上は、論理なら 0、算術なら符号で埋める)。
    ///
    /// # 契約
    /// - 後: ずらした v128 を積む命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 量はどの値でも (欄の幅と比べる)
    #[flux_rs::spec(fn(&mut Self, Shift, Lane, u32, u8) -> ())]
    fn mm_shift_by(&mut self, op: Shift, lane: Lane, a: u32, count: u8) {
        let (count, bits) = (u32::from(count), lane.bits());
        if count >= bits && op != Shift::Arithmetic {
            self.op(Instruction::V128Const(0));
            return;
        }
        self.op(Instruction::LocalGet(a));
        self.konst(count.min(bits.saturating_sub(1)));
        self.op(shifted(op, lane));
    }

    /// 局所変数 `a` の欄を、局所変数 `count` の下位 64 ビットの値だけずらした結果を積む (欄の幅以上は、論理なら 0、算術なら符号で
    /// 埋める)。
    ///
    /// # 契約
    /// - 後: ずらした v128 を積む命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 局所変数の番号はどの値でも (Wasm の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Shift, Lane, u32, u32) -> ())]
    fn mm_shift(&mut self, op: Shift, lane: Lane, a: u32, count: u32) {
        let within = [Instruction::LocalGet(count), Instruction::I64x2ExtractLane(0), Instruction::I64Const(i64::from(lane.bits())), Instruction::I64LtU];
        let amount = [Instruction::LocalGet(count), Instruction::I32x4ExtractLane(0)];
        self.op(Instruction::LocalGet(a));
        for instruction in amount {
            self.op(instruction);
        }
        if op == Shift::Arithmetic {
            self.konst(lane.bits().saturating_sub(1));
            for instruction in within {
                self.op(instruction);
            }
            self.op(Instruction::Select);
            self.op(shifted(op, lane));
        } else {
            self.op(shifted(op, lane));
            self.op(Instruction::V128Const(0));
            for instruction in within {
                self.op(instruction);
            }
            self.op(Instruction::Select);
        }
    }
}
