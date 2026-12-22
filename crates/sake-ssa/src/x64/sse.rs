//! SSE・SSE2 の整数・移動・並べ替えの命令の持ち上げ。XMM は 128 ビットの一つの値で、欄に分けない。
//!
//! 揃っていない番地は [`Effect::Leave`] で命令の前に戻し、参照実行器が例外にする。浮動小数点の計算・比較・変換は
//! [`super::float`] にある。近似の計算と、像を読み書きする命令は持ち上げない ([`lifted`])。

use sake_cpu::ieee::Size;
use sake_x64::inst::sse::{Binary, Half as Side, Lane, Shift, Sse, Way, Xmm};
use sake_x64::inst::{MemRef, Place};
use sake_x64::{RegRef, Width, XmmReg};

use sake_cpu::inst::sse::{Bits, Float, Int, Mix, Shuffle};

use crate::exact::Floats;
use crate::ir::vector::{Half, Middle, Packed, Short, Sign, Tiny, VectorBin, VectorUn};
use crate::ir::{Bin, Node, Value, V128};

use super::Effect;
use super::exec::Exec;

/// 持ち上げる命令か ([`super::lift::reach`] と [`Exec::sse`] が同じ表を使う)。
///
/// # 契約
/// - 後: 移動・ビットの演算・整数と浮動小数点 (近似を除く) の欄の演算・比較・変換・並べ替え・シフト・覆い・語の出し入れと、MXCSR の書き出し・FENCE・CLFLUSH なら真 @test(x64_blocks_and_their_rewrites_match_the_reference)
#[must_use]
pub const fn lifted(op: Sse) -> bool {
    match op {
        Sse::Binary { op, .. } => match op {
            Binary::Float(op, _) => !matches!(op, Float::Rcp | Float::Rsqrt),
            Binary::Bits(_) | Binary::Int(..) | Binary::Mix(_) | Binary::Shift(..) | Binary::Shuffle(..) | Binary::Resize(_) | Binary::Convert(_) => true,
        },
        Sse::Move { .. }
        | Sse::MoveScalar { .. }
        | Sse::MoveHalf { .. }
        | Sse::MoveQuad { .. }
        | Sse::FromInt { .. }
        | Sse::ToInt { .. }
        | Sse::Shift { .. }
        | Sse::ShiftBytes { .. }
        | Sse::MoveMask { .. }
        | Sse::ExtractWord { .. }
        | Sse::InsertWord { .. }
        | Sse::StoreControl(_)
        | Sse::CompareFlags { .. }
        | Sse::ConvertFromInt { .. }
        | Sse::ConvertToInt { .. }
        | Sse::Flush(_)
        | Sse::Fence => true,
        Sse::MaskedStore { .. } | Sse::SaveAll { .. } | Sse::RestoreAll { .. } | Sse::LoadControl(_) => false,
    }
}

/// 8・16 ビットの欄。
///
/// # 契約
/// - 拒む: 他の幅なら `None`
/// - 後: 同じ幅の欄
const fn tiny(lane: Lane) -> Option<Tiny> {
    match lane {
        Lane::B => Some(Tiny::B),
        Lane::W => Some(Tiny::W),
        Lane::D | Lane::Q => None,
    }
}

/// 8・16・32 ビットの欄。
///
/// # 契約
/// - 拒む: 64 ビットなら `None`
/// - 後: 同じ幅の欄
const fn short(lane: Lane) -> Option<Short> {
    match lane {
        Lane::B => Some(Short::B),
        Lane::W => Some(Short::W),
        Lane::D => Some(Short::D),
        Lane::Q => None,
    }
}

/// 倍精度なら 8、単精度なら 4。
///
/// # 契約
/// - 後: 大きさのバイト数 @flux
#[flux_rs::spec(fn(Size) -> u8{v: v == 4 || v == 8})]
const fn bytes(size: Size) -> u8 {
    match size {
        Size::Single => 4,
        Size::Double => 8,
    }
}

/// 番号 i ごとの `each(i)` を並べた、バイトの並べ替えの番号。
///
/// # 契約
/// - 後: 番号の列
///
/// 篩型で絞らない: 番号はどの値でも (32 バイトで回り込む)
#[flux_rs::spec(fn<F>(F) -> [u8; 16])]
fn order<F: Fn(u8) -> u8>(each: F) -> [u8; 16] {
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15].map(each)
}

/// 欄の並べ替え: 幅 `size` バイトの欄 i を、並べた 32 バイトの欄 `from(i)` から取る。
///
/// # 契約
/// - 後: バイトの番号の列
///
/// 篩型で絞らない: 欄の番号はどの値でも (32 バイトで回り込む)
#[flux_rs::spec(fn<F>(u8, F) -> [u8; 16])]
fn lanes<F: Fn(u8) -> u8>(size: u8, from: F) -> [u8; 16] {
    order(|at| {
        let (lane, byte) = (at.checked_div(size).unwrap_or(0), at.checked_rem(size).unwrap_or(0));
        from(lane).wrapping_mul(size).wrapping_add(byte)
    })
}

/// 欄 `lane` のバイト数。
///
/// # 契約
/// - 後: 1・2・4・8 @flux
#[flux_rs::spec(fn(Lane) -> u8{v: v == 1 || v == 2 || v == 4 || v == 8})]
const fn size(lane: Lane) -> u8 {
    match lane {
        Lane::B => 1,
        Lane::W => 2,
        Lane::D => 4,
        Lane::Q => 8,
    }
}

/// 二つの値の下の半分か上の半分の欄を、交互に並べる番号。
///
/// # 契約
/// - 後: 偶数の欄が一つ目、奇数の欄が二つ目の値の、半分の中の同じ番号の欄
///
/// 篩型で絞らない: 番号はどの値でも (32 バイトで回り込む)
#[flux_rs::spec(fn(Lane, bool) -> [u8; 16])]
fn unpack(lane: Lane, high: bool) -> [u8; 16] {
    let count = 16u8.checked_div(size(lane)).unwrap_or(1);
    let base = if high { count >> 1 } else { 0 };
    lanes(size(lane), |at| base.wrapping_add(at >> 1).wrapping_add(if at & 1 == 0 { 0 } else { count }))
}

/// SHUFPS・SHUFPD・PSHUFD・PSHUFLW・PSHUFHW の番号 (一つ目が `dst`、二つ目が `src`)。
///
/// # 契約
/// - 後: 参照実行器の並べ替えと同じ番号 @test(x64_blocks_and_their_rewrites_match_the_reference)
///
/// 篩型で絞らない: 即値はどの値でも
#[flux_rs::spec(fn(Shuffle, u8) -> [u8; 16])]
fn shuffle(kind: Shuffle, imm: u8) -> [u8; 16] {
    let pick = |at: u8| imm.wrapping_shr(u32::from(at & 3).wrapping_mul(2)) & 3;
    match kind {
        Shuffle::Singles => lanes(4, |at| pick(at).wrapping_add(if at < 2 { 0 } else { 4 })),
        Shuffle::Doubles => lanes(8, |at| if at == 0 { imm & 1 } else { (imm >> 1 & 1).wrapping_add(2) }),
        Shuffle::Dwords => lanes(4, |at| pick(at).wrapping_add(4)),
        Shuffle::LowWords => lanes(2, |at| if at < 4 { pick(at).wrapping_add(8) } else { at.wrapping_add(8) }),
        Shuffle::HighWords => lanes(2, |at| if at < 4 { at.wrapping_add(8) } else { pick(at).wrapping_add(12) }),
    }
}

impl Exec<'_> {
    /// # 契約
    /// - 後: `a op b` の値
    /// - 変える: self.b
    fn lanewise(&mut self, op: VectorBin, a: V128, b: V128) -> V128 {
        self.vector(Packed::Bin(op, [a, b]))
    }

    /// 半分 (一語)。
    ///
    /// # 契約
    /// - 後: `value` の `half` の 64 ビット
    /// - 変える: self.b
    fn half(&mut self, value: V128, half: Half) -> Value {
        self.b.push(Node::Packed(Packed::Half(value, half)))
    }

    /// 命令の前の XMM (XMM を書く前に読む)。
    ///
    /// # 契約
    /// - 前: この命令はまだ XMM を書いていない @caller
    /// - 後: `reg` の値
    pub(super) fn xmm(&self, reg: XmmReg) -> V128 {
        self.xmm.get(usize::from(reg.number())).copied().unwrap_or(V128(Value(u32::MAX)))
    }

    /// # 契約
    /// - 後: `reg` を `value` にする
    /// - 変える: self.xmm
    fn set_xmm(&mut self, reg: XmmReg, value: V128) {
        if let Some(slot) = self.xmm.get_mut(usize::from(reg.number())) {
            *slot = value;
        }
    }

    /// 16 バイトのアクセスの番地。
    ///
    /// # 契約
    /// - 後: 番地。`aligned` なら、16 の倍数でないとき命令を完了させない作用を足す
    /// - 変える: self.b
    fn wide_address(&mut self, mem: MemRef, aligned: bool) -> Value {
        let addr = self.address(self.old, mem);
        if aligned { self.on_sixteen(addr) } else { addr }
    }

    /// 16 の倍数の番地。
    ///
    /// # 契約
    /// - 後: `addr` のまま。16 の倍数でないとき命令を完了させない作用を足す
    /// - 変える: self.b
    fn on_sixteen(&mut self, addr: Value) -> Value {
        let when = self.b.bin_n(Bin::And, addr, 15);
        self.b.effect(Effect::Leave { when });
        addr
    }

    /// 128 ビットのオペランド。
    ///
    /// # 契約
    /// - 後: レジスタかメモリの 16 バイト
    /// - 変える: self.b
    pub(super) fn whole(&mut self, src: Xmm, aligned: bool) -> V128 {
        match src {
            Xmm::Reg(reg) => self.xmm(reg),
            Xmm::Mem(mem) => {
                let addr = self.wide_address(mem, aligned);
                V128(self.b.yielding(Effect::LoadVector { addr }))
            }
        }
    }

    /// 一語 `low` を下位に、0 を上位に置いた値。
    ///
    /// # 契約
    /// - 後: 0 で広げた 128 ビットの値
    /// - 変える: self.b
    fn zero_extended(&mut self, low: Value) -> V128 {
        let zero = self.b.c(0);
        self.vector(Packed::Join([low, zero]))
    }

    /// 下位の 64 ビットのオペランド。
    ///
    /// # 契約
    /// - 後: レジスタの下位の 64 ビットか、メモリの 8 バイト
    /// - 変える: self.b
    fn quad(&mut self, src: Xmm) -> Value {
        match src {
            Xmm::Reg(reg) => {
                let whole = self.xmm(reg);
                self.half(whole, Half::Low)
            }
            Xmm::Mem(mem) => self.read(Width::W64, Place::Mem(mem)),
        }
    }

    /// SSE の命令。持ち上げない命令なら `false`。
    ///
    /// # 契約
    /// - 後: 持ち上げる命令 ([`lifted`]) を参照実行器 (sake-x64 の exec::sse) と同じ意味で写して `true`。他は `false` (呼び出し側が作ったものを戻す) @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
    pub(super) fn sse(&mut self, op: Sse) -> bool {
        match op {
            Sse::Move { aligned, way: Way::Load, xmm, other } => {
                let value = self.whole(other, aligned);
                self.set_xmm(xmm, value);
            }
            Sse::Move { aligned, way: Way::Store, xmm, other } => {
                let value = self.xmm(xmm);
                match other {
                    Xmm::Reg(dst) => self.set_xmm(dst, value),
                    Xmm::Mem(mem) => {
                        let addr = self.wide_address(mem, aligned);
                        self.store = Some(Effect::StoreVector { addr, value });
                    }
                }
            }
            Sse::MoveScalar { size, way, xmm, other } => self.move_scalar(size, way, xmm, other),
            Sse::MoveHalf { half, xmm, other } => self.move_half(half, xmm, other),
            Sse::MoveQuad { way: Way::Load, xmm, other } => {
                let low = self.quad(other);
                let value = self.zero_extended(low);
                self.set_xmm(xmm, value);
            }
            Sse::MoveQuad { way: Way::Store, xmm, other } => {
                let whole = self.xmm(xmm);
                let low = self.half(whole, Half::Low);
                match other {
                    Xmm::Reg(dst) => {
                        let value = self.zero_extended(low);
                        self.set_xmm(dst, value);
                    }
                    Xmm::Mem(mem) => self.write(Width::W64, Place::Mem(mem), low),
                }
            }
            Sse::FromInt { width, xmm, src } => {
                let low = self.read(width, src);
                let value = self.zero_extended(low);
                self.set_xmm(xmm, value);
            }
            Sse::ToInt { width, dst, xmm } => {
                let whole = self.xmm(xmm);
                let low = self.half(whole, Half::Low);
                self.write(width, dst, low);
            }
            Sse::Binary { op: Binary::Float(op, lanes), dst, src } => {
                let Some(value) = self.float_op(op, lanes, dst, src) else { return false };
                self.set_xmm(dst, value);
            }
            Sse::Binary { op: Binary::Resize(from), dst, src } => {
                let value = self.resize(from, dst, src);
                self.set_xmm(dst, value);
            }
            Sse::Binary { op: Binary::Convert(kind), dst, src } => {
                let value = self.convert(kind, src);
                self.set_xmm(dst, value);
            }
            Sse::CompareFlags { size, signaling: _, a, b } => self.compare_flags(size, a, b),
            Sse::ConvertFromInt { size, width, dst, src } => {
                let value = self.from_int(size, width, dst, src);
                self.set_xmm(dst, value);
            }
            Sse::ConvertToInt { size, truncate, width, dst, src } => self.to_int(size, truncate, width, dst, src),
            Sse::Binary { op, dst, src } => {
                let b = self.whole(src, true);
                let a = self.xmm(dst);
                let Some(value) = self.binary(op, a, b) else { return false };
                self.set_xmm(dst, value);
            }
            Sse::Shift { op, lane, dst, count } => {
                let by = self.b.c(u64::from(count));
                let a = self.xmm(dst);
                let value = self.shifted(op, lane, a, by);
                self.set_xmm(dst, value);
            }
            Sse::ShiftBytes { left, dst, count } => {
                let a = self.xmm(dst);
                let zero = self.vector(Packed::Const([0, 0]));
                // 二つ目の値は 0 なので、外へ出た所は 16 番のバイト。
                let from = order(|at| if left { at.checked_sub(count).unwrap_or(16) } else { at.saturating_add(count).min(16) });
                let value = self.vector(Packed::Shuffle([a, zero], from));
                self.set_xmm(dst, value);
            }
            Sse::MoveMask { lane, dst, src } => {
                let whole = self.xmm(src);
                let value = self.b.push(Node::Packed(Packed::Mask(lane, whole)));
                self.next.set(dst, value);
            }
            Sse::ExtractWord { dst, src, index } => {
                let whole = self.xmm(src);
                let half = self.half(whole, if index & 4 == 0 { Half::Low } else { Half::High });
                let down = self.b.bin_n(Bin::Shr, half, u32::from(index & 3).wrapping_mul(16));
                let value = self.b.bin_c(Bin::And, down, Width::W16.mask());
                self.set_part(Width::W64, RegRef::Low(dst), value);
            }
            Sse::InsertWord { dst, src, index } => {
                let word = self.read(Width::W16, src);
                let whole = self.xmm(dst);
                let all = self.vector(Packed::Splat(Lane::W, word));
                let value = self.vector(Packed::Shuffle([whole, all], lanes(2, |at| if at == index & 7 { at.wrapping_add(8) } else { at })));
                self.set_xmm(dst, value);
            }
            Sse::StoreControl(mem) => self.write(Width::W32, Place::Mem(mem), self.mxcsr),
            Sse::Flush(mem) => {
                self.read(Width::W8, Place::Mem(mem));
            }
            Sse::Fence => {}
            Sse::MaskedStore { .. } | Sse::SaveAll { .. } | Sse::RestoreAll { .. } | Sse::LoadControl(_) => return false,
        }
        true
    }

    /// MOVSS・MOVSD: レジスタの間は最下位の欄だけを移し、メモリから読めば上を 0 にする。
    ///
    /// # 契約
    /// - 後: 参照実行器の move_scalar と同じ @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b, self.xmm, self.store, self.next
    fn move_scalar(&mut self, size: Size, way: Way, xmm: XmmReg, other: Xmm) {
        let width = match size {
            Size::Single => Width::W32,
            Size::Double => Width::W64,
        };
        match (way, other) {
            (Way::Load, Xmm::Reg(from)) => self.merge(size, xmm, from),
            (Way::Store, Xmm::Reg(to)) => self.merge(size, to, xmm),
            (Way::Load, Xmm::Mem(mem)) => {
                let low = self.read(width, Place::Mem(mem));
                let value = self.zero_extended(low);
                self.set_xmm(xmm, value);
            }
            (Way::Store, Xmm::Mem(mem)) => {
                let whole = self.xmm(xmm);
                let low = self.half(whole, Half::Low);
                self.write(width, Place::Mem(mem), low);
            }
        }
    }

    /// # 契約
    /// - 後: `dst` の最下位の欄だけを `src` の最下位の欄にする
    /// - 変える: self.b, self.xmm
    fn merge(&mut self, size: Size, dst: XmmReg, src: XmmReg) {
        let value = self.lowest_from(size, self.xmm(dst), self.xmm(src));
        self.set_xmm(dst, value);
    }

    /// `old` の最下位の欄だけを `new` の最下位の欄にした値。
    ///
    /// # 契約
    /// - 後: 大きさ `size` の最下位の欄が `new`、他が `old` の値
    /// - 変える: self.b
    pub(super) fn lowest_from(&mut self, size: Size, old: V128, new: V128) -> V128 {
        let low = bytes(size);
        self.vector(Packed::Shuffle([old, new], order(|at| if at < low { at.wrapping_add(16) } else { at })))
    }

    /// MOVLPS・MOVHPS・MOVLPD・MOVHPD・MOVHLPS・MOVLHPS。
    ///
    /// # 契約
    /// - 後: 参照実行器の move_half と同じ @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b, self.xmm, self.store, self.next
    fn move_half(&mut self, half: Side, xmm: XmmReg, other: Xmm) {
        let old = self.xmm(xmm);
        let value = match (half, other) {
            (Side::StoreLow | Side::StoreHigh, _) => {
                let value = self.half(old, if half == Side::StoreLow { Half::Low } else { Half::High });
                if let Xmm::Mem(mem) = other {
                    self.write(Width::W64, Place::Mem(mem), value);
                }
                return;
            }
            // MOVHLPS は相手の上位を下位へ、MOVLHPS は相手の下位を上位へ。
            (Side::LoadLow, Xmm::Reg(src)) => Packed::Shuffle([old, self.xmm(src)], lanes(8, |at| if at == 0 { 3 } else { 1 })),
            (Side::LoadHigh, Xmm::Reg(src)) => Packed::Shuffle([old, self.xmm(src)], lanes(8, |at| at.wrapping_mul(2))),
            (Side::LoadLow, Xmm::Mem(mem)) => {
                let low = self.read(Width::W64, Place::Mem(mem));
                Packed::Join([low, self.half(old, Half::High)])
            }
            (Side::LoadHigh, Xmm::Mem(mem)) => {
                let high = self.read(Width::W64, Place::Mem(mem));
                Packed::Join([self.half(old, Half::Low), high])
            }
        };
        let value = self.vector(value);
        self.set_xmm(xmm, value);
    }

    /// 全ての欄を `by` (64 ビット、欄の幅以上なら論理は 0、算術は符号) だけずらした値。
    ///
    /// # 契約
    /// - 後: 参照実行器の欄のシフトと同じ値 @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b
    fn shifted(&mut self, op: Shift, lane: Lane, a: V128, by: Value) -> V128 {
        let bits = lane.bits();
        let fits = self.b.bin_n(Bin::Ult, by, bits);
        if op == Shift::Arithmetic {
            let most = self.b.c(u64::from(bits.wrapping_sub(1)));
            let by = self.b.select(fits, by, most);
            return self.vector(Packed::Shift(op, lane, a, by));
        }
        let moved = self.vector(Packed::Shift(op, lane, a, by));
        let zero = self.b.c(0);
        let kept = self.b.bin(Bin::Sub, zero, fits);
        let mask = self.vector(Packed::Splat(Lane::Q, kept));
        self.lanewise(VectorBin::And, moved, mask)
    }

    /// 二つの XMM の演算。
    ///
    /// # 契約
    /// - 拒む: 浮動小数点の演算 ([`super::float`] が写す) と、SSE2 に無い幅の組なら `None`
    /// - 後: 参照実行器の演算と同じ値 @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b
    fn binary(&mut self, op: Binary, a: V128, b: V128) -> Option<V128> {
        Some(match op {
            Binary::Bits(Bits::And) => self.lanewise(VectorBin::And, a, b),
            Binary::Bits(Bits::AndNot) => self.lanewise(VectorBin::AndNot, b, a),
            Binary::Bits(Bits::Or) => self.lanewise(VectorBin::Or, a, b),
            Binary::Bits(Bits::Xor) => self.lanewise(VectorBin::Xor, a, b),
            Binary::Int(op, lane) => return self.int(op, lane, a, b),
            Binary::Mix(op) => return self.mix(op, a, b),
            Binary::Shift(op, lane) => {
                let by = self.half(b, Half::Low);
                self.shifted(op, lane, a, by)
            }
            Binary::Shuffle(kind, imm) => self.vector(Packed::Shuffle([a, b], shuffle(kind, imm))),
            Binary::Float(..) | Binary::Resize(_) | Binary::Convert(_) => return None,
        })
    }

    /// 欄ごとの整数の演算。
    ///
    /// # 契約
    /// - 拒む: SSE2 に無い幅の組なら `None`
    /// - 後: 参照実行器の欄の演算と同じ値 @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b
    fn int(&mut self, op: Int, lane: Lane, a: V128, b: V128) -> Option<V128> {
        let op = match op {
            Int::Add => VectorBin::Add(lane),
            Int::Sub => VectorBin::Sub(lane),
            Int::AddSigned => VectorBin::AddClamped(Sign::Signed, tiny(lane)?),
            Int::AddUnsigned => VectorBin::AddClamped(Sign::Unsigned, tiny(lane)?),
            Int::SubSigned => VectorBin::SubClamped(Sign::Signed, tiny(lane)?),
            Int::SubUnsigned => VectorBin::SubClamped(Sign::Unsigned, tiny(lane)?),
            Int::Equal => VectorBin::Equal(lane),
            Int::Greater => VectorBin::Greater(lane),
            Int::MulLow if lane == Lane::W => VectorBin::MulWord,
            Int::MulHigh if lane == Lane::W => return Some(self.high_words(Sign::Signed, a, b)),
            Int::MulHighUnsigned if lane == Lane::W => return Some(self.high_words(Sign::Unsigned, a, b)),
            Int::MulLow | Int::MulHigh | Int::MulHighUnsigned => return None,
            Int::Average => VectorBin::Average(tiny(lane)?),
            Int::MinUnsigned => VectorBin::Min(Sign::Unsigned, short(lane)?),
            Int::MaxUnsigned => VectorBin::Max(Sign::Unsigned, short(lane)?),
            Int::MinSigned => VectorBin::Min(Sign::Signed, short(lane)?),
            Int::MaxSigned => VectorBin::Max(Sign::Signed, short(lane)?),
        };
        Some(self.lanewise(op, a, b))
    }

    /// 16 ビットの欄の積の上位 (PMULHW・PMULHUW)。
    ///
    /// # 契約
    /// - 後: 欄ごとの 32 ビットの積の上の 16 ビット
    /// - 変える: self.b
    fn high_words(&mut self, sign: Sign, a: V128, b: V128) -> V128 {
        let low = self.lanewise(VectorBin::MulLong(sign, Half::Low, Short::W), a, b);
        let high = self.lanewise(VectorBin::MulLong(sign, Half::High, Short::W), a, b);
        self.vector(Packed::Shuffle([low, high], lanes(2, |at| at.wrapping_mul(2).wrapping_add(1))))
    }

    /// 欄をまたぐ整数の演算。
    ///
    /// # 契約
    /// - 拒む: SSE2 に無い幅の組なら `None`
    /// - 後: 参照実行器の演算と同じ値 @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self.b
    fn mix(&mut self, op: Mix, a: V128, b: V128) -> Option<V128> {
        Some(match op {
            Mix::UnpackLow(lane) => self.vector(Packed::Shuffle([a, b], unpack(lane, false))),
            Mix::UnpackHigh(lane) => self.vector(Packed::Shuffle([a, b], unpack(lane, true))),
            Mix::PackSigned(Lane::W) => self.lanewise(VectorBin::Narrow(Sign::Signed, Middle::W), a, b),
            Mix::PackSigned(Lane::D) => self.lanewise(VectorBin::Narrow(Sign::Signed, Middle::D), a, b),
            Mix::PackSigned(Lane::B | Lane::Q) => return None,
            Mix::PackUnsigned => self.lanewise(VectorBin::Narrow(Sign::Unsigned, Middle::W), a, b),
            Mix::MulWide => {
                // 偶数の 32 ビットの欄を下位の半分へ寄せてから、広い積を作る。
                let even = lanes(4, |at| at.wrapping_mul(2) & 3);
                let a = self.vector(Packed::Shuffle([a, a], even));
                let b = self.vector(Packed::Shuffle([b, b], even));
                self.lanewise(VectorBin::MulLong(Sign::Unsigned, Half::Low, Short::D), a, b)
            }
            Mix::MulAdd => self.lanewise(VectorBin::MulAdd, a, b),
            Mix::SumAbsDiff => {
                let most = self.lanewise(VectorBin::Max(Sign::Unsigned, Short::B), a, b);
                let least = self.lanewise(VectorBin::Min(Sign::Unsigned, Short::B), a, b);
                let apart = self.lanewise(VectorBin::Sub(Lane::B), most, least);
                let words = self.vector(Packed::Un(VectorUn::AddPairs(Sign::Unsigned, Tiny::B), apart));
                let dwords = self.vector(Packed::Un(VectorUn::AddPairs(Sign::Unsigned, Tiny::W), words));
                let by = self.b.c(32);
                let high = self.vector(Packed::Shift(Shift::Right, Lane::Q, dwords, by));
                let mask = self.vector(Packed::Const([0xFFFF_FFFF; 2]));
                let low = self.lanewise(VectorBin::And, dwords, mask);
                self.lanewise(VectorBin::Add(Lane::Q), low, high)
            }
        })
    }
}
