//! SSE・SSE2 の移す命令のうち、欄の一部を移すもの・選んだバイトを書くもの・状態を読み込むもの。

use crate::ieee::Size;
use crate::inst::sse::{Half, Lane, Xmm};
use crate::inst::{MemRef, Trap};
use crate::state::RegBits;

use super::lanes::{lane, width, with_lane};
use crate::exec::{Bus, Ctx, Done, Exit, Store};

/// MASKMOVDQU・MASKMOVQ の書き込み: `selector` の各バイトの最上位のビットが立つ位置の `data` のバイトだけを `addr` から書く。
///
/// # 契約
/// - 前: `data` と `selector` は同じ長さで 32 バイト以下 @caller
/// - 後: 選んだバイトだけを書く書き込み。どのバイトも選ばなければ何も書かない @test(sse_instructions_match_the_cpu) @test(mmx_instructions_match_the_cpu)
///
/// 篩型で絞らない: バイトの並びは長さに関わらず先頭から読み、値は篩型に載らない
#[flux_rs::spec(fn(&[u8], &[u8], u32) -> Done)]
pub(super) fn masked(data: &[u8], selector: &[u8], addr: u32) -> Done {
    let mut chosen = 0u32;
    for (index, byte) in (0u32..32).zip(selector) {
        if byte & 0x80 != 0 {
            chosen |= 1 << index;
        }
    }
    if chosen == 0 {
        return Done::NOTHING;
    }
    let mut store = Store::bytes(addr, data);
    store.mask = chosen;
    Done::store(Some(store))
}

impl<B: Bus> Ctx<'_, B> {
    /// MOVSS・MOVSD: スカラーの欄を移す。
    ///
    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`
    /// - 後: レジスタからレジスタは下の欄だけを移し、メモリから読めば上を 0 にし、メモリへは下の欄だけを書く
    /// - 変える: self.sse, self.bus
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい
    pub(super) fn move_scalar(&mut self, size: Size, dst: Xmm, src: Xmm) -> Result<Done, Exit> {
        let (bytes, bits) = width(size);
        match (dst, src) {
            (Xmm::Reg(dst), Xmm::Reg(src)) => {
                let value = with_lane(self.old.sse.reg(dst), bits, 0, lane(self.old.sse.reg(src), bits, 0));
                Ok(self.write_xmm(dst, value))
            }
            (Xmm::Reg(dst), Xmm::Mem(_)) => {
                let value = self.xmm(src, bytes, false)?;
                Ok(self.write_xmm(dst, value))
            }
            (Xmm::Mem(mem), _) => {
                let value = self.xmm(src, 16, false)?;
                Ok(Done::store(Some(self.simd_store(mem, value, bytes, false)?)))
            }
        }
    }

    /// MOVLPS・MOVHPS・MOVLPD・MOVHPD・MOVHLPS・MOVLHPS: 64 ビットの半分を移す。
    ///
    /// # 契約
    /// - 拒む: 書く形でレジスタを指せば #UD、メモリを読めなければ `Fault`
    /// - 後: 読む形は `xmm` の下か上の半分を、メモリの 64 ビット (MOVHLPS は `other` の上、MOVLHPS は下) にし、書く形は `xmm` の下か上の半分を書く
    /// - 変える: self.sse, self.bus
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい
    pub(super) fn move_half(&mut self, half: Half, xmm: RegBits, other: Xmm) -> Result<Done, Exit> {
        let old = self.old.sse.reg(xmm);
        match half {
            Half::LoadLow | Half::LoadHigh => {
                // メモリからは 64 ビット、レジスタからは MOVHLPS が上位を、MOVLHPS が下位を読む。
                let source = match other {
                    Xmm::Mem(_) => lane(self.xmm(other, 8, false)?, Lane::Q, 0),
                    Xmm::Reg(reg) => lane(self.old.sse.reg(reg), Lane::Q, u32::from(half == Half::LoadLow)),
                };
                Ok(self.write_xmm(xmm, with_lane(old, Lane::Q, u32::from(half == Half::LoadHigh), source)))
            }
            Half::StoreLow | Half::StoreHigh => match other {
                Xmm::Mem(mem) => {
                    let value = lane(old, Lane::Q, u32::from(half == Half::StoreHigh));
                    Ok(Done::store(Some(self.simd_store(mem, u128::from(value), 8, false)?)))
                }
                Xmm::Reg(_) => Err(Exit::Trap(Trap::InvalidOpcode)),
            },
        }
    }

    /// MASKMOVDQU: `mask` の各バイトの最上位のビットが立つバイトだけを `at` (DS:EDI) へ書く。
    ///
    /// # 契約
    /// - 拒む: セレクタが空のセグメントなら #GP
    /// - 後: 選んだバイトだけを書く書き込み。どのバイトも選ばなければ何も書かない @test(sse_instructions_match_the_cpu)
    pub(super) fn masked_store(&self, src: RegBits, mask: RegBits, at: MemRef) -> Result<Done, Exit> {
        Ok(masked(&self.old.sse.reg(src).to_le_bytes(), &self.old.sse.reg(mask).to_le_bytes(), self.address(at)?))
    }

    /// FXRSTOR: 512 バイトの像から x87・MXCSR・XMM を読み込む。
    ///
    /// # 契約
    /// - 拒む: 番地が 16 の倍数でないか MXCSR の予約のビットが立っていれば #GP、読めなければ `Fault`
    /// - 後: 写しの x87 と SSE の状態を像の値にした
    /// - 変える: self.fpu, self.sse, self.bus
    /// - 失敗: 変えうる self.bus — Bus の実装は失敗の理由を控えてよい
    pub(super) fn restore_all(&mut self, mem: MemRef) -> Result<Done, Exit> {
        let addr = self.simd_address(mem, true)?;
        let image = self.load_array::<{ crate::context::FX_BYTES }>(addr)?;
        let (mut fpu, mut sse) = (self.old.fpu, self.old.sse);
        crate::context::fx_restore(&mut fpu, &mut sse, &image).map_err(|_| Exit::Trap(Trap::Protection))?;
        *self.fpu = Some(fpu);
        *self.sse = Some(sse);
        Ok(Done::NOTHING)
    }
}

