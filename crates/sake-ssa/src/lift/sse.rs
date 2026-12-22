//! SSE・SSE2 の命令の持ち上げ: XMM は 32 ビットの欄ごとの作用 ([`Effect::XmmLoad`]・[`Effect::XmmStore`]) で
//! 読み書きし、8・16 バイトのメモリのオペランドは一つのアクセス ([`Effect::LoadWide`]・[`Effect::StoreWide`]) に
//! する。浮動小数点の演算と変換は [`Effect::Float`] (MXCSR と例外は sake-cpu の `Sse` と同じ意味)。
//!
//! 命令の中の順は、止まりうる作用 (読み出し・揃っていない番地の #GP・浮動小数点の作用) が先で、書く作用
//! (XMM の欄の書き込み・メモリへの書き込み) が後 ([`crate::ir::Block::well_formed`])。

use sake_cpu::ieee::Size;
use sake_cpu::inst::sse::{Bits, Convert, Count, Float as FloatOp, Half, Lane, Lanes, Mix, Shift, Sse, Vector, Way, Xmm};
use sake_cpu::inst::{MemRef, Place, Trap};
use sake_cpu::{Flags, RegBits, Width};

use super::Exec;
use crate::ir::{Arith, Bin, Chunk, Effect, Float, Span, Value};

mod lanes;

/// 欄の大きさ `size` の 32 ビットの欄の数。
///
/// # 契約
/// - 後: 単精度は 1、倍精度は 2 @flux
#[flux_rs::spec(fn(Size) -> usize{v: v == 1 || v == 2})]
const fn lanes_of(size: Size) -> usize {
    match size {
        Size::Single => 1,
        Size::Double => 2,
    }
}

/// 持ち上げる浮動小数点の演算 (スカラーとパック)。
///
/// # 契約
/// - 拒む: RCP・RSQRT (持ち上げない: 近似の値は CPU ごとに違う) なら `None`
/// - 後: ADD・SUB・MUL・DIV・SQRT・MIN・MAX・CMP ならその演算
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
        | Sse::Flush(_) => false,
    }
}

impl Exec<'_> {
    /// SSE の命令。持ち上げない命令なら `false`。
    ///
    /// # 契約
    /// - 後: `lifted(op)` の命令を参照実行器 (sake-cpu の exec::sse) と同じ意味で写して `true`。他は `false` (呼び出し側が作ったものを戻す) @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(sake-wasm::differential kinds::every_kind_of_instruction_runs_the_same_as_the_reference)
    /// - 変える: self.b, self.next, self.store
    pub(super) fn sse(&mut self, op: Sse) -> bool {
        if !lifted(op) {
            return false;
        }
        match op {
            Sse::Move { aligned, way, xmm, other } => {
                let (dst, src) = way.ends(xmm, other);
                let value = self.xmm_lanes(src, Span::Sixteen, aligned);
                self.put(dst, &value, aligned);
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
                let mut lanes = self.xmm_lanes(src, Span::Eight, false);
                lanes.truncate(2);
                if let Xmm::Reg(_) = dst {
                    let zero = self.b.c(0);
                    lanes.resize(4, zero);
                }
                self.put(dst, &lanes, false);
            }
            Sse::StoreInt { dst, src } => {
                let value = self.old_part(src);
                self.write(Width::W32, Place::Mem(dst), value);
            }
            Sse::Bits { op, dst, src } => {
                let b = self.xmm_lanes(src, Span::Sixteen, true);
                let a: alloc::vec::Vec<Value> = (0..4).map(|lane| self.xmm_load(dst, lane)).collect();
                let result: alloc::vec::Vec<Value> = a.iter().zip(&b).map(|(x, y)| self.bitwise(op, *x, *y)).collect();
                self.xmm_write(dst, &result);
            }
            Sse::Float { op, lanes, dst, src } => return self.arithmetic(op, lanes, dst, src),
            Sse::ConvertFromInt { size, dst, src } => {
                let value = self.read(Width::W32, src);
                self.b.effects.push(Effect::Float(Float::FromInt { size, dst, value }));
            }
            Sse::ConvertToInt { size, truncate, dst, src } => {
                let [low, high] = self.scalar_operand(size, src);
                let value = self.b.yielding(Effect::Float(Float::ToInt { size, truncate, low, high }));
                self.set_part(dst, value);
            }
            Sse::Convert { kind, dst, src } => self.convert(kind, dst, src),
            Sse::Resize { from, dst, src } => {
                let [low, high] = self.scalar_operand(from, src);
                self.b.effects.push(Effect::Float(Float::Resize { from, dst, low, high }));
            }
            Sse::MoveHalf { half, xmm, other } => return self.move_half(half, xmm, other),
            Sse::Int { op, lane, dst, src } => self.vector(Vector::Int(op, lane), dst, src, Span::Sixteen, true),
            // 32・64 ビットの欄の並べ替えは、欄の移動だけで済む (スカラーの計算の前後に多い)。
            Sse::Mix { op: Mix::UnpackLow(lane @ (Lane::D | Lane::Q)), dst, src } => self.unpack(lane == Lane::Q, 0, dst, src),
            Sse::Mix { op: Mix::UnpackHigh(lane @ (Lane::D | Lane::Q)), dst, src } => self.unpack(lane == Lane::Q, 2, dst, src),
            Sse::Mix { op, dst, src } => self.vector(Vector::Mix(op), dst, src, Span::Sixteen, true),
            Sse::Shift { op, lane, dst, count } => {
                let count = match count {
                    Count::Imm(count) => [self.b.c(u32::from(count)), self.b.c(0)],
                    // 量は下位の 64 ビットだけだが、メモリのオペランドは 16 バイトを読み、揃っていなければ #GP。
                    Count::Xmm(src) => {
                        let source = self.sse_source(src, Span::Sixteen, true);
                        [self.source_lane(source, 0), self.source_lane(source, 1)]
                    }
                };
                self.b.effects.push(Effect::Float(Float::Shift { op, lane, dst, count }));
            }
            Sse::CompareFlags { size, signaling, a, b } => {
                let [low, high] = self.scalar_operand(size, b);
                let value = self.b.yielding(Effect::Float(Float::CompareFlags { size, signaling, a, low, high }));
                self.status(Flags::STATUS, value);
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
            | Sse::Flush(_) => return false,
        }
        true
    }

    /// 浮動小数点の演算 (スカラーかパック)。持ち上げない演算なら `false`。
    ///
    /// # 契約
    /// - 後: 二つ目のオペランドを読む作用と計算の作用を足して `true`。RCP・RSQRT は何も足さず `false` @test(sse_blocks_match_the_reference)
    /// - 変える: self.b
    fn arithmetic(&mut self, op: FloatOp, lanes: Lanes, dst: RegBits, src: Xmm) -> bool {
        let size = lanes.size();
        let Some(op) = arith(op) else { return false };
        let float = match lanes {
            Lanes::Ss | Lanes::Sd => {
                let [low, high] = self.scalar_operand(size, src);
                Float::Scalar { op, size, dst, low, high }
            }
            // パックのメモリのオペランドは 16 バイトに揃っていなければ #GP。
            Lanes::Ps | Lanes::Pd => Float::Packed { op, size, dst, src: self.whole_operand(src, Span::Sixteen, true) },
        };
        self.b.effects.push(Effect::Float(float));
        true
    }

    /// 二つの XMM の間の、欄の並びの変換 `kind`。
    ///
    /// # 契約
    /// - 後: 二つ目のオペランド (下の 64 ビットだけを読む変換のメモリは 8 バイトで、揃っていなくてよい) を読む作用と、変換の作用を足す @test(sse_blocks_match_the_reference)
    /// - 変える: self.b
    fn convert(&mut self, kind: Convert, dst: RegBits, src: Xmm) {
        match kind {
            Convert::IntsToDoubles => {
                let source = self.sse_source(src, Span::Eight, false);
                let values = [self.source_lane(source, 0), self.source_lane(source, 1)];
                self.b.effects.push(Effect::Float(Float::FromInts { dst, values }));
            }
            Convert::Packed(Size::Single) => self.vector(Vector::Convert(kind), dst, src, Span::Eight, false),
            Convert::Packed(Size::Double) | Convert::IntsToSingles | Convert::SinglesToInts(_) | Convert::DoublesToInts(_) => self.vector(Vector::Convert(kind), dst, src, Span::Sixteen, true),
        }
    }

    /// 二つ目のオペランドの四つの 32 ビットの欄: メモリなら大きさ `span` (`aligned` なら番地が 16 の倍数でなければ #GP)。
    ///
    /// # 契約
    /// - 後: 四つの欄 (8 バイトの読み出しの上の二つは 0) を読む作用を足し、その値を返す @test(sse_blocks_match_the_reference)
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 値の番号はブロックごとの関係で、一つの値の篩型には書けない
    #[flux_rs::spec(fn(&mut Self, Xmm, Span, bool) -> [Value; 4])]
    fn whole_operand(&mut self, src: Xmm, span: Span, aligned: bool) -> [Value; 4] {
        let source = self.sse_source(src, span, aligned);
        [0, 1, 2, 3].map(|lane| self.source_lane(source, lane))
    }

    /// 128 ビットの演算 `op`: 二つ目のオペランドはメモリなら大きさ `span` (`aligned` なら番地が 16 の倍数でなければ #GP)。
    ///
    /// # 契約
    /// - 後: 二つ目のオペランドの四つの欄 (8 バイトの読み出しの上の二つは 0) を読む作用と、演算の作用を足す @test(sse_blocks_match_the_reference)
    /// - 変える: self.b
    fn vector(&mut self, op: Vector, dst: RegBits, src: Xmm, span: Span, aligned: bool) {
        let src = self.whole_operand(src, span, aligned);
        self.b.effects.push(Effect::Float(Float::Vector { op, dst, src }));
    }

    /// MOVSS・MOVSD: 下の欄 (32 か 64 ビット) の移動。
    ///
    /// # 契約
    /// - 後: レジスタの間は下の欄だけを移し、メモリから読めば上の欄を 0 にする @test(lifted_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b, self.store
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
                self.xmm_write(dst, lanes.get(..count).unwrap_or(&[]));
            }
            // メモリから: 上の欄は 0。
            (Way::Load, Xmm::Mem(mem)) => {
                let [low, high] = self.scalar_operand(size, Xmm::Mem(mem));
                let zero = self.b.c(0);
                self.xmm_write(xmm, &[low, high, zero, zero]);
            }
            (Way::Store, Xmm::Mem(mem)) => {
                let lanes = [self.xmm_load(xmm, 0), self.xmm_load(xmm, 1)];
                self.put_mem(mem, lanes.get(..count).unwrap_or(&[]), false);
            }
        }
    }

    /// 128 ビットのビットの演算の一つの欄。
    ///
    /// # 契約
    /// - 後: AND・ANDN (`!a & b`)・OR・XOR の値
    /// - 変える: self.b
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

    /// XMM `xmm` の命令の前の欄 `lane`。
    ///
    /// # 契約
    /// - 後: XMM の欄の読み出しの作用を足し、その値を返す
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 欄は任意の値 (作用の欄として残り、実行は下位 2 ビットを読む)
    #[flux_rs::spec(fn(&mut Self, xmm: RegBits, u8) -> Value)]
    fn xmm_load(&mut self, xmm: RegBits, lane: u8) -> Value {
        self.b.yielding(Effect::XmmLoad { xmm, lane })
    }

    /// XMM `xmm` の下の欄から順に `lanes` を書く (残りの欄はそのまま)。
    ///
    /// # 契約
    /// - 前: `lanes` は 4 つまで @caller
    /// - 後: 欄ごとの XMM の書き込みの作用を足す
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 欄の並びはどの長さも受け付ける (zip が短い方に合わせる)
    #[flux_rs::spec(fn(&mut Self, xmm: RegBits, &[Value]))]
    fn xmm_write(&mut self, xmm: RegBits, lanes: &[Value]) {
        self.xmm_write_from(xmm, 0, lanes);
    }

    /// XMM `xmm` の欄 `first` から順に `lanes` を書く (残りの欄はそのまま。欄 3 の先は書かない)。
    ///
    /// # 契約
    /// - 前: `first` と `lanes` の数の和は 4 まで @caller
    /// - 後: 欄ごとの XMM の書き込みの作用を足す
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 欄の並びはどの長さも受け付ける (zip が短い方に合わせる)
    #[flux_rs::spec(fn(&mut Self, xmm: RegBits, u8, &[Value]))]
    fn xmm_write_from(&mut self, xmm: RegBits, first: u8, lanes: &[Value]) {
        for (lane, value) in (first..4).zip(lanes) {
            self.b.effects.push(Effect::XmmStore { xmm, lane, value: *value });
        }
    }

    /// 大きさ `span` のメモリのオペランドの 32 ビットの欄。`aligned` なら番地が 16 の倍数でなければ #GP。
    ///
    /// # 契約
    /// - 後: (`aligned` なら 16 の倍数でないとき #GP の作用、) 広い読み出しと欄ごとの読み出しの作用を足し、欄の値を返す
    /// - 変える: self.b
    fn mem_lanes(&mut self, mem: MemRef, span: Span, aligned: bool) -> alloc::vec::Vec<Value> {
        let addr = self.address(self.old, mem);
        self.misaligned(addr, aligned);
        let at = self.b.effect(Effect::LoadWide { addr, span });
        (0..span.lanes()).map(|lane| self.b.yielding(Effect::LoadLane { of: at, lane })).collect()
    }

    /// `aligned` なら、番地 `addr` が 16 の倍数でなければ #GP の作用を足す。
    ///
    /// # 契約
    /// - 後: `aligned` なら `addr & 15` が 0 でなければ Protection の例外の作用を足す
    /// - 変える: self.b
    fn misaligned(&mut self, addr: Value, aligned: bool) {
        if aligned {
            let low = self.b.bin_c(Bin::And, addr, 15);
            self.b.trap(low, Trap::Protection);
        }
    }

    /// XMM かメモリの、大きさ `span` のオペランドの欄 (レジスタなら全ての欄の値を読み、`span` の欄の数だけ返す)。
    ///
    /// # 契約
    /// - 後: レジスタなら下から `span` の欄の数の XMM の欄の読み出し、メモリなら mem_lanes の値
    /// - 変える: self.b
    fn xmm_lanes(&mut self, src: Xmm, span: Span, aligned: bool) -> alloc::vec::Vec<Value> {
        match src {
            Xmm::Reg(reg) => (0..span.lanes()).map(|lane| self.xmm_load(reg, lane)).collect(),
            Xmm::Mem(mem) => self.mem_lanes(mem, span, aligned),
        }
    }

    /// スカラーの演算・変換の二つ目のオペランド (下位と上位の 32 ビット。単精度の上位は 0)。メモリなら大きさの分だけ読む。
    ///
    /// # 契約
    /// - 後: レジスタなら下の欄、メモリなら単精度は 4 バイトの読み出し、倍精度は 8 バイトの広い読み出しの値
    /// - 変える: self.b
    ///
    /// 篩型で絞らない: 値の番号はブロックごとの関係で、一つの値の篩型には書けない
    #[flux_rs::spec(fn(&mut Self, Size, Xmm) -> [Value; 2])]
    fn scalar_operand(&mut self, size: Size, src: Xmm) -> [Value; 2] {
        match (size, src) {
            (Size::Single, Xmm::Reg(reg)) => [self.xmm_load(reg, 0), self.b.c(0)],
            (Size::Single, Xmm::Mem(mem)) => [self.read(Width::W32, Place::Mem(mem)), self.b.c(0)],
            (Size::Double, Xmm::Reg(reg)) => [self.xmm_load(reg, 0), self.xmm_load(reg, 1)],
            (Size::Double, Xmm::Mem(mem)) => {
                let lanes = self.mem_lanes(mem, Span::Eight, false);
                let zero = self.b.c(0);
                [lanes.first().copied().unwrap_or(zero), lanes.get(1).copied().unwrap_or(zero)]
            }
        }
    }

    /// XMM かメモリへ書く: レジスタなら `lanes` の欄 (4 つ)、メモリなら `lanes` の欄の数 (2 か 4) の広い書き込み。
    ///
    /// # 契約
    /// - 前: レジスタなら `lanes` は 4 つ、メモリなら 2 つか 4 つ @caller
    /// - 後: レジスタなら XMM の書き込みの作用、メモリなら命令の書き込みを控える
    /// - 変える: self.b, self.store
    ///
    /// 篩型で絞らない: 欄の数の約束は呼ぶ側の文書 (並びはどの長さも受け付ける)
    #[flux_rs::spec(fn(&mut Self, Xmm, &[Value], bool))]
    fn put(&mut self, dst: Xmm, lanes: &[Value], aligned: bool) {
        match dst {
            Xmm::Reg(reg) => self.xmm_write(reg, lanes),
            Xmm::Mem(mem) => self.put_mem(mem, lanes, aligned),
        }
    }

    /// メモリへ `lanes` を書く: 一つなら 32 ビットの書き込み、二つか四つなら広い書き込み。`aligned` なら番地が
    /// 16 の倍数でなければ #GP。
    ///
    /// # 契約
    /// - 前: `lanes` は 1・2・4 つ @caller
    /// - 後: (`aligned` なら #GP の作用を足し、) 命令の書き込みを控える
    /// - 変える: self.b, self.store
    ///
    /// 篩型で絞らない: 欄の数の約束は呼ぶ側の文書。並びはどの長さも受け付け、長さで書き方を選ぶ
    #[flux_rs::spec(fn(&mut Self, MemRef, &[Value], bool))]
    fn put_mem(&mut self, mem: MemRef, lanes: &[Value], aligned: bool) {
        let addr = self.address(self.old, mem);
        self.misaligned(addr, aligned);
        self.store = Some(match *lanes {
            [a, b] => Effect::StoreWide { addr, chunk: Chunk::Eight([a, b]) },
            [a, b, c, d] => Effect::StoreWide { addr, chunk: Chunk::Sixteen([a, b, c, d]) },
            [value, ..] => Effect::Store { width: Width::W32, addr, value },
            [] => return,
        });
    }
}
