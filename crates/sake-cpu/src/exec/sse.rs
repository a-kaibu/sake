//! SSE・SSE2 の命令の作用。
//!
//! 浮動小数点の演算は欄ごとに例外を隠したときの値を求め ([`crate::ieee`])、例外を Intel SDM 11.5 の順で決める:
//! どの欄かの計算の前の例外 (IE・DE・ZE) を隠していなければ、計算の後の例外は調べずに #XM。そうでなければ
//! 計算の後の例外 (OE・UE・PE) を足し、隠していないものがあれば #XM。#XM では XMM も書き込みも命令の前のままで、
//! MXCSR のフラグだけが立つ。

mod arith;
mod lanes;
mod moves;

use crate::f80::Exceptions;
use crate::ieee::Ieee;
use crate::inst::sse::{Lane, Sse as Op, Xmm};
use crate::inst::{MemRef, Place, Trap};
use crate::sse::Sse;
use crate::state::Width;

use super::{Bus, Ctx, Done, Exit, Saved, Store, address_of};
use lanes::{bits, lane, lanewise, mix, move_mask, shift_bytes, shuffle, with_lane};

/// 計算の前に決まる例外。
const BEFORE: Exceptions = Exceptions::INVALID.with(Exceptions::DENORMAL).with(Exceptions::ZERO_DIVIDE);

impl<B: Bus> Ctx<'_, B> {
    /// # 契約
    /// - 前: なし
    /// - 後: この命令が書く SSE の状態。初めて触れるときは命令の前の状態の写し
    /// - 変える: self.sse
    fn simd(&mut self) -> &mut Sse {
        let old = self.old;
        self.sse.get_or_insert(old.sse)
    }

    /// メモリのオペランドの番地。`aligned` なら 16 の倍数を求める。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: `aligned` で 16 の倍数でなければ #GP
    /// - 後: 命令の前の状態での番地
    fn simd_address(&self, mem: MemRef, aligned: bool) -> Result<u32, Exit> {
        let addr = address_of(self.old, mem);
        if aligned && addr & 15 != 0 {
            return Err(Exit::Trap(Trap::Protection));
        }
        Ok(addr)
    }

    /// オペランドを読む: レジスタなら 128 ビット全て、メモリなら `bytes` バイト (上は 0)。
    ///
    /// # 契約
    /// - 前: `bytes` は 16 以下 @caller
    /// - 拒む: `aligned` で番地が 16 の倍数でなければ #GP、メモリを読めなければ `Fault`
    /// - 後: 命令の前の状態での値
    /// - 変える: self.bus
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい
    fn xmm(&mut self, src: Xmm, bytes: u8, aligned: bool) -> Result<u128, Exit> {
        match src {
            Xmm::Reg(reg) => Ok(self.old.sse.reg(reg)),
            Xmm::Mem(mem) => {
                let addr = self.simd_address(mem, aligned)?;
                let mut data = [0u8; 16];
                self.bus.load(addr, data.get_mut(..usize::from(bytes)).unwrap_or(&mut [])).map_err(Exit::Fault)?;
                Ok(u128::from_le_bytes(data))
            }
        }
    }

    /// メモリへ `value` の下位 `bytes` バイトを書く書き込み。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: `aligned` で番地が 16 の倍数でなければ #GP
    /// - 後: 命令の前の状態で求めた番地へ書く書き込み
    fn simd_store(&self, mem: MemRef, value: u128, bytes: u8, aligned: bool) -> Result<Store, Exit> {
        let addr = self.simd_address(mem, aligned)?;
        let data = value.to_le_bytes();
        Ok(Store::bytes(addr, data.get(..usize::from(bytes)).unwrap_or(&data)))
    }

    /// 欄ごとの結果の例外を決め、MXCSR のフラグを立てる。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 隠していない例外があれば #XM (計算の前の例外を隠していなければ、計算の後の例外は調べない)
    /// - 後: 起きた例外を MXCSR のフラグへ足した
    /// - 変える: self.sse
    /// - 失敗: 変えうる self.sse — フラグは立つ (step は #XM でも MXCSR を書く)
    fn settle(&mut self, results: &[Ieee]) -> Result<(), Exit> {
        let masked = self.old.sse.masked();
        let unmasked = |raised: Exceptions| Exceptions::from_bits(raised.bits() & !masked.bits());
        let before = results.iter().fold(Exceptions::NONE, |all, result| all.with(Exceptions::from_bits(result.raised.bits() & BEFORE.bits())));
        if unmasked(before) != Exceptions::NONE {
            self.simd().raise_flags(before);
            return Err(Exit::Trap(Trap::SimdError(unmasked(before))));
        }
        let mut after = Exceptions::NONE;
        for result in results {
            let mut raised = Exceptions::from_bits(result.raised.bits() & !BEFORE.bits());
            let underflow = result.tiny && !masked.contains(Exceptions::UNDERFLOW);
            let overflow = raised.contains(Exceptions::OVERFLOW) && !masked.contains(Exceptions::OVERFLOW);
            if underflow || overflow {
                // 隠していない上位・下位桁あふれ: 小さすぎれば正確でも UE、PE は指数の範囲を限らずに丸めたときの不正確。
                raised = Exceptions::from_bits(raised.bits() & !Exceptions::PRECISION.bits() & !Exceptions::UNDERFLOW.bits());
                if underflow {
                    raised = raised.with(Exceptions::UNDERFLOW);
                }
                if result.rounded {
                    raised = raised.with(Exceptions::PRECISION);
                }
            }
            after = after.with(raised);
        }
        self.simd().raise_flags(before.with(after));
        if unmasked(after) != Exceptions::NONE {
            return Err(Exit::Trap(Trap::SimdError(unmasked(after))));
        }
        Ok(())
    }

    /// 二つのオペランド (一つ目は XMM、二つ目は 16 バイトに揃った XMM かメモリ) の値。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: メモリの番地が 16 の倍数でなければ #GP、読めなければ `Fault`
    /// - 後: 命令の前の状態での (`dst` の値、`src` の値)
    /// - 変える: self.bus
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい
    fn pair(&mut self, dst: u8, src: Xmm) -> Result<(u128, u128), Exit> {
        let b = self.xmm(src, 16, true)?;
        Ok((self.old.sse.reg(dst), b))
    }

    /// 写しの XMM `dst` を `value` にする。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 写しの XMM `dst` が `value` で、書き込みの無い完了を返す
    /// - 変える: self.sse
    fn write_xmm(&mut self, dst: u8, value: u128) -> Done {
        self.simd().set_xmm(dst, value);
        Done::NOTHING
    }

    /// 欄ごとの結果 `results` の例外を決めてから、写しの XMM `dst` を `value` にする。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 隠していない例外があれば #XM (XMM は書かない)
    /// - 後: 起きた例外を MXCSR のフラグへ足し、写しの XMM `dst` を `value` にした
    /// - 変える: self.sse
    /// - 失敗: 変えうる self.sse — フラグは立つ (step は #XM でも MXCSR を書く)
    fn settle_into(&mut self, dst: u8, value: u128, results: &[Ieee]) -> Result<Done, Exit> {
        self.settle(results)?;
        Ok(self.write_xmm(dst, value))
    }

    /// # 契約
    /// - 前: なし
    /// - 拒む: 揃った番地を求めるオペランドが揃っていなければ #GP (LDMXCSR・FXRSTOR の予約のビットも)、メモリを読めなければ `Fault`、隠していない例外は #XM
    /// - 後: SSE・SSE2 の命令 `op` の作用を写しに書き、メモリへの書き込みを返す @test(sse_instructions_match_the_cpu)
    /// - 変える: self
    /// - 失敗: 変えうる self — 写しの上の途中の変更と Bus の失敗の理由。step は誤りのとき写しを捨てる (#XM では MXCSR だけを書く)
    #[inline(never)]
    pub(super) fn sse(&mut self, op: Op) -> Result<Done, Exit> {
        match op {
            Op::Move { aligned, way, xmm, other } => {
                let (dst, src) = way.ends(xmm, other);
                let value = self.xmm(src, 16, aligned)?;
                self.put_xmm(dst, value, 16, aligned)
            }
            Op::MoveScalar { size, way, xmm, other } => {
                let (dst, src) = way.ends(xmm, other);
                self.move_scalar(size, dst, src)
            }
            Op::MoveHalf { half, xmm, other } => self.move_half(half, xmm, other),
            Op::MoveToXmm { xmm, src } => {
                let value = self.read(Width::W32, src)?;
                Ok(self.write_xmm(xmm, u128::from(value)))
            }
            Op::MoveFromXmm { dst, xmm } => {
                let value = u32::try_from(lane(self.old.sse.reg(xmm), Lane::D, 0)).unwrap_or(0);
                Ok(Done::store(self.write(Width::W32, dst, value)))
            }
            Op::MoveQuad { way, xmm, other } => {
                let (dst, src) = way.ends(xmm, other);
                let value = u128::from(lane(self.xmm(src, 8, false)?, Lane::Q, 0));
                self.put_xmm(dst, value, 8, false)
            }
            Op::StoreInt { dst, src } => {
                let value = self.old.part(src);
                Ok(Done::store(self.write(Width::W32, Place::Mem(dst), value)))
            }
            Op::Float { op, lanes, dst, src } => self.float_lanes(op, lanes, dst, src),
            Op::Bits { op, dst, src } => {
                let (a, b) = self.pair(dst, src)?;
                Ok(self.write_xmm(dst, bits(op, a, b)))
            }
            Op::Compare { predicate, lanes, dst, src } => self.simd_compare(predicate, lanes, dst, src),
            Op::CompareFlags { size, signaling, a, b } => self.simd_compare_flags(size, signaling, a, b),
            Op::Convert { kind, dst, src } => self.convert(kind, dst, src),
            Op::ConvertFromInt { size, dst, src } => self.convert_from_int(size, dst, src),
            Op::ConvertToInt { size, truncate, dst, src } => self.convert_to_int(size, truncate, dst, src),
            Op::Int { op, lane: width, dst, src } => {
                let (a, b) = self.pair(dst, src)?;
                Ok(self.write_xmm(dst, lanewise(width, a, b, |x, y| lanes::int(op, width, x, y))))
            }
            Op::Mix { op, dst, src } => {
                let (a, b) = self.pair(dst, src)?;
                Ok(self.write_xmm(dst, mix(op, a, b)))
            }
            Op::Shift { op, lane: width, dst, count } => self.shift_lanes(op, width, dst, count),
            Op::ShiftBytes { left, dst, count } => {
                let value = shift_bytes(left, self.old.sse.reg(dst), count);
                Ok(self.write_xmm(dst, value))
            }
            Op::Shuffle { kind, order, dst, src } => {
                let (a, b) = self.pair(dst, src)?;
                Ok(self.write_xmm(dst, shuffle(kind, order, a, b)))
            }
            Op::MoveMask { lane: width, dst, src } => {
                self.next.set_part(dst, move_mask(width, self.old.sse.reg(src)));
                Ok(Done::NOTHING)
            }
            Op::ExtractWord { dst, src, index } => {
                let value = lane(self.old.sse.reg(src), Lane::W, u32::from(index & 7));
                self.next.set_part(dst, u32::try_from(value).unwrap_or(0));
                Ok(Done::NOTHING)
            }
            Op::InsertWord { dst, src, index } => {
                let value = self.read(Width::W16, src)?;
                let result = with_lane(self.old.sse.reg(dst), Lane::W, u32::from(index & 7), u64::from(value & 0xFFFF));
                Ok(self.write_xmm(dst, result))
            }
            Op::MaskedStore { src, mask, at } => Ok(self.masked_store(src, mask, at)),
            Op::LoadControl(mem) => {
                let value = self.read(Width::W32, Place::Mem(mem))?;
                self.simd().set_mxcsr(value).map_err(|_| Exit::Trap(Trap::Protection))?;
                Ok(Done::NOTHING)
            }
            Op::StoreControl(mem) => {
                let value = self.old.sse.mxcsr();
                Ok(Done::store(self.write(Width::W32, Place::Mem(mem), value)))
            }
            Op::SaveAll(mem) => {
                let addr = self.simd_address(mem, true)?;
                Ok(Done::saved(Saved::Fx { addr }))
            }
            Op::RestoreAll(mem) => self.restore_all(mem),
            Op::Hint => Ok(Done::NOTHING),
            Op::Flush(mem) => {
                let _ = self.read(Width::W8, Place::Mem(mem))?;
                Ok(Done::NOTHING)
            }
        }
    }

    /// XMM レジスタかメモリへ書く (メモリへは `bytes` バイト、レジスタへは 128 ビットの `value`)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: `aligned` でメモリの番地が 16 の倍数でなければ #GP
    /// - 後: レジスタなら写しの XMM を `value` にし、メモリなら書き込みを返す
    /// - 変える: self.sse
    /// - 失敗: 何も変えない
    fn put_xmm(&mut self, dst: Xmm, value: u128, bytes: u8, aligned: bool) -> Result<Done, Exit> {
        match dst {
            Xmm::Reg(reg) => {
                self.simd().set_xmm(reg, value);
                Ok(Done::NOTHING)
            }
            Xmm::Mem(mem) => Ok(Done::store(Some(self.simd_store(mem, value, bytes, aligned)?))),
        }
    }
}
