//! SSE・SSE2 の命令の作用。値の計算は sake-cpu の [`Mxcsr`](sake_cpu::sse::Mxcsr) と欄の関数が行い、ここではオペランドを読み書きする。

use sake_isa::{Operands, Alignment};
use sake_num::{Absent, OrAbsent as _};
use sake_cpu::f80::Exceptions;
use sake_cpu::ieee::{IntWidth, Size};
use sake_cpu::sse::lanes::{lane, lanewise, move_mask, shift_bytes, width as scalar, with_lane};
use sake_cpu::sse::{Mxcsr, ReservedMxcsr};
use sake_isa::{Access, Addr64, Bus};

use crate::context;
use crate::inst::sse::{Binary, Half, Lane, Sse, Way, Xmm};
use crate::inst::{MemRef, Place, Trap};
use crate::state::{Reg, Width, XmmReg};

mod extended;
mod strings;

use super::narrow::Window;
use super::{Ctx, Done, Exit, Segment, Store, address_of, linear, reach, segment_base, segment_of, touch};

/// 隠していない SSE の例外 `raised` の #XM。
pub(super) const fn simd_error(raised: Exceptions) -> Exit {
    Exit::Trap(Trap::SimdError(raised))
}

/// 128 ビットの値の下の 64 ビット。
fn low(value: u128) -> u64 {
    lane(value, Lane::Q, 0)
}

impl<B: Bus<Addr64>> Ctx<'_, B> {
    /// XMM のメモリのオペランドの番地。
    pub(super) fn simd_address(&self, mem: MemRef, bytes: u8, alignment: Alignment) -> Result<Addr64, Exit> {
        // 揃っていない番地の例外は、正準でない番地の例外 (スタックなら #SS) より先。揃った番地の 16 バイトは正準の範囲の境を跨がない。
        if alignment == Alignment::Sixteen && !linear(self.old, self.next.rip, mem).is_multiple_of(16) {
            return Err(Exit::Trap(Trap::Protection));
        }
        address_of(self.old, self.next.rip, mem, bytes)
    }

    /// オペランドを読む: レジスタなら 128 ビット全て、メモリなら `bytes` バイト (上は 0)。
    #[flux_rs::spec(fn(&mut Self, Xmm, bytes: u8{bytes <= 16}, Alignment) -> Result<u128, Exit>)]
    pub(super) fn xmm(&mut self, src: Xmm, bytes: u8, alignment: Alignment) -> Result<u128, Exit> {
        match src {
            Xmm::Reg(reg) => Ok(self.old.xmm(reg)),
            Xmm::Mem(mem) => {
                let addr = self.simd_address(mem, bytes, alignment)?;
                let mut data = [0; 16];
                self.load_bytes(addr, data.get_mut(..usize::from(bytes)).absent(Absent::PastEnd, &mut []))?;
                Ok(u128::from_le_bytes(data))
            }
        }
    }

    /// レジスタなら 128 ビットの `value` を、メモリなら下の `bytes` バイトを書く。
    #[flux_rs::spec(fn(&mut Self, Xmm, u128, u8, Alignment) -> Result<Done, Exit>)]
    fn put_xmm(&mut self, dst: Xmm, value: u128, bytes: u8, alignment: Alignment) -> Result<Done, Exit> {
        match dst {
            Xmm::Reg(reg) => Ok(self.set_xmm(reg, value)),
            Xmm::Mem(mem) => {
                let addr = self.simd_address(mem, bytes, alignment)?;
                Ok(Done::store(Some(Store::wide(addr, value, bytes))))
            }
        }
    }

    /// XMM `dst` へ `value` を書いた、書き込みの無い完了。
    #[flux_rs::spec(fn(&mut Self, XmmReg, u128) -> Done)]
    pub(super) fn set_xmm(&mut self, dst: XmmReg, value: u128) -> Done {
        self.vector.of(self.old).set_xmm(dst, value);
        Done::NOTHING
    }

    /// 演算 `op` を `dst` の値と `b` に当てて `dst` へ書く。
    #[flux_rs::spec(fn(&mut Self, Binary, XmmReg, u128) -> Result<Done, Exit>)]
    fn binary(&mut self, op: Binary, dst: XmmReg, b: u128) -> Result<Done, Exit> {
        let value = self.vector.of(self.old).mxcsr.binary(op, Operands { a: self.old.xmm(dst), b }).map_err(simd_error)?;
        Ok(self.set_xmm(dst, value))
    }

    /// 汎用レジスタ `dst` へ、上を 0 にして書く。
    #[flux_rs::spec(fn(&mut Self, Reg, u64) -> Done)]
    pub(super) const fn set_whole(&mut self, dst: Reg, value: u64) -> Done {
        self.next.set_reg(dst, value);
        Done::NOTHING
    }

    /// # 契約
    /// - 拒む: 番地が正準でないか揃っていなければ `Trap(Protection)` か `Trap(Stack)`、MXCSR の予約のビットは `Trap(Protection)`、読めなければ `Fault`、隠していない例外は `Trap(SimdError)`
    /// - 後: 命令 `op` の作用を写しに書き、メモリへの書き込みを返す @test(random_instructions_match_the_cpu)
    /// - 失敗: 変えうる self — 写しの上の途中の変更と Bus の失敗の理由。step は誤りのとき写しを捨てる (#XM では MXCSR だけを書く)
    pub(super) fn sse(&mut self, op: Sse) -> Result<Done, Exit> {
        match op {
            Sse::Move { alignment, way, xmm, other } => match way {
                Way::Load => {
                    let value = self.xmm(other, 16, alignment)?;
                    Ok(self.set_xmm(xmm, value))
                }
                Way::Store => self.put_xmm(other, self.old.xmm(xmm), 16, alignment),
            },
            Sse::MoveScalar { size, way, xmm, other } => self.move_scalar(size, way, xmm, other),
            Sse::MoveHalf { half, xmm, other } => self.move_half(half, xmm, other),
            Sse::MoveQuad { way, xmm, other } => match way {
                Way::Load => {
                    let value = low(self.xmm(other, 8, Alignment::Any)?);
                    Ok(self.set_xmm(xmm, u128::from(value)))
                }
                Way::Store => self.put_xmm(other, u128::from(low(self.old.xmm(xmm))), 8, Alignment::Any),
            },
            Sse::FromInt { width, xmm, src } => {
                let value = self.read(width, src)?;
                Ok(self.set_xmm(xmm, u128::from(value)))
            }
            Sse::ToInt { width, dst, xmm } => self.put(width, dst, low(self.old.xmm(xmm))),
            Sse::Binary { op, dst, src } => {
                let b = self.xmm(src, op.bytes(), Alignment::of_operand(op.bytes()))?;
                self.binary(op, dst, b)
            }
            Sse::Extended { op, dst, src } => self.extended(op, dst, src),
            Sse::BlendBySign { choice, dst, src } => self.blend_by_sign(choice, dst, src),
            Sse::Test { a, b } => self.test_bits(a, b),
            Sse::CompareStrings(compare) => self.compare_strings(compare),
            Sse::Round { lanes, control, dst, src } => self.round(lanes, control, dst, src),
            Sse::DotProduct { size, control, dst, src } => self.dot_product(size, control, dst, src),
            Sse::Shift { op, lane, dst, count } => self.binary(Binary::Shift(op, lane), dst, u128::from(count)),
            Sse::ShiftBytes { left, dst, count } => Ok(self.set_xmm(dst, shift_bytes(left, self.old.xmm(dst), count))),
            Sse::CompareFlags { size, signaling, a, b } => self.compare_flags(size, signaling, a, b),
            Sse::ConvertFromInt { size, width, dst, src } => {
                let value = width.sign_extend(self.read(width, src)?);
                let bits = self.vector.of(self.old).mxcsr.from_int(size, i64::from_ne_bytes(value.to_ne_bytes())).map_err(simd_error)?;
                Ok(self.set_xmm(dst, with_lane(self.old.xmm(dst), scalar(size).1, 0, bits)))
            }
            Sse::ConvertToInt { size, fraction, width, dst, src } => {
                let bits = low(self.xmm(src, scalar(size).0, Alignment::Any)?);
                let to = if width == Width::W64 { IntWidth::Qword } else { IntWidth::Dword };
                let value = self.vector.of(self.old).mxcsr.to_int(size, fraction, bits, to).map_err(simd_error)?;
                Ok(self.set_whole(dst, value))
            }
            Sse::MoveMask { lane, dst, src } => Ok(self.set_whole(dst, u64::from(move_mask(lane, self.old.xmm(src))))),
            Sse::ExtractWord { dst, src, index } => Ok(self.set_whole(dst, lane(self.old.xmm(src), Lane::W, u32::from(index % 8)))),
            Sse::Insert { lane, dst, src, index } => self.insert(lane, dst, src, index),
            Sse::Extract { lane, dst, src, index } => self.extract(lane, dst, src, index),
            Sse::MaskedStore { src, mask, at } => self.masked_store(src, mask, at),
            Sse::SaveAll { mem, wide } => self.save_all(mem, wide),
            Sse::RestoreAll { mem, wide } => self.restore_all(mem, wide),
            Sse::LoadControl(mem) => {
                let value = sake_cpu::alu::low32(self.load_at(Width::W32, mem)?);
                self.vector.of(self.old).mxcsr = Mxcsr::new(value).map_err(|ReservedMxcsr(_)| Exit::Trap(Trap::Protection))?;
                Ok(Done::NOTHING)
            }
            Sse::StoreControl(mem) => self.put(Width::W32, Place::Mem(mem), u64::from(self.old.mxcsr.get())),
            Sse::Flush(mem) => {
                self.load_at(Width::W8, mem)?;
                Ok(Done::NOTHING)
            }
            Sse::Fence => Ok(Done::NOTHING),
        }
    }

    /// FXSAVE・FXRSTOR の 512 バイトの像の番地。Intel の CPU は、始めが正準か、16 の倍数か、終わりが
    /// 正準かをこの順に調べ、像を読み書きする前に、最後と最初のバイトに触れられるかをこの順に調べる (FXSAVE が最後の欄を書かなくても)。
    ///
    /// # 契約
    /// - 拒む: 始めか終わりが正準でなければ [`address_of`] の例外、16 の倍数でなければ `Trap(Protection)`、始めか終わりに触れられなければ `Fault`
    /// - 後: 命令の前の状態での番地 @test(random_instructions_match_the_cpu)
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリは変えない)
    fn image_address(&mut self, mem: MemRef, access: Access) -> Result<Addr64, Exit> {
        let start = linear(self.old, self.next.rip, mem);
        let addr = reach(start, 1, segment_of(mem))?;
        if !start.is_multiple_of(16) {
            return Err(Exit::Trap(Trap::Protection));
        }
        reach(start.wrapping_add(511), 1, segment_of(mem))?;
        let mut window = Window::new(self.bus, self.old, self.next.rip, Some(mem));
        window.probe(511, 1, access)?;
        window.probe(0, 1, access)?;
        Ok(addr)
    }

    /// FXSAVE。メモリへの書き込みは、この命令の最後の、失敗しうる作用。
    ///
    /// # 契約
    /// - 拒む: 番地が [`Ctx::image_address`] の例外なら同じもの、書けなければ `Fault`
    /// - 後: x87・MXCSR・XMM の像を書いた @test(random_instructions_match_the_cpu)
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい (ゲストのメモリは変えない)
    fn save_all(&mut self, mem: MemRef, wide: bool) -> Result<Done, Exit> {
        let addr = self.image_address(mem, Access::Write)?;
        let image = context::saved(self.old, wide);
        self.bus.store(addr, image.get(..context::WRITTEN).absent(Absent::PastEnd, &image)).map_err(Exit::Fault)?;
        Ok(Done::NOTHING)
    }

    /// FXRSTOR。
    ///
    /// # 契約
    /// - 拒む: 番地が [`Ctx::image_address`] の例外なら同じもの、読めなければ `Fault`、MXCSR の予約のビットが立っていれば `Trap(Protection)`
    /// - 後: x87・MXCSR・XMM を像の値にした @test(random_instructions_match_the_cpu)
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい
    fn restore_all(&mut self, mem: MemRef, wide: bool) -> Result<Done, Exit> {
        let addr = self.image_address(mem, Access::Read)?;
        let mut image = [0; context::FX_BYTES];
        self.bus.load(addr, &mut image).map_err(Exit::Fault)?;
        context::restore_vector(self.vector.of(self.old), &image, wide).map_err(|ReservedMxcsr(_)| Exit::Trap(Trap::Protection))?;
        Ok(Done::NOTHING)
    }

    /// MASKMOVDQU。Intel の CPU は、印によらず 16 バイト全ての番地と書けることを、上の 8 バイト、下の 8 バイトの順に、
    /// その中ではページごとに調べる。
    ///
    /// # 契約
    /// - 拒む: 番地が正準でなければ `Trap(Protection)`、16 バイトのどれかに書けなければ書き込みの `Fault`
    /// - 後: `mask` のバイトの最上位のビットが立つ所を `src` のバイトに、他を元の値にした 16 バイトの書き込み @test(random_instructions_match_the_cpu)
    /// - 失敗: 変えうる self.bus — 書けるかを確かめるために同じ値を書く。Bus の実装は失敗の理由を控えてよい
    fn masked_store(&mut self, src: XmmReg, mask: XmmReg, at: MemRef) -> Result<Done, Exit> {
        let start = linear(self.old, self.next.rip, at);
        let mut half = |from: u64| {
            let addr = reach(from, 8, Segment::Data)?;
            let mut bytes = [0; 8];
            touch(self.bus, addr, &mut bytes, Access::Write)?;
            Ok((addr, u128::from(u64::from_le_bytes(bytes))))
        };
        // Intel の CPU は上の 8 バイトの位置を番地の幅で回してからセグメントの基底を足す (0x67 で 4 GiB を越えると下へ戻る)。
        let base = segment_base(self.old, at.seg);
        let above = base.wrapping_add(start.wrapping_sub(base).wrapping_add(8) & at.addr.width().mask());
        let (upper, high) = half(above)?;
        let (addr, low) = half(start)?;
        let old = low | (high << 64);
        let chosen = lanewise(Lane::B, Operands { a: self.old.xmm(mask), b: 0 }, |byte, _| if byte & 0x80 == 0 { 0 } else { 0xFF });
        let value = (self.old.xmm(src) & chosen) | (old & !chosen);
        // 二つの半分はどちらも書けると確かめてあるので、上の半分を先に書いても失敗しない。
        Store::wide(upper, value >> 64, 8).write(self.bus)?;
        Ok(Done::store(Some(Store::wide(addr, value, 8))))
    }

    /// MOVSS・MOVSD。
    fn move_scalar(&mut self, size: Size, way: Way, xmm: XmmReg, other: Xmm) -> Result<Done, Exit> {
        let (bytes, bits) = scalar(size);
        let merged = |old: u128, new: u128| with_lane(old, bits, 0, lane(new, bits, 0));
        match (way, other) {
            (Way::Load, Xmm::Reg(src)) => Ok(self.set_xmm(xmm, merged(self.old.xmm(xmm), self.old.xmm(src)))),
            (Way::Store, Xmm::Reg(dst)) => Ok(self.set_xmm(dst, merged(self.old.xmm(dst), self.old.xmm(xmm)))),
            (Way::Load, Xmm::Mem(_)) => {
                let value = self.xmm(other, bytes, Alignment::Any)?;
                Ok(self.set_xmm(xmm, value))
            }
            (Way::Store, Xmm::Mem(_)) => self.put_xmm(other, self.old.xmm(xmm), bytes, Alignment::Any),
        }
    }

    /// 64 ビットの半分を動かす。
    fn move_half(&mut self, half: Half, xmm: XmmReg, other: Xmm) -> Result<Done, Exit> {
        let old = self.old.xmm(xmm);
        match half {
            Half::LoadLow | Half::LoadHigh => {
                let from = match other {
                    Xmm::Mem(_) => 0,
                    Xmm::Reg(_) => u32::from(half == Half::LoadLow),
                };
                let value = lane(self.xmm(other, 8, Alignment::Any)?, Lane::Q, from);
                Ok(self.set_xmm(xmm, with_lane(old, Lane::Q, u32::from(half == Half::LoadHigh), value)))
            }
            Half::StoreLow | Half::StoreHigh => self.put_xmm(other, u128::from(lane(old, Lane::Q, u32::from(half == Half::StoreHigh))), 8, Alignment::Any),
        }
    }

    /// COMISS・UCOMISS・COMISD・UCOMISD。
    fn compare_flags(&mut self, size: Size, signaling: bool, a: XmmReg, b: Xmm) -> Result<Done, Exit> {
        let b = self.xmm(b, scalar(size).0, Alignment::Any)?;
        let update = self.vector.of(self.old).mxcsr.compare_flags(size, signaling, Operands { a: self.old.xmm(a), b }).map_err(simd_error)?;
        self.flags(update);
        Ok(Done::NOTHING)
    }
}
