//! 番地の計算と、ゲストのメモリの読み書き。

use sake_cpu::inst::{AddrSize, MemRef, Seg};
use sake_cpu::Width;
use wasm_encoder::Instruction;
use crate::abi::{self, Code, Import, Stored};
use crate::fast;
use super::{Emit, Local, WROTE, at};

impl Emit {
    /// 積んだ番地を番地の幅で回す。32 ビットなら何も足さない。
    pub(super) fn wrap(&mut self, addr: AddrSize) {
        match addr {
            AddrSize::A32 => {}
            AddrSize::A16 => {
                self.konst(addr.mask());
                self.op(Instruction::I32And);
            }
        }
    }

    /// セグメント `seg` の基底 (平らなら 0、FS・GS は状態の記憶から) を積む命令を足す。
    pub(super) fn segment(&mut self, seg: Seg) {
        match seg {
            Seg::Flat => self.konst(0),
            Seg::Fs => {
                self.konst(0);
                self.op(Instruction::I32Load(at(abi::FS_BASE, 2)));
            }
            Seg::Gs => {
                self.konst(0);
                self.op(Instruction::I32Load(at(abi::GS_BASE, 2)));
            }
        }
    }

    /// アドレス (局所変数)。`next` なら命令の後のレジスタで計算する。
    pub(super) fn address(&mut self, mem: MemRef, next: bool) -> Local {
        self.segment(mem.seg);
        self.offset(mem, next);
        self.op(Instruction::I32Add);
        self.keep()
    }

    /// `addr` から `width` を読む。失敗したら Fault で抜ける。
    #[flux_rs::spec(fn(&mut Self, Width, Local, u32) -> Local)]
    pub(super) fn load(&mut self, width: Width, addr: Local, eip: u32) -> Local {
        self.fast(fast::Access::Load(width), addr);
        self.get(addr);
        self.konst(width.bytes());
        self.call(Import::Load);
        self.exit_if(Code::Fault, eip);
        self.konst(0);
        self.op(match width {
            Width::W8 => Instruction::I32Load8U(at(abi::SCRATCH, 0)),
            Width::W16 => Instruction::I32Load16U(at(abi::SCRATCH, 1)),
            Width::W32 => Instruction::I32Load(at(abi::SCRATCH, 2)),
        });
        self.close();
        self.keep()
    }

    /// 速い経路 ([`fast`]) を書き、遅い経路の前で止める。遅い経路の後で [`Emit::close`] で閉じる。
    pub(super) fn fast(&mut self, access: fast::Access, addr: Local) {
        let entry = self.temp();
        fast::open(&mut self.code, access, addr.0, entry.0, entry.0, fast::Bases::State);
        self.depth = self.depth.saturating_add(1);
    }

    /// `value` を `addr` へ書く。失敗したら Fault で抜ける。
    #[flux_rs::spec(fn(&mut Self, Width, Local, Local, u32) -> ())]
    pub(super) fn store(&mut self, width: Width, addr: Local, value: Local, eip: u32) {
        self.fast(fast::Access::Store(width, value.0), addr);
        self.konst(0);
        self.get(value);
        self.op(match width {
            Width::W8 => Instruction::I32Store8(at(abi::SCRATCH, 0)),
            Width::W16 => Instruction::I32Store16(at(abi::SCRATCH, 1)),
            Width::W32 => Instruction::I32Store(at(abi::SCRATCH, 2)),
        });
        self.block_transfer(Import::Store, addr, width.bytes(), eip);
        self.close();
    }

    /// `len` バイトを受け渡しの領域と `addr` の間で読み書きする。失敗したら Fault で抜ける。
    /// 書き込みが実行中のブロックの命令を変えたら ([`Stored::Code`])、それを覚えておき、次の
    /// 命令の初めで抜ける ([`Emit::begin`])。
    #[flux_rs::spec(fn(&mut Self, Import, Local, u32, u32) -> ())]
    pub(super) fn block_transfer(&mut self, import: Import, addr: Local, len: u32, eip: u32) {
        self.get(addr);
        self.konst(len);
        self.call(import);
        match import {
            Import::Store => {
                let status = self.keep();
                self.get(status);
                self.op(Instruction::I32Const(Stored::Fault.number()));
                self.op(Instruction::I32Eq);
                self.exit_if(Code::Fault, eip);
                self.get(status);
                self.op(Instruction::I32Const(Stored::Code.number()));
                self.op(Instruction::I32Eq);
                self.op(Instruction::LocalGet(WROTE));
                self.op(Instruction::I32Or);
                self.op(Instruction::LocalSet(WROTE));
            }
            Import::Load
            | Import::Add
            | Import::Sub
            | Import::Logic
            | Import::Inc
            | Import::Dec
            | Import::Neg
            | Import::Shift
            | Import::DoubleShift
            | Import::MulDiv
            | Import::ImulTruncating
            | Import::BitScan
            | Import::BitTest
            | Import::Cond
            | Import::Popped
            | Import::Pushed => self.exit_if(Code::Fault, eip),
        }
    }

    /// 前の命令が実行中のブロックの命令を書き換えていたら、`eip` (次に実行する命令) で抜ける。
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    pub(super) fn rewritten(&mut self, eip: u32) {
        self.op(Instruction::LocalGet(WROTE));
        self.exit_if(Code::Next, eip);
    }
}
