//! SSE・SSE2 の整数・移動・並べ替えの命令の持ち上げ。XMM は 128 ビットの一つの値で、欄に分けない。
//!
//! 揃っていない番地は [`Effect::Leave`] で命令の前に戻し、参照実行器が例外にする。浮動小数点の計算・比較・変換は
//! [`super::float`] にある。近似の計算と、像を読み書きする命令は持ち上げない ([`lifted`])。

use sake_isa::Alignment;
use sake_num::{Absent, OrAbsent as _};
use sake_x64::inst::sse::{Binary, Sse, Way, Xmm};
use sake_cpu::inst::sse::Extended;
use sake_x64::inst::Place;
use sake_x64::{RegRef, Width, XmmReg};

use sake_cpu::inst::sse::Float;

use crate::exact::Floats;
use crate::ir::vector::{Half, Packed};
use crate::ir::{Bin, Node, Value, V128};

use super::Effect;
use super::exec::Exec;

mod bytes;
mod ciphers;
use self::bytes::{tiny, short, bytes, order, lanes, unpack, shuffle};
mod moves;
mod lanewise;
mod rearrange;

/// 持ち上げる命令か ([`super::lift::reach`] と [`Exec::sse`] が同じ表を使う)。
///
/// # 契約
/// - 後: 移動・ビットの演算・整数と浮動小数点 (近似を除く) の欄の演算・比較・変換・並べ替え・シフト・覆い・語の出し入れと、MXCSR の書き出し・FENCE・CLFLUSH、PSHUFB・PALIGNR・AES-NI・PCLMULQDQ なら真 @test(x64_blocks_and_their_rewrites_match_the_reference)
#[must_use]
pub const fn lifted(op: Sse) -> bool {
    match op {
        Sse::Binary { op, .. } => match op {
            Binary::Float(op, _) => !matches!(op, Float::Rcp | Float::Rsqrt),
            Binary::Bits(_) | Binary::Int(..) | Binary::Mix(_) | Binary::Shift(..) | Binary::Shuffle(..) | Binary::Resize(_) | Binary::Convert(_) => true,
            Binary::Sse3(_) => false,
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
        | Sse::Insert { .. }
        | Sse::StoreControl(_)
        | Sse::CompareFlags { .. }
        | Sse::ConvertFromInt { .. }
        | Sse::ConvertToInt { .. }
        | Sse::Flush(_)
        | Sse::Fence => true,
        Sse::Extended { op, .. } => matches!(op, Extended::ShuffleBytes | Extended::AlignRight(_) | Extended::AesRound { .. } | Extended::AesInverseMix | Extended::AesKeyAssist(_) | Extended::CarrylessMultiply(_)),
        Sse::Extract { .. }
        | Sse::BlendBySign { .. }
        | Sse::Round { .. }
        | Sse::DotProduct { .. }
        | Sse::Test { .. }
        | Sse::CompareStrings(_)
        | Sse::MaskedStore { .. }
        | Sse::SaveAll { .. }
        | Sse::RestoreAll { .. }
        | Sse::LoadControl(_) => false,
    }
}

impl Exec<'_> {
    /// 命令の前の XMM (XMM を書く前に読む)。
    pub(super) fn xmm(&self, reg: XmmReg) -> V128 {
        self.xmm.get(usize::from(reg.number())).copied().absent(Absent::PastEnd, V128(Value(u32::MAX)))
    }

    /// `reg` を `value` にする。
    fn set_xmm(&mut self, reg: XmmReg, value: V128) {
        if let Some(slot) = self.xmm.get_mut(usize::from(reg.number())) {
            *slot = value;
        }
    }

    /// SSE の命令。持ち上げない命令なら `false`。
    ///
    /// # 契約
    /// - 後: 持ち上げる命令 ([`lifted`]) を参照実行器 (sake-x64 の exec::sse) と同じ意味で写して `true`。他は `false` (呼び出し側が作ったものを戻す) @test(x64_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn sse(&mut self, op: Sse) -> bool {
        match op {
            Sse::Move { alignment, way: Way::Load, xmm, other } => {
                let value = self.whole(other, alignment);
                self.set_xmm(xmm, value);
            }
            Sse::Move { alignment, way: Way::Store, xmm, other } => {
                let value = self.xmm(xmm);
                match other {
                    Xmm::Reg(dst) => self.set_xmm(dst, value),
                    Xmm::Mem(mem) => {
                        let addr = self.wide_address(mem, alignment);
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
                let value = self.float_from_int(size, width, dst, src);
                self.set_xmm(dst, value);
            }
            Sse::ConvertToInt { size, fraction, width, dst, src } => self.float_to_int(size, fraction, width, dst, src),
            Sse::Binary { op, dst, src } => {
                let b = self.whole(src, Alignment::Sixteen);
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
                let from = order(|at| if left { at.checked_sub(count).absent(Absent::OutOfRange, 16) } else { at.saturating_add(count).min(16) });
                let value = self.vector(Packed::Shuffle([a, zero], from));
                self.set_xmm(dst, value);
            }
            Sse::MoveMask { lane, dst, src } => {
                let whole = self.xmm(src);
                let value = self.b.intern(Node::Packed(Packed::Mask(lane, whole)));
                self.next.set(dst, value);
            }
            Sse::ExtractWord { dst, src, index } => {
                let whole = self.xmm(src);
                let half = self.half(whole, if index & 4 == 0 { Half::Low } else { Half::High });
                let down = self.b.bin_n(Bin::Shr, half, u32::from(index & 3).wrapping_mul(16));
                let value = self.b.bin_c(Bin::And, down, Width::W16.mask());
                self.set_part(Width::W64, RegRef::Low(dst), value);
            }
            Sse::Insert { lane, dst, src, index } => self.insert(lane, dst, src, index),
            Sse::StoreControl(mem) => self.write(Width::W32, Place::Mem(mem), self.mxcsr),
            Sse::Flush(mem) => {
                self.read(Width::W8, Place::Mem(mem));
            }
            Sse::Fence => {}
            Sse::Extended { op: Extended::ShuffleBytes, dst, src } => self.shuffle_bytes(dst, src),
            Sse::Extended { op: Extended::AlignRight(count), dst, src } => self.align_right(count, dst, src),
            Sse::Extended { op: Extended::AesRound { decrypting, last }, dst, src } => self.aes_round(decrypting, last, dst, src),
            Sse::Extended { op: Extended::AesInverseMix, dst, src } => self.aes_inverse_mix(dst, src),
            Sse::Extended { op: Extended::AesKeyAssist(constant), dst, src } => self.aes_key_assist(constant, dst, src),
            Sse::Extended { op: Extended::CarrylessMultiply(select), dst, src } => self.carryless_multiply(select, dst, src),
            Sse::Extended { .. }
            | Sse::Extract { .. }
            | Sse::BlendBySign { .. }
            | Sse::Round { .. }
            | Sse::DotProduct { .. }
            | Sse::Test { .. }
            | Sse::CompareStrings(_)
            | Sse::MaskedStore { .. }
            | Sse::SaveAll { .. }
            | Sse::RestoreAll { .. }
            | Sse::LoadControl(_) => return false,
        }
        true
    }
}

#[cfg(test)]
mod advertised {
    use sake_x64::decode::decode;
    use sake_x64::exec::cpuid::{Subleaf, leaf};
    use sake_x64::inst::Op;

    use super::lifted;

    /// CPUID に出した拡張は、配布物が選んで使う。翻訳に載っていない命令は一つごとに参照実行器へ戻り、出さないより遅くなるので、
    /// SSE4.1 と SSE4.2 は代表の命令が翻訳に載ってから出す。
    #[test]
    fn sse4_is_advertised_only_when_it_is_translated() {
        let [_, _, features, _] = leaf(1, Subleaf(0));
        // ROUNDSD・PMOVZXBD・PTEST と、PCMPISTRI・PCMPGTQ。
        let sse41: [&[u8]; 3] = [&[0x66, 0x0F, 0x3A, 0x0B, 0xC1, 0x00], &[0x66, 0x0F, 0x38, 0x31, 0xC1], &[0x66, 0x0F, 0x38, 0x17, 0xC1]];
        let sse42: [&[u8]; 2] = [&[0x66, 0x0F, 0x3A, 0x63, 0xC1, 0x00], &[0x66, 0x0F, 0x38, 0x37, 0xC1]];
        for (bit, samples) in [(19, &sse41[..]), (20, &sse42[..])] {
            let translated = samples.iter().all(|bytes| matches!(decode(bytes, 0).map(|inst| inst.op), Ok(Op::Sse(op)) if lifted(op)));
            assert!(features >> bit & 1 == 0 || translated, "CPUID の番号 1 の ECX のビット {bit} の命令が翻訳に載っていない");
        }
    }
}
