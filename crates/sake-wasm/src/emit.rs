//! 一つのブロックの Wasm を作る。
//!
//! 生成する関数 `run` の形:
//!
//! ```text
//! レジスタ・フラグを記憶から局所変数へ読む。命令の数を 0 にする。
//! block $exit
//!   TF が立っていれば Interpret で抜ける。
//!   命令ごとに: 実行量が尽きていれば Budget で抜ける。命令の作用。命令の数を 1 増やす。
//!   Next で抜ける (最後の命令の後)。
//! end
//! レジスタ・フラグ・EIP を記憶へ書き、命令の数を記憶へ足す。Next で、次の EIP につないだブロックが
//! あれば、残りの実行量でそこへ末尾呼び出しで移る ([`chain`])。でなければ理由を返す。
//! ```
//!
//! 一つの命令は、参照実行器と同じく、完了するか何も変えないかのどちらかである。命令の中の
//! レジスタとフラグの書き込みは影の局所変数へ書き、メモリの読み出しと (ただ一度の) 書き込みが
//! 全て成功した後で本物へ写す。読み出しか書き込みが失敗したら、写さずに Fault で抜ける。
//! 1・2・4 バイトのアクセスは、まず速い経路の表で引く ([`crate::fast`])。

mod ops;
mod wrap;

use crate::body::Body;
pub(crate) use self::wrap::{FLOAT_LOCALS, wrap, wrap_with};
use crate::head::Head;

use std::collections::BTreeMap;

use sake_cpu::exec::BlockLimit;
use sake_cpu::inst::{AddrSize, Inst, MemRef, Seg};
use sake_cpu::{Flags, Part, Reg, RegRef, Width};
use wasm_encoder::{
    BlockType, Instruction,
    MemArg, MemoryType, TypeSection, ValType,
};

use crate::abi::{self, Code, Import, Stored};
use crate::fast;
use crate::region::Regions;

/// 局所変数の番号。0 は引数 `budget`。
const STEPS: u32 = 1;
const FIRST_REG: u32 = 2;
const FLAGS: u32 = 10;
const CODE: u32 = 11;
const EXIT_EIP: u32 = 12;
/// 実行中のブロックの命令のバイトを書き換えたか (0 か 1)。
const WROTE: u32 = 13;
const FIRST_TEMP: u32 = 14;

/// 状態の記憶への読み書きの即値。
///
/// # 契約
/// - 後: 状態の記憶 (記憶 0) の `offset` への、揃え `align` の順序の指定の無い読み書きの即値
///
/// 篩型で絞らない: 位置はどの値でも (即値へ写すだけ)
#[flux_rs::spec(fn(u32, u32) -> MemArg)]
pub(crate) fn at(offset: u32, align: u32) -> MemArg {
    MemArg { offset: u64::from(offset), align, target: wasm_encoder::MemArgTarget::Memory(0), ordering: None }
}

/// 局所変数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Local(u32);

/// 一つの命令の中で書いたレジスタとフラグ (影)。
#[derive(Debug, Default)]
struct Shadow {
    regs: BTreeMap<u32, Local>,
    flags: Option<Local>,
}

/// 命令の列を作る途中の状態。
pub(crate) struct Emit {
    code: Body,
    /// `$exit` の中での入れ子の深さ。
    depth: u32,
    next_temp: u32,
    max_temp: u32,
    shadow: Shadow,
}

impl Emit {
    /// # 契約
    /// - 後: 空の命令の列 (入れ子 0、局所変数は FIRST_TEMP から、影なし)
    fn new() -> Emit {
        Emit { code: Body::default(), depth: 0, next_temp: FIRST_TEMP, max_temp: FIRST_TEMP, shadow: Shadow::default() }
    }

    /// # 契約
    /// - 後: 命令 `instruction` を末尾へ足す
    /// - 変える: self.code
    fn op(&mut self, instruction: Instruction<'static>) {
        self.code.push(instruction);
    }

    /// # 契約
    /// - 後: この命令の中でまだ使っていない局所変数 (使った数の最大を覚える)
    /// - 変える: self.max_temp, self.next_temp
    fn temp(&mut self) -> Local {
        let local = Local(self.next_temp);
        self.next_temp = self.next_temp.saturating_add(1);
        self.max_temp = self.max_temp.max(self.next_temp);
        local
    }

    /// # 契約
    /// - 後: 局所変数 `local` を積む命令を足す
    /// - 変える: self.code
    fn get(&mut self, local: Local) {
        self.op(Instruction::LocalGet(local.0));
    }

    /// # 契約
    /// - 後: スタックの上を局所変数 `local` へ移す命令を足す
    /// - 変える: self.code
    fn set(&mut self, local: Local) {
        self.op(Instruction::LocalSet(local.0));
    }

    /// # 契約
    /// - 後: 定数 `value` を積む命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    fn konst(&mut self, value: u32) {
        self.op(Instruction::I32Const(value.cast_signed()));
    }

    /// スタックの上の値を新しい局所変数へ移す。
    ///
    /// # 契約
    /// - 後: スタックの上の値を新しい局所変数へ移し、その局所変数を返す
    /// - 変える: self.code, self.max_temp, self.next_temp
    fn keep(&mut self) -> Local {
        let local = self.temp();
        self.set(local);
        local
    }

    /// # 契約
    /// - 後: import `import` を呼ぶ命令を足す
    /// - 変える: self.code
    fn call(&mut self, import: Import) {
        self.op(Instruction::Call(import.index()));
    }

    /// 条件のブロックを開く (スタックの上の i32 が 0 でなければ中を実行する)。
    ///
    /// # 契約
    /// - 後: スタックの上の i32 が 0 でなければ中を実行する if を開き、入れ子を一つ深くする
    /// - 変える: self.code, self.depth
    fn open_if(&mut self) {
        self.op(Instruction::If(BlockType::Empty));
        self.depth = self.depth.saturating_add(1);
    }

    /// # 契約
    /// - 後: 開いた構造を閉じ、入れ子を一つ浅くする
    /// - 変える: self.code, self.depth
    fn close(&mut self) {
        self.op(Instruction::End);
        self.depth = self.depth.saturating_sub(1);
    }

    /// `code` で抜ける。EIP は `eip` の局所変数の値。
    ///
    /// # 契約
    /// - 後: 理由 `code` と局所変数 `eip` の EIP を置いて `$exit` へ抜ける命令を足す
    /// - 変える: self.code
    fn exit_at(&mut self, code: Code, eip: Local) {
        self.op(Instruction::I32Const(code.number()));
        self.set(Local(CODE));
        self.get(eip);
        self.set(Local(EXIT_EIP));
        self.op(Instruction::Br(self.depth));
    }

    /// `code` で抜ける。EIP は定数。
    ///
    /// # 契約
    /// - 後: 理由 `code` と定数の EIP `eip` で `$exit` へ抜ける命令を足す
    /// - 変える: self.code, self.max_temp, self.next_temp
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Code, u32) -> ())]
    fn exit(&mut self, code: Code, eip: u32) {
        let local = self.temp();
        self.konst(eip);
        self.set(local);
        self.exit_at(code, local);
    }

    /// スタックの上の i32 が 0 でなければ `code` で抜ける。
    ///
    /// # 契約
    /// - 後: スタックの上の i32 が 0 でなければ `code` と `eip` で抜ける命令を足す
    /// - 変える: self.code, self.depth, self.max_temp, self.next_temp
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Code, u32) -> ())]
    fn exit_if(&mut self, code: Code, eip: u32) {
        self.open_if();
        self.exit(code, eip);
        self.close();
    }

    /// トラップの種類と値を書く。
    ///
    /// # 契約
    /// - 後: トラップ `trap` の種類と値を状態の記憶へ書く命令を足す
    /// - 変える: self.code
    fn trap(&mut self, trap: sake_cpu::inst::Trap) {
        store_trap(&mut self.code, trap);
    }

    // --- レジスタ ---

    /// 命令の前のレジスタ全体。
    ///
    /// # 契約
    /// - 後: 命令の前のレジスタ `reg` 全体を積む命令を足す
    /// - 変える: self.code
    fn old_reg(&mut self, reg: Reg) {
        self.op(Instruction::LocalGet(FIRST_REG.saturating_add(reg.number())));
    }

    /// 命令の後のレジスタ全体 (この命令で書いていれば影)。
    ///
    /// # 契約
    /// - 後: 命令の後のレジスタ `reg` 全体 (この命令で書いていれば影) を積む命令を足す
    /// - 変える: self.code
    fn next_reg(&mut self, reg: Reg) {
        match self.shadow.regs.get(&reg.number()).copied() {
            Some(local) => self.get(local),
            None => self.old_reg(reg),
        }
    }

    /// 全体の値から `part` を取り出す (スタックの上の値に施す)。
    ///
    /// # 契約
    /// - 後: スタックの上の全体の値から部分 `part` を取り出す (上位は 0) 命令を足す
    /// - 変える: self.code
    fn extract(&mut self, part: Part) {
        match part {
            Part::Low8 => {
                self.konst(0xFF);
                self.op(Instruction::I32And);
            }
            Part::High8 => {
                self.konst(8);
                self.op(Instruction::I32ShrU);
                self.konst(0xFF);
                self.op(Instruction::I32And);
            }
            Part::Low16 => {
                self.konst(0xFFFF);
                self.op(Instruction::I32And);
            }
            Part::Full => {}
        }
    }

    /// 命令の前のレジスタの一部。
    ///
    /// # 契約
    /// - 後: 命令の前のレジスタの部分 `at` を積む命令を足す
    /// - 変える: self.code
    fn old_part(&mut self, at: RegRef) {
        self.old_reg(at.reg);
        self.extract(at.part);
    }

    /// レジスタの影 (無ければ命令の前の値で作る)。
    ///
    /// # 契約
    /// - 後: レジスタ `reg` の影の局所変数 (無ければ命令の前の値で作る)
    /// - 変える: self.code, self.max_temp, self.next_temp, self.shadow
    fn shadow_reg(&mut self, reg: Reg) -> Local {
        if let Some(local) = self.shadow.regs.get(&reg.number()).copied() {
            return local;
        }
        self.old_reg(reg);
        let local = self.keep();
        self.shadow.regs.insert(reg.number(), local);
        local
    }

    /// `value` をレジスタの一部へ書く (影へ。他の部分は変えない)。
    ///
    /// # 契約
    /// - 後: 局所変数 `value` をレジスタの部分 `at` の影へ書く命令を足す (他の部分は変えない)
    /// - 変える: self.code, self.max_temp, self.next_temp, self.shadow
    fn set_part(&mut self, at: RegRef, value: Local) {
        let shadow = self.shadow_reg(at.reg);
        let (keep, shift, mask) = match at.part {
            Part::Low8 => (!0xFFu32, 0, 0xFFu32),
            Part::High8 => (!0xFF00u32, 8, 0xFFu32),
            Part::Low16 => (!0xFFFFu32, 0, 0xFFFFu32),
            Part::Full => (0, 0, u32::MAX),
        };
        self.get(shadow);
        self.konst(keep);
        self.op(Instruction::I32And);
        self.get(value);
        self.konst(mask);
        self.op(Instruction::I32And);
        if shift != 0 {
            self.konst(shift);
            self.op(Instruction::I32Shl);
        }
        self.op(Instruction::I32Or);
        self.set(shadow);
    }

    /// `when` が 0 でなければ `value` をレジスタの一部へ書く。影は条件の外で作る (条件が
    /// 成り立たなかったときも、影が命令の前の値を持つように)。
    ///
    /// # 契約
    /// - 後: `when` が 0 でなければ `value` をレジスタの部分 `at` へ書く命令を足す。影は条件の外で作る
    /// - 変える: self.code, self.depth, self.max_temp, self.next_temp, self.shadow
    fn set_part_when(&mut self, when: Local, at: RegRef, value: Local) {
        self.shadow_reg(at.reg);
        self.get(when);
        self.open_if();
        self.set_part(at, value);
        self.close();
    }

    /// `value` をレジスタ全体へ書く。
    ///
    /// # 契約
    /// - 後: 局所変数 `value` をレジスタ `reg` 全体の影へ書く命令を足す
    /// - 変える: self.code, self.max_temp, self.next_temp, self.shadow
    fn set_reg(&mut self, reg: Reg, value: Local) {
        self.set_part(RegRef { reg, part: Part::Full }, value);
    }

    // --- フラグ ---

    /// # 契約
    /// - 後: 命令の前の EFLAGS を積む命令を足す
    /// - 変える: self.code
    fn old_flags(&mut self) {
        self.op(Instruction::LocalGet(FLAGS));
    }

    /// # 契約
    /// - 後: EFLAGS の影の局所変数 (無ければ命令の前の値で作る)
    /// - 変える: self.code, self.max_temp, self.next_temp, self.shadow
    fn shadow_flags(&mut self) -> Local {
        if let Some(local) = self.shadow.flags {
            return local;
        }
        self.old_flags();
        let local = self.keep();
        self.shadow.flags = Some(local);
        local
    }

    /// 命令の後のフラグ。
    ///
    /// # 契約
    /// - 後: 命令の後の EFLAGS (書いていれば影) を積む命令を足す
    /// - 変える: self.code
    fn next_flags(&mut self) {
        match self.shadow.flags {
            Some(local) => self.get(local),
            None => self.old_flags(),
        }
    }

    /// フラグの `mask` を `value` の同じビットにする (影へ)。`Update::apply` と同じ。
    ///
    /// # 契約
    /// - 後: EFLAGS の影の `mask` のビットを `value` の同じビットにする命令を足す (Update::apply と同じ)
    /// - 変える: self.code, self.max_temp, self.next_temp, self.shadow
    fn apply(&mut self, mask: Local, value: Local) {
        let flags = self.shadow_flags();
        self.get(flags);
        self.get(mask);
        self.op(Instruction::I32Const(-1));
        self.op(Instruction::I32Xor);
        self.op(Instruction::I32And);
        self.get(value);
        self.get(mask);
        self.op(Instruction::I32And);
        self.op(Instruction::I32Or);
        self.set(flags);
    }

    /// 定数の `mask` と `value` でフラグを書く。
    ///
    /// # 契約
    /// - 後: 定数の `mask` と `value` で EFLAGS の影を書く命令を足す
    /// - 変える: self.code, self.max_temp, self.next_temp, self.shadow
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> ())]
    fn apply_const(&mut self, mask: u32, value: u32) {
        let (m, v) = (self.temp(), self.temp());
        self.konst(mask);
        self.set(m);
        self.konst(value);
        self.set(v);
        self.apply(m, v);
    }

    /// 命令の前のフラグの `bit` が立っているか (スタックへ 0 か 1)。
    ///
    /// # 契約
    /// - 後: 命令の前の EFLAGS の `bit` が立っているか (0 か 1) を積む命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: ビットはどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    fn old_flag(&mut self, bit: u32) {
        self.old_flags();
        self.konst(bit);
        self.op(Instruction::I32And);
        self.op(Instruction::I32Const(0));
        self.op(Instruction::I32Ne);
    }

    // --- メモリ ---

    /// 実効アドレス (セグメントの基底を足す前、命令の前のレジスタで)。
    ///
    /// # 契約
    /// - 後: `mem` の実効アドレス (セグメントの基底を足す前、番地の幅で回す。`next` なら命令の後のレジスタで) を積む命令を足す
    /// - 変える: self.code
    fn offset(&mut self, mem: MemRef, next: bool) {
        self.konst(mem.disp);
        if let Some(base) = mem.base {
            if next { self.next_reg(base) } else { self.old_reg(base) }
            self.op(Instruction::I32Add);
        }
        if let Some((index, scale)) = mem.index {
            if next { self.next_reg(index) } else { self.old_reg(index) }
            self.konst(u32::from(scale & 3));
            self.op(Instruction::I32Shl);
            self.op(Instruction::I32Add);
        }
        self.wrap(mem.addr);
    }

    /// 積んだ番地を番地の幅で回す。32 ビットなら何も足さない。
    ///
    /// # 契約
    /// - 前: スタックの上に番地がある @caller
    /// - 後: 16 ビットの番地なら 0xFFFF との論理積を足し、32 ビットなら何も足さない
    /// - 変える: self.code
    fn wrap(&mut self, addr: AddrSize) {
        match addr {
            AddrSize::A32 => {}
            AddrSize::A16 => {
                self.konst(addr.mask());
                self.op(Instruction::I32And);
            }
        }
    }

    /// # 契約
    /// - 後: セグメント `seg` の基底 (平らなら 0、FS・GS は状態の記憶から) を積む命令を足す
    /// - 変える: self.code
    fn segment(&mut self, seg: Seg) {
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
    ///
    /// # 契約
    /// - 後: `mem` の番地 (セグメントの基底を足した後) を計算して局所変数に置き、その局所変数を返す
    /// - 変える: self.code, self.max_temp, self.next_temp
    fn address(&mut self, mem: MemRef, next: bool) -> Local {
        self.segment(mem.seg);
        self.offset(mem, next);
        self.op(Instruction::I32Add);
        self.keep()
    }

    /// `addr` から `width` を読む。失敗したら Fault で抜ける。
    ///
    /// # 契約
    /// - 後: 速い経路で、外れたら import で `addr` から幅 `width` を読む命令を足し、値の局所変数を返す。失敗したら Fault と `eip` で抜ける
    /// - 変える: self.code, self.depth, self.max_temp, self.next_temp
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Width, Local, u32) -> Local)]
    fn load(&mut self, width: Width, addr: Local, eip: u32) -> Local {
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
    ///
    /// # 契約
    /// - 後: アクセス `access` の速い経路を書き、遅い経路の前で止める (遅い経路の後で close が閉じる)
    /// - 変える: self.code, self.depth, self.max_temp, self.next_temp
    fn fast(&mut self, access: fast::Access, addr: Local) {
        let entry = self.temp();
        fast::open(&mut self.code, access, addr.0, entry.0, fast::Bases::State);
        self.depth = self.depth.saturating_add(1);
    }

    /// `value` を `addr` へ書く。失敗したら Fault で抜ける。
    ///
    /// # 契約
    /// - 後: 速い経路で、外れたら block_transfer で `value` の下位 `width` を `addr` へ書く命令を足す
    /// - 変える: self.code, self.depth, self.max_temp, self.next_temp
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Width, Local, Local, u32) -> ())]
    fn store(&mut self, width: Width, addr: Local, value: Local, eip: u32) {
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
    ///
    /// # 契約
    /// - 後: `len` バイトを受け渡しの領域と `addr` の間で import `import` で読み書きする命令を足す。失敗したら Fault で抜け、書き込みが実行中のブロックの命令を変えたら覚える (次の命令の初めで抜ける)
    /// - 変える: self.code, self.depth, self.max_temp, self.next_temp
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Import, Local, u32, u32) -> ())]
    fn block_transfer(&mut self, import: Import, addr: Local, len: u32, eip: u32) {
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
    ///
    /// # 契約
    /// - 後: 前の命令が実行中のブロックの命令を書き換えていたら Next と `eip` で抜ける命令を足す
    /// - 変える: self.code, self.depth, self.max_temp, self.next_temp
    ///
    /// 篩型で絞らない: 番地はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    fn rewritten(&mut self, eip: u32) {
        self.op(Instruction::LocalGet(WROTE));
        self.exit_if(Code::Next, eip);
    }

    // --- 命令の区切り ---

    /// 命令の初め: 前の命令がブロックを書き換えていれば Next で、実行量が尽きていれば Budget で抜ける。
    ///
    /// # 契約
    /// - 後: 命令の初め: 影と局所変数を空にし、前の命令がブロックを書き換えていれば Next で、実行量が尽きていれば Budget で抜ける命令を足す
    /// - 変える: self.code, self.depth, self.max_temp, self.next_temp, self.shadow
    ///
    /// 篩型で絞らない: 番地はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    fn begin(&mut self, eip: u32) {
        self.shadow = Shadow::default();
        self.next_temp = FIRST_TEMP;
        self.rewritten(eip);
        self.op(Instruction::LocalGet(STEPS));
        self.op(Instruction::LocalGet(0));
        self.op(Instruction::I64GeU);
        self.exit_if(Code::Budget, eip);
    }

    /// 影を本物へ写し、命令の数を 1 増やす。
    ///
    /// # 契約
    /// - 後: 影をレジスタと EFLAGS へ写し、命令の数を一つ増やす命令を足す
    /// - 変える: self.code, self.shadow
    fn commit(&mut self) {
        let shadow = core::mem::take(&mut self.shadow);
        for (index, local) in shadow.regs {
            self.get(local);
            self.op(Instruction::LocalSet(FIRST_REG.saturating_add(index)));
        }
        if let Some(flags) = shadow.flags {
            self.get(flags);
            self.set(Local(FLAGS));
        }
        self.op(Instruction::LocalGet(STEPS));
        self.op(Instruction::I64Const(1));
        self.op(Instruction::I64Add);
        self.op(Instruction::LocalSet(STEPS));
    }
}

/// ブロックと受け口が import する記憶 (状態の記憶・ゲストの記憶) の型: 1 頁から、上限なし。
pub(crate) const SHARED_MEMORY: MemoryType = MemoryType { minimum: 1, maximum: None, memory64: false, shared: false, page_size_log2: None };

/// 状態の記憶 (記憶 0) とゲストの記憶 (記憶 1) の import を足す。
///
/// # 契約
/// - 後: `env.state` と `env.guest` をこの順に足す @test(a_block_module_is_the_head_and_a_code_section_like_wasm_encoder)
/// - 変える: imports
pub(crate) fn import_memories(imports: &mut wasm_encoder::ImportSection) {
    for name in ["state", "guest"] {
        imports.import("env", name, wasm_encoder::EntityType::Memory(SHARED_MEMORY));
    }
}

/// [`TargetProfile::OPTIMIZING`] が翻訳する前に参照実行器で走らせる回数 (docs/measurements.md で選んだ)。
pub const COLD_RUNS: u32 = 8;

/// [`TargetProfile::OPTIMIZING`] が、翻訳する入口と一緒に一つの module へまとめて翻訳する冷たい入口の、参照実行器で
/// 入った回数の下限 (docs/measurements.md「ブロックをまとめて読み込む」で選んだ)。
pub const WARM_RUNS: u32 = COLD_RUNS - COLD_RUNS / 4;

/// ブロックをどの段で翻訳するか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tiering {
    /// baseline だけ。
    Baseline,
    /// baseline で翻訳し、この回数だけ走ったら最適化の段 ([`crate::tier`]) で作り直す (二つの段を同じ
    /// コードで比べる試験の形)。
    After(u32),
    /// 初めから最適化の段で翻訳する。最初の命令を持ち上げないブロックはその命令だけの baseline の
    /// ブロックに、最適化の段で作れないブロックは baseline のブロックにする。冷たい入口を参照実行器で
    /// 数えてから翻訳するので、baseline で数える段は要らない (baseline の翻訳と V8 の読み込みが二度に
    /// ならない。docs/measurements.md「baseline を経ずに最適化の段で翻訳する」)。
    Direct,
}

/// 翻訳の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetProfile {
    /// 一つのブロックの命令の数の上限。参照実行器の区切り・baseline・最適化の段の全てがこの値を使う。
    pub block_limit: BlockLimit,
    /// どの段で翻訳するか。
    pub tiering: Tiering,
    /// 翻訳する前に、ブロックの入口へ参照実行器で何回入るか (0 なら初めて入るときに翻訳する)。
    /// 数回しか走らないコードは、翻訳と実行器の読み込み (V8 の `WebAssembly.Instance`) の方が
    /// 参照実行器で走らせるより重い。
    pub translate_after: u32,
    /// [`Tiering::Direct`] で入口を翻訳するとき、参照実行器でこの回数以上入った (もうすぐ翻訳する) 冷たい入口も
    /// 一緒に翻訳し、一つの module にまとめて読み込む ([`crate::batch`])。V8 の module ごとの固定費を分け合う。
    /// `translate_after` 以上ならまとめない。
    pub batch_after: u32,
    /// 最適化の段が、分岐でつながるブロックを一つの関数にまとめるか。
    pub regions: Regions,
}

impl TargetProfile {
    /// baseline: ゲストのメモリの 1・2・4 バイトのアクセスは速い経路の表で引き ([`crate::fast`])、
    /// 外れたら import の関数で読み書きする。演算は import の意味定義を呼ぶ。Wasm の機能は MVP と
    /// 複数の値の結果 (multi-value)、複数の記憶 (multi-memory)、参照型と末尾呼び出し (つなぎ) を使う。
    pub const BASELINE: TargetProfile = TargetProfile { block_limit: BlockLimit::MAX, tiering: Tiering::Baseline, translate_after: 0, batch_after: 0, regions: Regions::Joined };

    /// 入口へ `COLD_RUNS` 回入るまで参照実行器で走らせ、それを超えた入口を最適化の段で翻訳する。
    pub const OPTIMIZING: TargetProfile = TargetProfile { block_limit: BlockLimit::MAX, tiering: Tiering::Direct, translate_after: COLD_RUNS, batch_after: WARM_RUNS, regions: Regions::Joined };

    /// 初めて入るときから最適化の段で翻訳する (意味の差分の試験で、最適化の段を必ず通すため。持ち上げない・
    /// 作れないブロックは [`Tiering::Direct`] のとおり baseline になる)。
    pub const OPTIMIZED_AT_ONCE: TargetProfile = TargetProfile { block_limit: BlockLimit::MAX, tiering: Tiering::Direct, translate_after: 0, batch_after: 0, regions: Regions::Joined };
}

/// 翻訳した命令の列 (`eip`、命令) から module を作る。`end` はブロックの後の EIP。
///
/// # 契約
/// - 後: 命令の列 `insts` の baseline の module: TF が立っていれば何もせず Interpret、命令ごとに参照実行器と同じ意味、終わりで Next とつなぎ。状態の記憶とレジスタ・EFLAGS を読み書きし、実行した命令の数を足す @test(every_kind_of_instruction_runs_the_same_as_the_reference)
///
/// 篩型で絞らない: 番地はどの値でも (module のバイト列を作るだけ)
#[flux_rs::spec(fn(&Head, &[(u32, Inst)], u32) -> Vec<u8>)]
pub(crate) fn module(head: &Head, insts: &[(u32, Inst)], end: u32) -> Vec<u8> {
    let mut emit = Emit::new();
    let start = insts.first().map_or(end, |(eip, _)| *eip);
    emit.op(Instruction::Block(BlockType::Empty));
    emit.old_flag(Flags::TF);
    emit.exit_if(Code::Interpret, start);
    for (eip, inst) in insts {
        let next = eip.wrapping_add(u32::from(inst.len));
        emit.begin(*eip);
        ops::instruction(&mut emit, *eip, next, inst.op);
    }
    emit.exit(Code::Next, end);
    emit.op(Instruction::End);

    let mut body = Body::default();
    enter(&mut body, start);
    // 記憶からレジスタとフラグを読む。
    for index in 0..8u32 {
        body.push(Instruction::I32Const(0));
        body.push(Instruction::I32Load(at(abi::REGS.saturating_add(index.saturating_mul(4)), 2)));
        body.push(Instruction::LocalSet(FIRST_REG.saturating_add(index)));
    }
    body.push(Instruction::I32Const(0));
    body.push(Instruction::I32Load(at(abi::FLAGS, 2)));
    body.push(Instruction::LocalSet(FLAGS));
    crate::chain::materialize(&mut body, FLAGS, head.flags());
    body.append(&emit.code);
    for index in 0..8u32 {
        body.push(Instruction::I32Const(0));
        body.push(Instruction::LocalGet(FIRST_REG.saturating_add(index)));
        body.push(Instruction::I32Store(at(abi::REGS.saturating_add(index.saturating_mul(4)), 2)));
    }
    for (local, offset) in [(FLAGS, abi::FLAGS), (EXIT_EIP, abi::EIP)] {
        body.push(Instruction::I32Const(0));
        body.push(Instruction::LocalGet(local));
        body.push(Instruction::I32Store(at(offset, 2)));
    }
    let used = [Instruction::LocalGet(STEPS)];
    add_steps(&mut body, Counter::Baseline, &used);
    body.push(Instruction::LocalGet(CODE));
    body.push(Instruction::I32Const(Code::Next.number()));
    body.push(Instruction::I32Eq);
    body.push(Instruction::If(BlockType::Empty));
    chain(&mut body, EXIT_EIP, &used, head.chain());
    body.push(Instruction::End);
    body.push(Instruction::LocalGet(CODE));
    body.push(Instruction::End);
    wrap(head, &body, emit.max_temp.saturating_sub(STEPS.saturating_add(1)))
}

/// 入口: 状態の記憶の [`abi::RUNNING`] に、このブロックの先頭 `start` を書く。
///
/// # 契約
/// - 後: 状態の記憶の RUNNING にブロックの先頭 `start` を書く命令を足す
/// - 変える: body.bytes, body.depth
///
/// 篩型で絞らない: 番地はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Body, u32) -> ())]
pub(crate) fn enter(body: &mut Body, start: u32) {
    body.push(Instruction::I32Const(0));
    body.push(Instruction::I32Const(start.cast_signed()));
    body.push(Instruction::I32Store(at(abi::RUNNING, 2)));
}

/// 状態の記憶の、命令の数を数える欄。基本の段のブロックは [`Counter::Baseline`] へ、最適化の段の
/// ブロックは [`Counter::Optimized`] へだけ足す (全ての命令の数は二つの和)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Counter {
    /// 基本の段のブロックが実行した命令 ([`abi::BASELINE_STEPS`])。
    Baseline,
    /// 最適化の段のブロックが実行した命令 ([`abi::OPTIMIZED_STEPS`])。
    Optimized,
}

/// トラップ `trap` の種類と値を状態の記憶へ書く (解釈器・基本の層・最適化の層で同じ形)。
///
/// # 契約
/// - 後: トラップ `trap` の種類と値を状態の記憶へ書く命令を `body` に足す
/// - 変える: body.bytes, body.depth
pub(crate) fn store_trap(body: &mut Body, trap: sake_cpu::inst::Trap) {
    let (kind, value) = abi::trap_code(trap);
    body.push(Instruction::I32Const(0));
    body.push(Instruction::I32Const(kind));
    body.push(Instruction::I32Store(at(abi::TRAP_KIND, 2)));
    body.push(Instruction::I32Const(0));
    body.push(Instruction::I32Const(value));
    body.push(Instruction::I32Store(at(abi::TRAP_VALUE, 2)));
}

/// 状態の記憶の `counter` の欄に、このブロックが実行した命令の数 (`used` が積む i64) を足す。
///
/// # 契約
/// - 後: 状態の記憶の `counter` の欄 (BASELINE_STEPS か OPTIMIZED_STEPS) に、`used` が積む命令の数を足す命令を足す @test(a_loop_mixing_tiers_counts_each_block_in_its_own_tier)
/// - 変える: body.bytes, body.depth
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Body, Counter, &[Instruction]) -> ())]
pub(crate) fn add_steps(body: &mut Body, counter: Counter, used: &[Instruction<'static>]) {
    let offset = match counter {
        Counter::Baseline => abi::BASELINE_STEPS,
        Counter::Optimized => abi::OPTIMIZED_STEPS,
    };
    body.push(Instruction::I32Const(0));
    body.push(Instruction::I32Const(0));
    body.push(Instruction::I64Load(at(offset, 3)));
    body.extend(used.iter().cloned());
    body.push(Instruction::I64Add);
    body.push(Instruction::I64Store(at(offset, 3)));
}

/// ブロックの終わりまで実行して抜けるところ (状態は記憶へ書いた後): 残りの実行量と次の EIP (局所変数
/// `eip`) で、つなぎの module の `env.chain` ([`crate::chain`]) を末尾呼び出しする。`chain` は欄の印が
/// 同じ EIP で欄に関数があればその関数へ移り、でなければ Next を返す。`used` はこのブロックが実行した
/// 命令の数 (i64) を積む。`function` は `env.chain` の関数の番号 ([`Head::chain`])。
///
/// # 契約
/// - 後: 残りの実行量と局所変数 `eip` の次の EIP で、`env.chain` の関数 `function` を末尾呼び出しする命令を足す
/// - 変える: body.bytes, body.depth
///
/// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
#[flux_rs::spec(fn(&mut Body, u32, &[Instruction], u32) -> ())]
pub(crate) fn chain(body: &mut Body, eip: u32, used: &[Instruction<'static>], function: u32) {
    body.push(Instruction::LocalGet(0));
    body.extend(used.iter().cloned());
    body.push(Instruction::I64Sub);
    body.push(Instruction::LocalGet(eip));
    body.push(Instruction::ReturnCall(function));
}

/// ブロックの import `import` の関数の型 (i32 の引数と結果) を `types` に足す。
///
/// # 契約
/// - 後: import `import` の関数の型 (i32 の引数と結果) を `types` に足す
/// - 変える: types
pub(crate) fn import_type(types: &mut TypeSection, import: Import) {
    let (params, results) = import.arity();
    types.ty().function(vec![ValType::I32; usize::from(params)], vec![ValType::I32; usize::from(results)]);
}

