//! SSE・SSE2 の命令の持ち上げ: XMM は 32 ビットの欄ごとの作用 ([`Effect::XmmLoad`]・[`Effect::XmmStore`]) で
//! 読み書きし、8・16 バイトのメモリのオペランドは一つのアクセス ([`Effect::LoadWide`]・[`Effect::StoreWide`]) に
//! する。浮動小数点の演算と変換は [`Effect::Float`] (MXCSR と例外は sake-cpu の `Sse` と同じ意味)。
//!
//! 命令の中の順は、止まりうる作用 (読み出し・揃っていない番地の #GP・浮動小数点の作用) が先で、書く作用
//! (XMM の欄の書き込み・メモリへの書き込み) が後 ([`crate::ir::Block::well_formed`])。

use sake_isa::Alignment;
use sake_cpu::ieee::Size;
use sake_cpu::inst::sse::{Bits, Convert, Count, Float as FloatOp, Half, Lane, Lanes, Mix, Shift, Sse, Way, Xmm};
use sake_cpu::inst::Place;
use sake_cpu::{Flags, RegBits, Width};

use sake_num::{Absent, OrAbsent as _};
use super::Exec;
use crate::ir::{Arith, Bin, Effect, Float, Span, Value, Vector};

mod lanes;

mod operand;

/// 欄の大きさ `size` の 32 ビットの欄の数。
#[flux_rs::spec(fn(Size) -> usize{v: v == 1 || v == 2})]
const fn lanes_of(size: Size) -> usize {
    match size {
        Size::Single => 1,
        Size::Double => 2,
    }
}

/// 持ち上げる浮動小数点の演算 (スカラーとパック)。
const fn arith(op: FloatOp) -> Option<Arith> {
    match op {
        FloatOp::Add => Some(Arith::Add),
        FloatOp::Sub => Some(Arith::Sub),
        FloatOp::Mul => Some(Arith::Mul),
        FloatOp::Div => Some(Arith::Div),
        FloatOp::Sqrt => Some(Arith::Sqrt),
        FloatOp::Min => Some(Arith::Min),
        FloatOp::Max => Some(Arith::Max),
        FloatOp::Compare(predicate) => Some(Arith::Compare(predicate)),
        FloatOp::Rcp | FloatOp::Rsqrt => None,
    }
}

/// 持ち上げる SSE の命令か ([`crate::support::support`] と [`Exec::sse`] が同じ表を使う)。
///
/// # 契約
/// - 後: 128 ビット・スカラー・32 ビット・64 ビットの移動、MOVNTI、ビットの演算、スカラーとパックの ADD・SUB・MUL・DIV・SQRT・MIN・MAX・CMP、COMIS・UCOMIS、CVTSI2SS・CVTSI2SD・CVT(T)SS2SI・CVT(T)SD2SI、全ての欄の並びの変換と CVTSS2SD・CVTSD2SS、半分の移動、並べ替えと詰め込み (UNPCK・PUNPCK・PACK・PMULUDQ・PMADDWD・PSADBW)、並べ替え (SHUF・PSHUF)、シフト、欄ごとの整数の演算、MOVMSK・PMOVMSKB・PEXTRW・PINSRW、STMXCSR、PREFETCH なら真 @test(support_matches_what_the_lifter_does)
#[must_use]
pub const fn lifted(op: Sse) -> bool {
    match op {
        Sse::Move { .. }
        | Sse::MoveScalar { .. }
        | Sse::MoveToXmm { .. }
        | Sse::MoveFromXmm { .. }
        | Sse::MoveQuad { .. }
        | Sse::StoreInt { .. }
        | Sse::Bits { .. }
        | Sse::ConvertFromInt { .. }
        | Sse::ConvertToInt { .. }
        | Sse::Convert { .. }
        | Sse::Resize { .. }
        | Sse::MoveHalf { half: Half::LoadLow | Half::LoadHigh, .. }
        | Sse::MoveHalf { half: Half::StoreLow | Half::StoreHigh, other: Xmm::Mem(_), .. }
        | Sse::Int { .. }
        | Sse::Mix { .. }
        | Sse::CompareFlags { .. }
        | Sse::Shift { op: Shift::Left | Shift::Right, .. }
        | Sse::Shift { op: Shift::Arithmetic, lane: Lane::W | Lane::D, .. }
        | Sse::ShiftBytes { .. }
        | Sse::Shuffle { .. }
        | Sse::MoveMask { lane: Lane::B | Lane::D | Lane::Q, .. }
        | Sse::ExtractWord { .. }
        | Sse::InsertWord { .. }
        | Sse::StoreControl(_)
        | Sse::Hint => true,
        Sse::Float { op, lanes: Lanes::Ss | Lanes::Sd | Lanes::Ps | Lanes::Pd, .. } => arith(op).is_some(),
        Sse::MoveHalf { .. }
        | Sse::Shift { .. }
        | Sse::MoveMask { .. }
        | Sse::MaskedStore { .. }
        | Sse::LoadControl(_)
        | Sse::SaveAll(_)
        | Sse::RestoreAll(_)
        | Sse::Flush(_)
        | Sse::Sse3 { .. } => false,
    }
}

impl Exec<'_> {
    /// SSE の命令。持ち上げない命令なら `false`。
    ///
    /// # 契約
    /// - 後: `lifted(op)` の命令を参照実行器 (sake-cpu の exec::sse) と同じ意味で写して `true`。他は `false` (呼び出し側が作ったものを戻す) @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(sake-wasm::differential kinds::every_kind_of_instruction_runs_the_same_as_the_reference)
    pub(super) fn sse(&mut self, op: Sse) -> bool {
        if !lifted(op) {
            return false;
        }
        match op {
            Sse::Move { alignment, way, xmm, other } => {
                let (dst, src) = way.ends(xmm, other);
                let value = self.xmm_lanes(src, Span::Sixteen, alignment);
                self.put(dst, &value, alignment);
            }
            Sse::MoveScalar { size, way, xmm, other } => self.move_scalar(size, way, xmm, other),
            Sse::MoveToXmm { xmm, src } => {
                let value = self.read(Width::W32, src);
                let zero = self.b.c(0);
                self.xmm_write(xmm, &[value, zero, zero, zero]);
            }
            Sse::MoveFromXmm { dst, xmm } => {
                let value = self.xmm_load(xmm, 0);
                self.write(Width::W32, dst, value);
            }
            Sse::MoveQuad { way, xmm, other } => {
                let (dst, src) = way.ends(xmm, other);
                let mut lanes = self.xmm_lanes(src, Span::Eight, Alignment::Any);
                lanes.truncate(2);
                if let Xmm::Reg(_) = dst {
                    let zero = self.b.c(0);
                    lanes.resize(4, zero);
                }
                self.put(dst, &lanes, Alignment::Any);
            }
            Sse::StoreInt { dst, src } => {
                let value = self.old_part(src);
                self.write(Width::W32, Place::Mem(dst), value);
            }
            Sse::Bits { op, dst, src } => {
                let b = self.xmm_lanes(src, Span::Sixteen, Alignment::Sixteen);
                let a: alloc::vec::Vec<Value> = (0..4).map(|lane| self.xmm_load(dst, lane)).collect();
                let result: alloc::vec::Vec<Value> = a.iter().zip(&b).map(|(x, y)| self.bitwise(op, *x, *y)).collect();
                self.xmm_write(dst, &result);
            }
            Sse::Float { op, lanes, dst, src } => return self.arithmetic(op, lanes, dst, src),
            Sse::ConvertFromInt { size, dst, src } => {
                let value = self.read(Width::W32, src);
                self.b.effect(Effect::Float(Float::FromInt { size, dst, value }));
            }
            Sse::ConvertToInt { size, fraction, dst, src } => {
                let [low, high] = self.scalar_operand(size, src);
                let value = self.b.yielding(Effect::Float(Float::ToInt { size, fraction, low, high }));
                self.set_part(dst, value);
            }
            Sse::Convert { kind, dst, src } => self.convert(kind, dst, src),
            Sse::Resize { from, dst, src } => {
                let [low, high] = self.scalar_operand(from, src);
                self.b.effect(Effect::Float(Float::Resize { from, dst, low, high }));
            }
            Sse::MoveHalf { half, xmm, other } => return self.move_half(half, xmm, other),
            Sse::Int { op, lane, dst, src } => self.vector(Vector::Int(op, lane), dst, src, Span::Sixteen, Alignment::Sixteen),
            // 32・64 ビットの欄の並べ替えは、欄の移動だけで済む (スカラーの計算の前後に多い)。
            Sse::Mix { op: Mix::UnpackLow(lane @ (Lane::D | Lane::Q)), dst, src } => self.unpack(lane == Lane::Q, 0, dst, src),
            Sse::Mix { op: Mix::UnpackHigh(lane @ (Lane::D | Lane::Q)), dst, src } => self.unpack(lane == Lane::Q, 2, dst, src),
            Sse::Mix { op, dst, src } => self.vector(Vector::Mix(op), dst, src, Span::Sixteen, Alignment::Sixteen),
            Sse::Shift { op, lane, dst, count } => {
                let count = match count {
                    Count::Imm(count) => [self.b.c(u32::from(count)), self.b.c(0)],
                    // 量は下位の 64 ビットだけだが、メモリのオペランドは 16 バイトを読み、揃っていなければ #GP。
                    Count::Xmm(src) => {
                        let source = self.sse_source(src, Span::Sixteen, Alignment::Sixteen);
                        [self.source_lane(source, 0), self.source_lane(source, 1)]
                    }
                };
                self.b.effect(Effect::Float(Float::Shift { op, lane, dst, count }));
            }
            Sse::CompareFlags { size, signaling, a, b } => {
                let [low, high] = self.scalar_operand(size, b);
                let value = self.b.yielding(Effect::Float(Float::CompareFlags { size, signaling, a, low, high }));
                self.flags.set(self.b, Flags::STATUS, value);
            }
            Sse::ShiftBytes { left, dst, count } => self.shift_bytes(left, dst, count),
            Sse::Shuffle { kind, order, dst, src } => self.shuffle(kind, order, dst, src),
            Sse::MoveMask { lane, dst, src } => {
                let value = self.move_mask(lane, src);
                self.set_part(dst, value);
            }
            Sse::ExtractWord { dst, src, index } => {
                let value = self.xmm_load(src, (index & 7) >> 1);
                let word = if index & 1 == 0 { self.b.bin_c(Bin::And, value, 0xFFFF) } else { self.b.bin_c(Bin::Shr, value, 16) };
                self.set_part(dst, word);
            }
            Sse::InsertWord { dst, src, index } => {
                let word = self.read(Width::W16, src);
                self.insert_word(dst, index & 7, word);
            }
            Sse::StoreControl(mem) => {
                let value = self.b.yielding(Effect::Mxcsr);
                self.write(Width::W32, Place::Mem(mem), value);
            }
            // PREFETCH は何も読まず、何も変えない (番地が読めなくても失敗しない)。
            Sse::Hint => {}
            Sse::MaskedStore { .. }
            | Sse::LoadControl(_)
            | Sse::SaveAll(_)
            | Sse::RestoreAll(_)
            | Sse::Flush(_)
            | Sse::Sse3 { .. } => return false,
        }
        true
    }

    /// 浮動小数点の演算 (スカラーかパック)。持ち上げない演算なら `false`。
    ///
    /// # 契約
    /// - 後: 二つ目のオペランドを読む作用と計算の作用を足して `true`。RCP・RSQRT は何も足さず `false` @test(sse_blocks_match_the_reference)
    fn arithmetic(&mut self, op: FloatOp, lanes: Lanes, dst: RegBits, src: Xmm) -> bool {
        let size = lanes.size();
        let Some(op) = arith(op) else { return false };
        let float = match lanes {
            Lanes::Ss | Lanes::Sd => {
                let [low, high] = self.scalar_operand(size, src);
                Float::Scalar { op, size, dst, low, high }
            }
            // パックのメモリのオペランドは 16 バイトに揃っていなければ #GP。
            Lanes::Ps | Lanes::Pd => Float::Packed { op, size, dst, src: self.whole_operand(src, Span::Sixteen, Alignment::Sixteen) },
        };
        self.b.effect(Effect::Float(float));
        true
    }

    /// 二つの XMM の間の、欄の並びの変換 `kind`。
    ///
    /// # 契約
    /// - 後: 二つ目のオペランド (下の 64 ビットだけを読む変換のメモリは 8 バイトで、揃っていなくてよい) を読む作用と、変換の作用を足す @test(sse_blocks_match_the_reference)
    pub(super) fn convert(&mut self, kind: Convert, dst: RegBits, src: Xmm) {
        match kind {
            Convert::IntsToDoubles => {
                let source = self.sse_source(src, Span::Eight, Alignment::Any);
                let values = [self.source_lane(source, 0), self.source_lane(source, 1)];
                self.b.effect(Effect::Float(Float::FromInts { dst, values }));
            }
            Convert::Packed(Size::Single) => self.vector(Vector::Convert(kind), dst, src, Span::Eight, Alignment::Any),
            Convert::Packed(Size::Double) | Convert::IntsToSingles | Convert::SinglesToInts(_) | Convert::DoublesToInts(_) => self.vector(Vector::Convert(kind), dst, src, Span::Sixteen, Alignment::Sixteen),
        }
    }

    /// 128 ビットの演算 `op`: 二つ目のオペランドはメモリなら大きさ `span` (`alignment` が `Sixteen` なら番地が 16 の倍数でなければ #GP)。
    ///
    /// # 契約
    /// - 後: 二つ目のオペランドの四つの欄 (8 バイトの読み出しの上の二つは 0) を読む作用と、演算の作用を足す @test(sse_blocks_match_the_reference)
    pub(super) fn vector(&mut self, op: Vector, dst: RegBits, src: Xmm, span: Span, alignment: Alignment) {
        let src = self.whole_operand(src, span, alignment);
        self.b.effect(Effect::Float(Float::Vector { op, dst, src }));
    }

    /// MOVSS・MOVSD: 下の欄 (32 か 64 ビット) の移動。
    ///
    /// # 契約
    /// - 後: レジスタの間は下の欄だけを移し、メモリから読めば上の欄を 0 にする @test(lifted_blocks_and_their_rewrites_match_the_reference)
    fn move_scalar(&mut self, size: Size, way: Way, xmm: RegBits, other: Xmm) {
        let count = lanes_of(size);
        match (way, other) {
            // レジスタの間: 下の欄だけを移す。
            (_, Xmm::Reg(reg)) => {
                let (dst, src) = match way {
                    Way::Load => (xmm, reg),
                    Way::Store => (reg, xmm),
                };
                let lanes: [Value; 2] = [self.xmm_load(src, 0), self.xmm_load(src, 1)];
                self.xmm_write(dst, lanes.get(..count).absent(Absent::PastEnd, &[]));
            }
            // メモリから: 上の欄は 0。
            (Way::Load, Xmm::Mem(mem)) => {
                let [low, high] = self.scalar_operand(size, Xmm::Mem(mem));
                let zero = self.b.c(0);
                self.xmm_write(xmm, &[low, high, zero, zero]);
            }
            (Way::Store, Xmm::Mem(mem)) => {
                let lanes = [self.xmm_load(xmm, 0), self.xmm_load(xmm, 1)];
                self.put_mem(mem, lanes.get(..count).absent(Absent::PastEnd, &[]), Alignment::Any);
            }
        }
    }

    /// 128 ビットのビットの演算の一つの欄。
    fn bitwise(&mut self, op: Bits, a: Value, b: Value) -> Value {
        match op {
            Bits::And => self.b.bin(Bin::And, a, b),
            Bits::AndNot => {
                let not = self.b.bin_c(Bin::Xor, a, u32::MAX);
                self.b.bin(Bin::And, not, b)
            }
            Bits::Or => self.b.bin(Bin::Or, a, b),
            Bits::Xor => self.b.bin(Bin::Xor, a, b),
        }
    }
}
