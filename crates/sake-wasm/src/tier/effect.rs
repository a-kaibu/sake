//! 最適化の段の作用: 読み出し・書き込み (速い経路と import)、CPU の例外 (#DE・#GP)、XMM の欄の読み書き
//! (状態の記憶の [`abi::xmm_lane`])、SSE の浮動小数点の計算 ([`float`])。

mod float;
mod guard;
mod mmx;
mod packed;
mod vector;
mod x87;

use sake_num::{Absent, Clamped, OrAbsent as _};
use sake_ssa::ir::{Effect, Step, Unit, Value};
use wasm_encoder::Instruction;

use super::{FIRST_VALUE, Tier, local};
use crate::abi::{self, Code, Import, Stored};
use crate::emit::at;

impl Tier<'_> {
    /// 速い経路でアクセスを開く。周で変わらない番地なら項目の番地・頁・領域の番地は周の前に計算してあるので
    /// 印を確かめるだけにし、直前のアクセスと同じ番地なら表の項目を探す命令を使い回す (広いアクセスは `wide` を
    /// 使うので `entry` を書き換えない)。
    #[flux_rs::spec(fn(&mut Self, crate::fast::Access, Value) -> ())]
    pub(in crate::tier::effect) fn open_fast(&mut self, access: crate::fast::Access, addr: Value) {
        if let Some(hoisted) = self.hoisted.iter().find(|hoisted| hoisted.addr == addr && hoisted.bytes == access.bytes()) {
            // 項目の番地・頁・領域の番地は周の前に計算してあり、周の中では変わらない (項目の中身はアクセスごとに読み直す)。
            crate::fast::open_known_reuse(&mut self.code, access, local(self.block, addr), hoisted.entry, self.wide, self.bases, crate::fast::Find::Ready(hoisted.page, hoisted.region));
            return;
        }
        let reuse = self.located == Some(addr);
        crate::fast::open_known_reuse(&mut self.code, access, local(self.block, addr), self.entry, self.wide, self.bases, if reuse { crate::fast::Find::Reuse(self.block.constant(addr)) } else { crate::fast::Find::Locate(self.block.constant(addr)) });
        self.located = Some(addr);
    }

    /// 作用 `effect` (作用 `k`、命令 `step` の中、命令の後の状態は `after`)。失敗したら命令の前の
    /// 状態で抜ける。
    #[flux_rs::spec(fn(&mut Self, u32, Effect, Option<Step>, u32, Step) -> ())]
    pub(super) fn effect(&mut self, k: u32, effect: Effect, before: Option<Step>, step: u32, after: Step) {
        // 半分の局所変数を使う作用の前に、写しの方が新しい XMM を半分へ戻す (パックの計算の結果)。
        self.settle_halves(k, effect);
        match effect {
            Effect::Load { addr, width } => {
                let len = width.bytes();
                self.open_fast(crate::fast::Access::Load(width), addr);
                self.op(Instruction::LocalGet(local(self.block, addr)));
                self.konst(len);
                self.op(Instruction::Call(Import::Load.index()));
                self.exit_if(before, step, Code::Fault);
                self.konst(0);
                self.op(match width {
                    sake_cpu::Width::W8 => Instruction::I32Load8U(at(abi::SCRATCH, 0)),
                    sake_cpu::Width::W16 => Instruction::I32Load16U(at(abi::SCRATCH, 1)),
                    sake_cpu::Width::W32 => Instruction::I32Load(at(abi::SCRATCH, 2)),
                });
                crate::fast::close(&mut self.code);
                self.yielded(k);
            }
            // 受け渡しの領域へ写す (欄の読み出しがすぐ後に続く: Block::well_formed)。直前に 8 バイト書いた番地と
            // 同じなら、書いた値 (書き込みが成功した道ではメモリの内容そのもの) を写すだけにする: 書き込める頁は
            // 読めるので読み出しは失敗せず、間に他の書き込みが無ければ内容は変わらない。
            Effect::LoadWide { addr, span } => {
                if span == sake_ssa::ir::Span::Eight && self.forwarded == Some(addr) {
                    self.konst(0);
                    self.op(Instruction::LocalGet(self.x87.locals.fwd));
                    self.op(Instruction::I64Store(crate::fast::at_scratch(0)));
                } else {
                    self.open_fast(crate::fast::Access::LoadWide(span), addr);
                    self.op(Instruction::LocalGet(local(self.block, addr)));
                    self.konst(span.bytes());
                    self.op(Instruction::Call(Import::Load.index()));
                    self.exit_if(before, step, Code::Fault);
                    crate::fast::close(&mut self.code);
                }
            }
            // 受け渡しの領域から (組で直に読む XMM の書き込みだけが使うなら何も作らない)。
            Effect::LoadLane { of: _, lane } => {
                if self.xmm.silent.get(usize::clamped(k)).copied().absent(Absent::PastEnd, false) {
                    return;
                }
                self.konst(0);
                self.op(Instruction::I32Load(at(abi::SCRATCH.saturating_add(u32::from(lane).saturating_mul(4)), 2)));
                self.yielded(k);
            }
            Effect::StoreWide { addr, chunk } => {
                // 見える書き込みは SSA の転送が読み出しを除くので、x87 の書き込みの転送は忘れるだけ。
                self.forwarded = None;
                let span = chunk.span();
                // 値が XMM の半分の欄の組なら、半分の局所変数から 8 バイトずつ書く ([`super::xmm::Plan::store_halves`])。
                let halves = self.xmm.store_halves.get(usize::clamped(k)).copied().flatten();
                let wide = if let Some([low, high]) = halves { crate::fast::Wide::Halves([self.half_local(low), self.half_local(high)]) } else {
                    let mut lanes = [0u32; 4];
                    for (slot, lane) in lanes.iter_mut().zip(chunk.lanes()) {
                        *slot = local(self.block, *lane);
                    }
                    crate::fast::Wide::Lanes(lanes)
                };
                self.open_fast(crate::fast::Access::StoreWide(span, wide), addr);
                match halves {
                    Some(halves) => {
                        for (at, half) in (0..span.bytes()).step_by(8).zip(halves) {
                            self.konst(0);
                            self.op(Instruction::LocalGet(self.half_local(half)));
                            self.op(Instruction::I64Store(crate::fast::at_scratch(at)));
                        }
                    }
                    None => {
                        for (at_lane, lane) in (0u32..).zip(chunk.lanes()) {
                            self.konst(0);
                            self.value(*lane);
                            self.op(Instruction::I32Store(at(abi::SCRATCH.saturating_add(at_lane.saturating_mul(4)), 2)));
                        }
                    }
                }
                self.block_transfer(addr, span.bytes(), before, step, after);
                crate::fast::close(&mut self.code);
            }
            Effect::XmmLoad { xmm, lane } => self.xmm_load(k, xmm, lane),
            Effect::XmmStore { xmm, lane, value } => self.xmm_store(k, xmm, lane, value),
            // MXCSR はブロックが変えないので、入口で写した状態の記憶の値がいつも今の値。
            Effect::Mxcsr => {
                self.konst(0);
                self.op(Instruction::I32Load(at(abi::MXCSR, 2)));
                self.yielded(k);
            }
            Effect::Float(float) => self.float(k, float, before, step),
            // 待つ確かめは、すぐ後の命令の入口の確かめと同じ。
            Effect::X87Wait if self.mmx.plan.any => self.mmx_enter(before, step),
            Effect::X87Wait => self.x87_enter(before, step),
            Effect::X87(x87) => {
                match x87.op {
                    Unit::X87(op) => {
                        self.x87.copied = self.x87_copied(k);
                        self.x87(k, op, x87, before, step, after);
                    }
                    Unit::Mmx(op) => self.mmx(k, op, x87, before, step, after),
                }
            }
            Effect::Store { addr, value, width } => {
                self.forwarded = None;
                let len = width.bytes();
                self.open_fast(crate::fast::Access::Store(width, local(self.block, value)), addr);
                self.konst(0);
                self.op(Instruction::LocalGet(local(self.block, value)));
                self.op(match width {
                    sake_cpu::Width::W8 => Instruction::I32Store8(at(abi::SCRATCH, 0)),
                    sake_cpu::Width::W16 => Instruction::I32Store16(at(abi::SCRATCH, 1)),
                    sake_cpu::Width::W32 => Instruction::I32Store(at(abi::SCRATCH, 2)),
                });
                self.block_transfer(addr, len, before, step, after);
                crate::fast::close(&mut self.code);
            }
            // 例外は命令の前の状態で抜け、種類と値を受け渡しの領域に書く (解釈器の例外と同じ形)。
            // 条件が定数の 0 なら起きない (定数で割るときの #DE など、畳み込みで起きえないと決まっても
            // 作用には残る): 検査も中身も書かない。
            Effect::Trap { when, trap } => {
                if self.block.constant(when) != Some(0) {
                    self.value(when);
                    self.op(Instruction::If(wasm_encoder::BlockType::Empty));
                    crate::emit::store_trap(&mut self.code, trap);
                    self.exit(before, step, Code::Trap);
                    self.op(Instruction::End);
                }
            }
        }
    }

    /// スタックの上の i32 を作用 `k` の値の局所変数へ置く (値を使わなければ捨てる)。
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    pub(in crate::tier) fn yielded(&mut self, k: u32) {
        if let Some(at_node) = usize::try_from(k).ok().and_then(|at| self.loaded.get(at)).copied().flatten() {
            self.op(Instruction::LocalSet(FIRST_VALUE.saturating_add(u32::clamped(at_node))));
            if let Some(slot) = self.done.get_mut(at_node) {
                *slot = true;
            }
        } else {
            self.op(Instruction::Drop);
        }
    }

    /// 受け渡しの領域の `len` バイトを `addr` へ書く。失敗したら命令の前の状態 `before` で抜け、
    /// 実行中のブロックの命令を書き換えたら ([`Stored::Code`]) この命令の後の状態 `after` で抜ける
    /// (続きは書き換えた後のバイトから翻訳し直す)。
    #[flux_rs::spec(fn(&mut Self, Value, u32, Option<Step>, u32, Step) -> ())]
    fn block_transfer(&mut self, addr: Value, len: u32, before: Option<Step>, step: u32, after: Step) {
        self.transfer_with(addr, len, before, step, after, |_| {});
    }

    /// block_transfer と同じ。失敗の抜け道と書き換えの抜け道の間で `between` を呼ぶ (x87 の命令は、書き換えの抜け道が
    /// 命令の後の x87 の状態を書くように、ここで翻訳の途中の状態を命令の後にする)。
    #[flux_rs::spec(fn<F>(&mut Self, Value, u32, Option<Step>, u32, Step, F) -> ())]
    pub(in crate::tier) fn transfer_with<F: FnOnce(&mut Self)>(&mut self, addr: Value, len: u32, before: Option<Step>, step: u32, after: Step, between: F) {
        self.op(Instruction::LocalGet(local(self.block, addr)));
        self.konst(len);
        self.op(Instruction::Call(Import::Store.index()));
        self.op(Instruction::LocalTee(self.status));
        self.op(Instruction::I32Const(Stored::Fault.number()));
        self.op(Instruction::I32Eq);
        self.exit_if(before, step, Code::Fault);
        between(self);
        self.op(Instruction::LocalGet(self.status));
        self.op(Instruction::I32Const(Stored::Code.number()));
        self.op(Instruction::I32Eq);
        self.exit_if(Some(after), step.saturating_add(1), Code::Next);
    }
}

