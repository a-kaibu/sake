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

use sake_ordered::BTreeMap;

use sake_cpu::inst::MemRef;
use sake_cpu::Reg;
use wasm_encoder::{BlockType, Instruction, MemArg, MemoryType};

use crate::abi::{Code, Import, STATE_PAGES};

mod registers;
mod flags;
mod memory;
mod module;
pub(crate) use self::module::{module, enter, Counter, store_trap, add_steps, chain, import_type};
mod profile;
pub use self::profile::{COLD_RUNS, WARM_RUNS, Tiering, TargetProfile};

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
    code: Body,
    /// `$exit` の中での入れ子の深さ。
    depth: u32,
    next_temp: u32,
    max_temp: u32,
    shadow: Shadow,
}

impl Emit {
    /// 空の命令の列 (入れ子 0、局所変数は FIRST_TEMP から、影なし)。
    fn new() -> Emit {
        Emit { code: Body::default(), depth: 0, next_temp: FIRST_TEMP, max_temp: FIRST_TEMP, shadow: Shadow::default() }
    }

    /// 命令 `instruction` を末尾へ足す。
    fn op(&mut self, instruction: Instruction<'static>) {
        self.code.push(instruction);
    }

    /// この命令の中でまだ使っていない局所変数 (使った数の最大を覚える)。
    fn temp(&mut self) -> Local {
        let local = Local(self.next_temp);
        self.next_temp = self.next_temp.saturating_add(1);
        self.max_temp = self.max_temp.max(self.next_temp);
        local
    }

    /// 局所変数 `local` を積む命令を足す。
    fn get(&mut self, local: Local) {
        self.op(Instruction::LocalGet(local.0));
    }

    /// スタックの上を局所変数 `local` へ移す命令を足す。
    fn set(&mut self, local: Local) {
        self.op(Instruction::LocalSet(local.0));
    }

    /// 定数 `value` を積む命令を足す。
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    fn konst(&mut self, value: u32) {
        self.op(Instruction::I32Const(value.cast_signed()));
    }

    /// スタックの上の値を新しい局所変数へ移す。
    fn keep(&mut self) -> Local {
        let local = self.temp();
        self.set(local);
        local
    }

    /// import `import` を呼ぶ命令を足す。
    fn call(&mut self, import: Import) {
        self.op(Instruction::Call(import.index()));
    }

    /// 条件のブロックを開く (スタックの上の i32 が 0 でなければ中を実行する)。
    fn open_if(&mut self) {
        self.op(Instruction::If(BlockType::Empty));
        self.depth = self.depth.saturating_add(1);
    }

    /// 開いた構造を閉じ、入れ子を一つ浅くする。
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
    #[flux_rs::spec(fn(&mut Self, Code, u32) -> ())]
    fn exit(&mut self, code: Code, eip: u32) {
        let local = self.temp();
        self.konst(eip);
        self.set(local);
        self.exit_at(code, local);
    }

    /// スタックの上の i32 が 0 でなければ `code` で抜ける。
    #[flux_rs::spec(fn(&mut Self, Code, u32) -> ())]
    fn exit_if(&mut self, code: Code, eip: u32) {
        self.open_if();
        self.exit(code, eip);
        self.close();
    }

    /// トラップの種類と値を書く。
    fn trap(&mut self, trap: sake_cpu::inst::Trap) {
        store_trap(&mut self.code, trap);
    }

    // --- レジスタ ---

    /// 命令の前のレジスタ全体。
    fn old_reg(&mut self, reg: Reg) {
        self.op(Instruction::LocalGet(FIRST_REG.saturating_add(reg.number())));
    }

    // --- フラグ ---

    /// 命令の前の EFLAGS を積む命令を足す。
    fn old_flags(&mut self) {
        self.op(Instruction::LocalGet(FLAGS));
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
        self.wrap(mem.addr);
    }

    // --- 命令の区切り ---

    /// 命令の初め: 前の命令がブロックを書き換えていれば Next で、実行量が尽きていれば Budget で抜ける。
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

/// ブロックと受け口が import するゲストの記憶の型: 1 頁から、上限なし。
pub(crate) const SHARED_MEMORY: MemoryType = MemoryType { minimum: 1, maximum: None, memory64: false, shared: false, page_size_log2: None };

/// 状態の記憶 (記憶 0) とゲストの記憶 (記憶 1) の import を足す。
///
/// # 契約
/// - 後: `env.state` と `env.guest` をこの順に足す @test(a_block_module_is_the_head_and_a_code_section_like_wasm_encoder)
pub(crate) fn import_memories(imports: &mut wasm_encoder::ImportSection) {
    // 状態の記憶は [`STATE_PAGES`] 頁から、上限なし。
    let state = MemoryType { minimum: u64::from(STATE_PAGES), ..SHARED_MEMORY };
    for (name, memory) in [("state", state), ("guest", SHARED_MEMORY)] {
        imports.import("env", name, wasm_encoder::EntityType::Memory(memory));
    }
}
