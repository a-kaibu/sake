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

use std::collections::BTreeMap;

use sake_cpu::inst::{Inst, MemRef, Seg};
use sake_cpu::{Flags, Part, Reg, RegRef, Width};
use wasm_encoder::{
    BlockType, CodeSection, EntityType, ExportKind, ExportSection, Function, FunctionSection, ImportSection, Instruction,
    MemArg, MemoryType, Module, RefType, TableType, TypeSection, ValType,
};

use crate::abi::{self, Code, Import, Stored};
use crate::fast;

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
    code: Vec<Instruction<'static>>,
    /// `$exit` の中での入れ子の深さ。
    depth: u32,
    next_temp: u32,
    max_temp: u32,
    shadow: Shadow,
}

impl Emit {
    fn new() -> Emit {
        Emit { code: Vec::new(), depth: 0, next_temp: FIRST_TEMP, max_temp: FIRST_TEMP, shadow: Shadow::default() }
    }

    fn op(&mut self, instruction: Instruction<'static>) {
        self.code.push(instruction);
    }

    fn temp(&mut self) -> Local {
        let local = Local(self.next_temp);
        self.next_temp = self.next_temp.saturating_add(1);
        self.max_temp = self.max_temp.max(self.next_temp);
        local
    }

    fn get(&mut self, local: Local) {
        self.op(Instruction::LocalGet(local.0));
    }

    fn set(&mut self, local: Local) {
        self.op(Instruction::LocalSet(local.0));
    }

    fn konst(&mut self, value: u32) {
        self.op(Instruction::I32Const(value.cast_signed()));
    }

    /// スタックの上の値を新しい局所変数へ移す。
    fn keep(&mut self) -> Local {
        let local = self.temp();
        self.set(local);
        local
    }

    fn call(&mut self, import: Import) {
        self.op(Instruction::Call(import.index()));
    }

    /// 条件のブロックを開く (スタックの上の i32 が 0 でなければ中を実行する)。
    fn open_if(&mut self) {
        self.op(Instruction::If(BlockType::Empty));
        self.depth = self.depth.saturating_add(1);
    }

    fn close(&mut self) {
        self.op(Instruction::End);
        self.depth = self.depth.saturating_sub(1);
    }

    /// `code` で抜ける。EIP は `eip` の局所変数の値。
    fn exit_at(&mut self, code: Code, eip: Local) {
        self.op(Instruction::I32Const(code.number()));
        self.set(Local(CODE));
        self.get(eip);
        self.set(Local(EXIT_EIP));
        self.op(Instruction::Br(self.depth));
    }

    /// `code` で抜ける。EIP は定数。
    fn exit(&mut self, code: Code, eip: u32) {
        let local = self.temp();
        self.konst(eip);
        self.set(local);
        self.exit_at(code, local);
    }

    /// スタックの上の i32 が 0 でなければ `code` で抜ける。
    fn exit_if(&mut self, code: Code, eip: u32) {
        self.open_if();
        self.exit(code, eip);
        self.close();
    }

    /// トラップの種類と値を書く。
    fn trap(&mut self, trap: sake_cpu::inst::Trap) {
        let (kind, value) = abi::trap_code(trap);
        self.konst(0);
        self.op(Instruction::I32Const(kind));
        self.op(Instruction::I32Store(at(abi::TRAP_KIND, 2)));
        self.konst(0);
        self.op(Instruction::I32Const(value));
        self.op(Instruction::I32Store(at(abi::TRAP_VALUE, 2)));
    }

    // --- レジスタ ---

    /// 命令の前のレジスタ全体。
    fn old_reg(&mut self, reg: Reg) {
        self.op(Instruction::LocalGet(FIRST_REG.saturating_add(reg.number())));
    }

    /// 命令の後のレジスタ全体 (この命令で書いていれば影)。
    fn next_reg(&mut self, reg: Reg) {
        match self.shadow.regs.get(&reg.number()).copied() {
            Some(local) => self.get(local),
            None => self.old_reg(reg),
        }
    }

    /// 全体の値から `part` を取り出す (スタックの上の値に施す)。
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
    fn old_part(&mut self, at: RegRef) {
        self.old_reg(at.reg);
        self.extract(at.part);
    }

    /// レジスタの影 (無ければ命令の前の値で作る)。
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
    fn set_part_when(&mut self, when: Local, at: RegRef, value: Local) {
        self.shadow_reg(at.reg);
        self.get(when);
        self.open_if();
        self.set_part(at, value);
        self.close();
    }

    /// `value` をレジスタ全体へ書く。
    fn set_reg(&mut self, reg: Reg, value: Local) {
        self.set_part(RegRef { reg, part: Part::Full }, value);
    }

    // --- フラグ ---

    fn old_flags(&mut self) {
        self.op(Instruction::LocalGet(FLAGS));
    }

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
    fn next_flags(&mut self) {
        match self.shadow.flags {
            Some(local) => self.get(local),
            None => self.old_flags(),
        }
    }

    /// フラグの `mask` を `value` の同じビットにする (影へ)。`Update::apply` と同じ。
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
    fn apply_const(&mut self, mask: u32, value: u32) {
        let (m, v) = (self.temp(), self.temp());
        self.konst(mask);
        self.set(m);
        self.konst(value);
        self.set(v);
        self.apply(m, v);
    }

    /// 命令の前のフラグの `bit` が立っているか (スタックへ 0 か 1)。
    fn old_flag(&mut self, bit: u32) {
        self.old_flags();
        self.konst(bit);
        self.op(Instruction::I32And);
        self.op(Instruction::I32Const(0));
        self.op(Instruction::I32Ne);
    }

    // --- メモリ ---

    /// 実効アドレス (セグメントの基底を足す前、命令の前のレジスタで)。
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
    }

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
    fn address(&mut self, mem: MemRef, next: bool) -> Local {
        self.segment(mem.seg);
        self.offset(mem, next);
        self.op(Instruction::I32Add);
        self.keep()
    }

    /// `addr` から `width` を読む。失敗したら Fault で抜ける。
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
    fn fast(&mut self, access: fast::Access, addr: Local) {
        let entry = self.temp();
        fast::open(&mut self.code, access, addr.0, entry.0);
        self.depth = self.depth.saturating_add(1);
    }

    /// `value` を `addr` へ書く。失敗したら Fault で抜ける。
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
    fn rewritten(&mut self, eip: u32) {
        self.op(Instruction::LocalGet(WROTE));
        self.exit_if(Code::Next, eip);
    }

    // --- 命令の区切り ---

    /// 命令の初め: 前の命令がブロックを書き換えていれば Next で、実行量が尽きていれば Budget で抜ける。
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

/// [`TargetProfile::OPTIMIZING`] が翻訳する前に参照実行器で走らせる回数 (docs/measurements.md で選んだ)。
pub const COLD_RUNS: u32 = 4;

/// 翻訳の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetProfile {
    /// 一つのブロックの命令の数の上限。
    pub block_limit: u16,
    /// baseline のブロックがこの回数だけ走ったら、最適化の段 ([`crate::tier`]) で作り直す。
    /// `None` なら baseline のまま。
    pub tier_up: Option<u32>,
    /// 翻訳する前に、ブロックの入口へ参照実行器で何回入るか (0 なら初めて入るときに翻訳する)。
    /// 数回しか走らないコードは、翻訳と実行器の読み込み (V8 の `WebAssembly.Instance`) の方が
    /// 参照実行器で走らせるより重い。
    pub translate_after: u32,
}

impl TargetProfile {
    /// baseline: ゲストのメモリの 1・2・4 バイトのアクセスは速い経路の表で引き ([`crate::fast`])、
    /// 外れたら import の関数で読み書きする。演算は import の意味定義を呼ぶ。Wasm の機能は MVP と
    /// 複数の値の結果 (multi-value)、複数の記憶 (multi-memory)、参照型と末尾呼び出し (つなぎ) を使う。
    pub const BASELINE: TargetProfile = TargetProfile { block_limit: 64, tier_up: None, translate_after: 0 };

    /// 入口へ `COLD_RUNS` 回入るまで参照実行器で走らせ、baseline で翻訳し、16 回走ったブロックを
    /// 最適化の段へ上げる。
    pub const OPTIMIZING: TargetProfile = TargetProfile { block_limit: 64, tier_up: Some(16), translate_after: COLD_RUNS };
}

/// 翻訳した命令の列 (`eip`、命令) から module を作る。`end` はブロックの後の EIP。
pub(crate) fn module(insts: &[(u32, Inst)], end: u32) -> Vec<u8> {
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

    let mut body = Vec::new();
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
    body.extend(emit.code);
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
    add_steps(&mut body, &used);
    let slot = emit.max_temp;
    body.push(Instruction::LocalGet(CODE));
    body.push(Instruction::I32Const(Code::Next.number()));
    body.push(Instruction::I32Eq);
    body.push(Instruction::If(BlockType::Empty));
    chain(&mut body, EXIT_EIP, &used, slot);
    body.push(Instruction::End);
    body.push(Instruction::LocalGet(CODE));
    body.push(Instruction::End);
    wrap(&body, slot.saturating_add(1).saturating_sub(STEPS.saturating_add(1)))
}

/// `run` の型の番号 (import の関数の型の後)。
const RUN_TYPE: u32 = 17;
const _: () = assert!(Import::ALL.len() == 17, "RUN_TYPE は import の関数の数");

/// 入口: 状態の記憶の [`abi::RUNNING`] に、このブロックの先頭 `start` を書く。
pub(crate) fn enter(body: &mut Vec<Instruction<'static>>, start: u32) {
    body.push(Instruction::I32Const(0));
    body.push(Instruction::I32Const(start.cast_signed()));
    body.push(Instruction::I32Store(at(abi::RUNNING, 2)));
}

/// 状態の記憶の [`abi::STEPS`] に、このブロックが実行した命令の数 (`used` が積む i64) を足す。
pub(crate) fn add_steps(body: &mut Vec<Instruction<'static>>, used: &[Instruction<'static>]) {
    body.push(Instruction::I32Const(0));
    body.push(Instruction::I32Const(0));
    body.push(Instruction::I64Load(at(abi::STEPS, 3)));
    body.extend(used.iter().cloned());
    body.push(Instruction::I64Add);
    body.push(Instruction::I64Store(at(abi::STEPS, 3)));
}

/// ブロックの終わりまで実行して抜けるところ (状態は記憶へ書いた後): 実行量が残り、次の EIP (局所変数
/// `eip`) の欄の印が同じ EIP で、欄に関数があれば、残りの実行量でその関数を末尾呼び出しする。`used` は
/// このブロックが実行した命令の数 (i64) を積む。`slot` は作業用の i32 の局所変数。
pub(crate) fn chain(body: &mut Vec<Instruction<'static>>, eip: u32, used: &[Instruction<'static>], slot: u32) {
    let remaining = |body: &mut Vec<Instruction<'static>>| {
        body.push(Instruction::LocalGet(0));
        body.extend(used.iter().cloned());
        body.push(Instruction::I64Sub);
    };
    remaining(body);
    body.push(Instruction::I64Eqz);
    body.push(Instruction::I32Eqz);
    body.push(Instruction::If(BlockType::Empty));
    body.push(Instruction::LocalGet(eip));
    body.push(Instruction::I32Const(abi::LINK_HASH.cast_signed()));
    body.push(Instruction::I32Mul);
    body.push(Instruction::I32Const(abi::LINK_SHIFT.cast_signed()));
    body.push(Instruction::I32ShrU);
    body.push(Instruction::LocalTee(slot));
    body.push(Instruction::I32Const(2));
    body.push(Instruction::I32Shl);
    body.push(Instruction::I32Load(at(abi::LINK_TAGS, 2)));
    body.push(Instruction::LocalGet(eip));
    body.push(Instruction::I32Eq);
    body.push(Instruction::If(BlockType::Empty));
    body.push(Instruction::LocalGet(slot));
    body.push(Instruction::TableGet(0));
    body.push(Instruction::RefIsNull);
    body.push(Instruction::I32Eqz);
    body.push(Instruction::If(BlockType::Empty));
    remaining(body);
    body.push(Instruction::LocalGet(slot));
    body.push(Instruction::ReturnCallIndirect { type_index: RUN_TYPE, table_index: 0 });
    body.push(Instruction::End);
    body.push(Instruction::End);
    body.push(Instruction::End);
}

/// ブロックの import `import` の関数の型 (i32 の引数と結果) を `types` に足す。
pub(crate) fn import_type(types: &mut TypeSection, import: Import) {
    let (params, results) = import.arity();
    types.ty().function(vec![ValType::I32; usize::from(params)], vec![ValType::I32; usize::from(results)]);
}

/// 関数 `run` の本体 `body` (局所変数は引数 0 の後に i64 を一つ、i32 を `i32_locals` 個) から
/// module を作る。import は全ての関数 ([`Import::ALL`])、状態の記憶 (記憶 0)、速い経路の表と
/// ゲストのメモリの領域のある記憶 `env.guest` (記憶 1、[`crate::fast`])、つなぎの表。
pub(crate) fn wrap(body: &[Instruction<'_>], i32_locals: u32) -> Vec<u8> {
    let mut types = TypeSection::new();
    let mut imports = ImportSection::new();
    imports.import("env", "state", EntityType::Memory(crate::emit::SHARED_MEMORY));
    let slots = u64::from(abi::LINK_SLOTS);
    imports.import("env", "guest", EntityType::Memory(crate::emit::SHARED_MEMORY));
    imports.import("env", "links", EntityType::Table(TableType { element_type: RefType::FUNCREF, table64: false, minimum: slots, maximum: Some(slots), shared: false }));
    for (index, import) in Import::ALL.iter().enumerate() {
        import_type(&mut types, *import);
        imports.import("env", import.name(), EntityType::Function(u32::try_from(index).unwrap_or(0)));
    }
    let run_type = RUN_TYPE;
    types.ty().function([ValType::I64], [ValType::I32]);
    let mut functions = FunctionSection::new();
    functions.function(run_type);
    let mut exports = ExportSection::new();
    exports.export("run", ExportKind::Func, run_type);
    let mut function = Function::new([(1, ValType::I64), (i32_locals, ValType::I32)]);
    for instruction in body {
        function.instruction(instruction);
    }
    let mut code = CodeSection::new();
    code.function(&function);
    let mut module = Module::new();
    module.section(&types).section(&imports).section(&functions).section(&exports).section(&code);
    module.finish()
}
