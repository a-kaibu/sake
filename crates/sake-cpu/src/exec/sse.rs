//! SSE・SSE2 の命令の作用。
//!
//! 浮動小数点の演算は欄ごとに例外を隠したときの値を求め ([`crate::ieee`])、例外を Intel SDM 11.5 の順で決める:
//! どの欄かの計算の前の例外 (IE・DE・ZE) を隠していなければ、計算の後の例外は調べずに #XM。そうでなければ
//! 計算の後の例外 (OE・UE・PE) を足し、隠していないものがあれば #XM。#XM では XMM も書き込みも命令の前のままで、
//! MXCSR のフラグだけが立つ。

mod arith;
mod mmx;
mod moves;

use crate::ieee::Ieee;
use crate::inst::sse::{Binary, Count, Lane, Sse as Op, Xmm};
use crate::inst::{MemRef, Place, Trap};
use crate::sse::Sse;
use crate::state::{RegBits, Width};

use super::{Bus, Ctx, Done, Exit, Saved, Store, address_of};
use crate::sse::lanes::{lane, move_mask, shift_bytes, with_lane};

/// 隠していない SSE の例外 `raised` の #XM。
///
/// # 契約
/// - 後: 例外 `raised` の SimdError で止まる理由
const fn simd_error(raised: crate::f80::Exceptions) -> Exit {
    Exit::Trap(Trap::SimdError(raised))
}

impl<B: Bus> Ctx<'_, B> {
    /// # 契約
    /// - 後: この命令が書く SSE の状態。初めて触れるときは命令の前の状態の写し
    /// - 変える: self.sse
    fn simd(&mut self) -> &mut Sse {
        let old = self.old;
        self.sse.get_or_insert(old.sse)
    }

    /// メモリのオペランドの番地。`aligned` なら 16 の倍数を求める。
    ///
    /// # 契約
    /// - 拒む: `aligned` で 16 の倍数でなければ #GP
    /// - 後: 命令の前の状態での番地
    ///
    /// 篩型で絞らない: 番地は符号址の部品から求まる全ての 32 ビットの値で、使い手は切れ端に触れない
    #[flux_rs::spec(fn(&Self, MemRef, bool) -> Result<u32, Exit>)]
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
    /// - 前: `bytes` は 16 以下 @flux
    /// - 拒む: `aligned` で番地が 16 の倍数でなければ #GP、メモリを読めなければ `Fault`
    /// - 後: 命令の前の状態での値
    /// - 変える: self.bus
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい
    #[flux_rs::spec(fn(&mut Self, Xmm, bytes: u8{bytes <= 16}, bool) -> Result<u128, Exit>)]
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
    /// - 前: `bytes` は 16 以下 @flux
    /// - 拒む: `aligned` で番地が 16 の倍数でなければ #GP
    /// - 後: 命令の前の状態で求めた番地へ書く書き込み (下位 `bytes` バイト、16 を超える分は切り詰める)
    #[flux_rs::spec(fn(&Self, MemRef, u128, bytes: u8{bytes <= 16}, bool) -> Result<Store, Exit>)]
    fn simd_store(&self, mem: MemRef, value: u128, bytes: u8, aligned: bool) -> Result<Store, Exit> {
        let addr = self.simd_address(mem, aligned)?;
        let data = value.to_le_bytes();
        Ok(Store::bytes(addr, data.get(..usize::from(bytes)).unwrap_or(&data)))
    }

    /// 欄ごとの結果の例外を決め、MXCSR のフラグを立てる ([`crate::sse::Mxcsr::settle`])。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外があれば #XM (計算の前の例外を隠していなければ、計算の後の例外は調べない)
    /// - 後: 起きた例外を MXCSR のフラグへ足した
    /// - 変える: self.sse
    /// - 失敗: 変えうる self.sse — フラグは立つ (step は #XM でも MXCSR を書く)
    ///
    /// 篩型で絞らない: 欄ごとの結果の切れ端は長さに関わらず先頭から読み、要素の値は篩型に載らない
    #[flux_rs::spec(fn(&mut Self, &[Ieee]) -> Result<(), Exit>)]
    fn settle(&mut self, results: &[Ieee]) -> Result<(), Exit> {
        let sse = self.simd();
        sse.mxcsr.settle(results).map_err(simd_error)
    }

    /// 二つのオペランドの演算 `op` の値を `dst` へ書く。
    ///
    /// # 契約
    /// - 拒む: 16 バイトのメモリのオペランドの番地が 16 の倍数でなければ #GP、読めなければ `Fault`、隠していない例外は #XM
    /// - 後: `dst` の値と `src` の値 (短いオペランドの上は 0) の演算の結果を写しの XMM `dst` へ書いた
    /// - 変える: self.sse, self.bus
    /// - 失敗: 変えうる self.sse, self.bus — #XM でも MXCSR のフラグは立つ。Bus の実装は失敗の理由を控えてよい
    fn binary(&mut self, op: Binary, dst: RegBits, src: Xmm) -> Result<Done, Exit> {
        let b = self.xmm(src, op.bytes(), op.bytes() == 16)?;
        self.binary_with(op, dst, b)
    }

    /// 二つ目のオペランドの値が `b` の演算 `op` の値を `dst` へ書く。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外は #XM
    /// - 後: `dst` の値と `b` の演算の結果を写しの XMM `dst` へ書いた
    /// - 変える: self.sse
    /// - 失敗: 変えうる self.sse — #XM でも MXCSR のフラグは立つ
    ///
    /// 篩型で絞らない: XMM の値は生のビットの並びで、添字・長さには使わない
    #[flux_rs::spec(fn(&mut Self, Binary, RegBits, u128) -> Result<Done, Exit>)]
    fn binary_with(&mut self, op: Binary, dst: RegBits, b: u128) -> Result<Done, Exit> {
        let a = self.old.sse.reg(dst);
        let value = self.simd().mxcsr.binary(op, a, b).map_err(simd_error)?;
        Ok(self.write_xmm(dst, value))
    }

    /// 写しの XMM `dst` を `value` にする。
    ///
    /// # 契約
    /// - 後: 写しの XMM `dst` が `value` で、書き込みの無い完了を返す
    /// - 変える: self.sse
    ///
    /// 篩型で絞らない: XMM の値は生のビットの並びで、添字・長さには使わない
    #[flux_rs::spec(fn(&mut Self, RegBits, u128) -> Done)]
    fn write_xmm(&mut self, dst: RegBits, value: u128) -> Done {
        self.simd().set_xmm(dst, value);
        Done::NOTHING
    }

    /// 欄ごとの結果 `results` の例外を決めてから、写しの XMM `dst` を `value` にする。
    ///
    /// # 契約
    /// - 拒む: 隠していない例外があれば #XM (XMM は書かない)
    /// - 後: 起きた例外を MXCSR のフラグへ足し、写しの XMM `dst` を `value` にした
    /// - 変える: self.sse
    /// - 失敗: 変えうる self.sse — フラグは立つ (step は #XM でも MXCSR を書く)
    ///
    /// 篩型で絞らない: XMM の値は生のビットの並び、欄ごとの結果は長さに関わらず先頭から読む
    #[flux_rs::spec(fn(&mut Self, RegBits, u128, &[Ieee]) -> Result<Done, Exit>)]
    fn settle_into(&mut self, dst: RegBits, value: u128, results: &[Ieee]) -> Result<Done, Exit> {
        self.settle(results)?;
        Ok(self.write_xmm(dst, value))
    }

    /// # 契約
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
            Op::Float { op, lanes, dst, src } => self.binary(Binary::Float(op, lanes), dst, src),
            Op::Bits { op, dst, src } => self.binary(Binary::Bits(op), dst, src),
            Op::Compare { predicate, lanes, dst, src } => self.binary(Binary::Compare(predicate, lanes), dst, src),
            Op::CompareFlags { size, signaling, a, b } => self.simd_compare_flags(size, signaling, a, b),
            Op::Convert { kind, dst, src } => self.binary(Binary::Convert(kind), dst, src),
            Op::ConvertFromInt { size, dst, src } => self.convert_from_int(size, dst, src),
            Op::ConvertToInt { size, truncate, dst, src } => self.convert_to_int(size, truncate, dst, src),
            Op::Int { op, lane, dst, src } => self.binary(Binary::Int(op, lane), dst, src),
            Op::Mix { op, dst, src } => self.binary(Binary::Mix(op), dst, src),
            Op::Shift { op, lane, dst, count: Count::Imm(count) } => self.binary_with(Binary::Shift(op, lane), dst, u128::from(count)),
            Op::Shift { op, lane, dst, count: Count::Xmm(src) } => self.binary(Binary::Shift(op, lane), dst, src),
            Op::ShiftBytes { left, dst, count } => {
                let value = shift_bytes(left, self.old.sse.reg(dst), count);
                Ok(self.write_xmm(dst, value))
            }
            Op::Shuffle { kind, order, dst, src } => self.binary(Binary::Shuffle(kind, order), dst, src),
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
    /// - 前: `bytes` は 16 以下 @flux
    /// - 拒む: `aligned` でメモリの番地が 16 の倍数でなければ #GP
    /// - 後: レジスタなら写しの XMM を `value` にし、メモリなら書き込みを返す
    /// - 変える: self.sse
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(&mut Self, Xmm, u128, bytes: u8{bytes <= 16}, bool) -> Result<Done, Exit>)]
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
