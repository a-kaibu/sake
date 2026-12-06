//! 最適化の段: Guest SSA (sake-ssa) のブロックから Wasm を作る。
//!
//! baseline ([`crate::emit`]) と同じ約束 (状態の記憶、import、返る理由) を守る。違うのは次の点:
//!
//! - ゲストのメモリのアクセスは baseline と同じ速い経路の表で引く ([`crate::fast`])。
//! - 演算とフラグはその場の Wasm の命令で計算する (演算の import を呼ばない)。式は sake-ssa の
//!   持ち上げが sake-cpu の alu と同じ形で作り、参照実行器との差分試験で確かめてある。
//! - 値は、作用 (メモリの読み書き) と最後の statepoint が使うものだけを本筋で計算する。途中の
//!   statepoint (命令の後の状態) は、そこで抜けるとき (作用の失敗、実行中のブロックの書き換え)
//!   だけ、抜ける枝の中で計算する。次の命令が上書きするフラグは計算しない。
//! - 値を局所変数に置くのは、作用と最後の statepoint が使う値と、二度以上使う値だけ。定数と周の入口の
//!   レジスタ・EFLAGS と、一度だけ使う演算は、使う所で式のまま書く (局所変数へ書いて読み直す命令を
//!   作らない)。
//! - 実行量は周の初めに、周の全ての命令の分があるかを確かめ、無ければ周の入口で [`Code::Short`] で
//!   返る (参照実行器が続ける)。TF が立っていれば、入口で何もせずに Interpret で返る (参照実行器が
//!   一つ実行する)。
//! - 最後の命令がブロックの先頭へ戻る (自分への直接分岐) とき、実行量が残っていれば、返らずに
//!   module の中で次の周を続ける (持ち上げる命令は TF を変えないので、TF は確かめ直さない)。

use sake_cpu::Reg;
use sake_cpu::exec::{Bus, Gate};
use sake_meter::{Frame, Meter, Phase};
use sake_ssa::demand::{FlagsWrite, demand, flags_write, state_uses};
use sake_ssa::ir::{Bin, Block, Effect, Input, Node, Step, Un, Value};
use wasm_encoder::Instruction;

use crate::abi::{self, Code, Import, Stored};
use crate::body::Body;
use crate::head::Head;
use crate::emit::{at, wrap};

mod lazy;
mod round;

/// 局所変数: 0 は引数 `budget`、1 は前の周までに実行した命令の数 (i64)、2 から周の入口の
/// レジスタ 8 つと EFLAGS、その後に値 (値の番号の順)、その後に作業用が二つ (`status`・`entry`)。
const DONE: u32 = 1;
const ENTRY: u32 = 2;
const ENTRY_FLAGS: u32 = 10;
const FIRST_VALUE: u32 = 11;

struct Tier<'a> {
    block: &'a Block,
    code: Body,
    /// 本筋で計算した値。
    done: Vec<bool>,
    /// 本筋で計算する値 (作用と最後の statepoint から辿れる値) の番号を、決まる時の順に (同じ時なら番号の順) 並べたもの。使う値は使う値より
    /// 前に来る (値の時は使う値の時の最大)。
    order: Vec<usize>,
    /// [`Tier::order`] のうち、次に見る位置。
    next: usize,
    /// 抜け道で要る値 (抜け道ごとに使い直す)。
    need: Vec<bool>,
    /// 局所変数に置かず、使う所で式のまま書く値 ([`inlined`])。
    inline: Vec<bool>,
    /// 作業用の局所変数。
    status: u32,
    /// `env.chain` の関数の番号 ([`Head::chain`])。
    chain: u32,
    /// 速い経路の表の項目の番地の局所変数 ([`crate::fast`])。
    entry: u32,
    /// レジスタ 8 つ (番号の順) のうち、最後の statepoint が入口の値のまま残すもの。どの周の入口でも
    /// 記憶の値と同じなので、その値で抜けるときは記憶へ書き戻さない (EFLAGS は書き方 [`flags_write`] が決める)。
    kept: [bool; 8],
    /// `env.flags` の関数の番号 ([`Head::flags`])。
    flags: u32,
    /// 周を繰り返すとき、次の周の入口の EFLAGS の局所変数を最後の statepoint の EFLAGS の値そのものにするか
    /// (本筋が遅延したフラグの決めるビットを入口から読むとき)。偽なら遅延した形の前の EFLAGS を置く。
    loop_full: bool,
    /// 最後の statepoint の EIP がブロックの先頭になりうるか (周を繰り返す道を作るか)。
    loops: bool,
    /// 最後の statepoint の EFLAGS の書き方。周を繰り返した後に周の入口で抜けるとき、これに従って書く。
    loop_flags: FlagsWrite,
    /// 周を繰り返した後の、周の入口の遅延したフラグの引数 a・b の局所変数 (loop_flags が Lazy のとき)。
    loop_a: u32,
    loop_b: u32,
}

/// 値の局所変数。周の入口のレジスタ・EFLAGS の値は、周の入口の局所変数そのもの (写さない)。
///
/// # 契約
/// - 前: なし
/// - 後: 値 `value` の局所変数 (入口のレジスタ・EFLAGS は周の入口の局所変数、他は FIRST_VALUE + 番号)
fn local(block: &Block, value: Value) -> u32 {
    match block.nodes.get(value.index()) {
        Some(Node::Input(Input::Reg(reg))) => ENTRY.saturating_add(reg.number()),
        Some(Node::Input(Input::Flags)) => ENTRY_FLAGS,
        Some(Node::Const(_) | Node::Input(Input::FsBase | Input::GsBase) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..)) | None => {
            FIRST_VALUE.saturating_add(value.0)
        }
    }
}

/// 値が使う値。
///
/// # 契約
/// - 前: なし
/// - 後: 値 `node` が使う値 (二項演算は二つ、単項演算は一つ、選ぶ値は三つ、他は無し)
pub(crate) fn operands(node: Node) -> [Option<Value>; 3] {
    match node {
        Node::Bin(_, a, b) => [Some(a), Some(b), None],
        Node::Un(_, a) => [Some(a), None, None],
        Node::Select(c, a, b) => [Some(c), Some(a), Some(b)],
        Node::Const(_) | Node::Input(_) | Node::Load(_) => [None, None, None],
    }
}

/// 使う所で式のまま書く値: 定数と周の入口のレジスタ・EFLAGS と、本筋で一度だけ使う演算。作用と
/// 最後の statepoint を書くのに要る値 (`forced_roots`) は局所変数に置く (速い経路とつなぎは局所変数の番号を受け取り、最後の
/// statepoint の値は周の入口の局所変数へ写す)。
///
/// # 契約
/// - 前: `main` の長さは値の数 @caller
/// - 後: 値ごとに、使う所で式のまま書くか: 作用と `forced_roots` が使わない定数と、本筋で一度だけ使う演算
fn inlined(block: &Block, main: &[bool], forced_roots: &[Value]) -> Vec<bool> {
    let mut uses = vec![0u8; block.nodes.len()];
    for (node, _) in block.nodes.iter().zip(main).filter(|(_, main)| **main) {
        for operand in operands(*node).into_iter().flatten() {
            if let Some(slot) = uses.get_mut(operand.index()) {
                *slot = slot.saturating_add(1);
            }
        }
    }
    let mut forced = vec![false; block.nodes.len()];
    for value in block.effects.iter().flat_map(|effect| effect.operands()).chain(forced_roots.iter().copied()) {
        if let Some(slot) = forced.get_mut(value.index()) {
            *slot = true;
        }
    }
    block
        .nodes
        .iter()
        .zip(uses.iter().zip(&forced))
        .map(|(node, (uses, forced))| {
            !*forced
                && match node {
                    Node::Const(_) => true,
                    Node::Bin(..) | Node::Un(..) | Node::Select(..) => *uses == 1,
                    // 入口のレジスタ・EFLAGS は入口の局所変数を読む ([`local`])。
                    Node::Input(_) | Node::Load(_) => false,
                }
        })
        .collect()
}

/// `roots` から辿れる値。辿れる値の番号の上限 (根の番号の最大、根が無ければ 0) を返す。
///
/// # 契約
/// - 前: なし
/// - 後: `roots` から辿れる値に `into` で印を付け (付けた印は消さない)、根の番号の最大 (根が無ければ 0) を返す
/// - 変える: into
fn reach(block: &Block, roots: impl Iterator<Item = Value>, into: &mut [bool]) -> usize {
    let mut top = 0usize;
    for root in roots {
        if let Some(slot) = into.get_mut(root.index()) {
            *slot = true;
            top = top.max(root.index());
        }
    }
    for at in (0..=top).rev() {
        if !into.get(at).copied().unwrap_or(false) {
            continue;
        }
        let Some(node) = block.nodes.get(at).copied() else { continue };
        for operand in operands(node).into_iter().flatten() {
            if let Some(slot) = into.get_mut(operand.index()) {
                *slot = true;
            }
        }
    }
    top
}

/// 演算 `op` の Wasm の命令の列。引数は一つずつ `widen` で広げてから積む。
///
/// # 契約
/// - 前: なし
/// - 後: 引数を積んだ後に置く、演算 `op` の Wasm の命令の列 (シフトの量は下位 5 ビット、比較は 0 か 1。上位の積は i64 に符号拡張した引数の積の上位 32 ビット)
pub(crate) const fn bin(op: Bin) -> &'static [Instruction<'static>] {
    match op {
        Bin::Add => &[Instruction::I32Add],
        Bin::Sub => &[Instruction::I32Sub],
        Bin::And => &[Instruction::I32And],
        Bin::Or => &[Instruction::I32Or],
        Bin::Xor => &[Instruction::I32Xor],
        // Wasm のシフトも量の下位 5 ビットだけを使う。
        Bin::Shl => &[Instruction::I32Shl],
        Bin::Shr => &[Instruction::I32ShrU],
        Bin::Sar => &[Instruction::I32ShrS],
        Bin::Eq => &[Instruction::I32Eq],
        Bin::Ult => &[Instruction::I32LtU],
        Bin::Slt => &[Instruction::I32LtS],
        Bin::Mul => &[Instruction::I32Mul],
        Bin::MulHigh => &[Instruction::I64Mul, Instruction::I64Const(32), Instruction::I64ShrS, Instruction::I32WrapI64],
    }
}

/// 演算 `op` の引数を積んだ直後に置く命令 (上位の積は i64 へ符号拡張する)。
///
/// # 契約
/// - 前: なし
/// - 後: 上位の積なら i64 への符号拡張、他の演算は何も無い
pub(crate) const fn widen(op: Bin) -> &'static [Instruction<'static>] {
    match op {
        Bin::MulHigh => &[Instruction::I64ExtendI32S],
        Bin::Add | Bin::Sub | Bin::And | Bin::Or | Bin::Xor | Bin::Shl | Bin::Shr | Bin::Sar | Bin::Eq | Bin::Ult | Bin::Slt | Bin::Mul => &[],
    }
}

/// # 契約
/// - 前: なし
/// - 後: 入口の状態 `input` の状態の記憶の中の位置
const fn input_offset(input: Input) -> u32 {
    match input {
        Input::Reg(reg) => abi::REGS.saturating_add(reg.number().saturating_mul(4)),
        Input::Flags => abi::FLAGS,
        Input::FsBase => abi::FS_BASE,
        Input::GsBase => abi::GS_BASE,
    }
}

/// 入口で読み、抜けるときに書くレジスタの欄 (番号の順)。EFLAGS の欄は [`Tier::store_flags`] だけが
/// 遅延したフラグの欄と一緒に書く (lint flags-slot-owners)。
const REG_SLOTS: [(u32, u32); 8] = [
    (0, abi::REGS),
    (1, abi::REGS.saturating_add(4)),
    (2, abi::REGS.saturating_add(8)),
    (3, abi::REGS.saturating_add(12)),
    (4, abi::REGS.saturating_add(16)),
    (5, abi::REGS.saturating_add(20)),
    (6, abi::REGS.saturating_add(24)),
    (7, abi::REGS.saturating_add(28)),
];

impl Tier<'_> {
    /// レジスタの欄 `index` を最後の statepoint が入口の値のまま残すか。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: レジスタの欄 `index` を最後の statepoint が入口の値のまま残すか
    fn kept(&self, index: u32) -> bool {
        usize::try_from(index).ok().and_then(|at| self.kept.get(at)).copied().unwrap_or(false)
    }

    /// 入口で記憶から読むレジスタ: 入口の値を値の式・作用・EIP・EFLAGS (遅延した形の引数を含む) が使うか、
    /// statepoint の欄へ書く (入口の値のまま残る欄の入口の値は書かない) か、入口の値のまま残らない欄
    /// (周の入口で抜けるときと次の周へ移るときに局所変数を使う)。他の欄は読まない (局所変数を使わない)。
    ///
    /// # 契約
    /// - 前: self.kept は決めてある @caller
    /// - 後: 欄ごとに、入口の値を使う命令を作りうるか: 値・作用・EIP・EFLAGS・遅延した形が使う、kept でない欄、kept でも別の欄か入口と違う値として書く @test(only_the_registers_a_block_uses_are_read_at_entry)
    fn entry_reads(&self) -> [bool; 8] {
        let mut read = [false; 8];
        let mut mark = |value: Value| {
            if let Some(Node::Input(Input::Reg(reg))) = self.block.node(value)
                && let Some(slot) = usize::try_from(reg.number()).ok().and_then(|at| read.get_mut(at))
            {
                *slot = true;
            }
        };
        for node in &self.block.nodes {
            operands(*node).into_iter().flatten().for_each(&mut mark);
        }
        self.block.effects.iter().flat_map(|effect| effect.operands()).for_each(&mut mark);
        for step in &self.block.steps {
            mark(step.after.eip);
            mark(step.after.flags);
            step.lazy.iter().flat_map(|lazy| lazy.values()).for_each(&mut mark);
            for ((index, _), value) in REG_SLOTS.into_iter().zip(step.after.regs) {
                if !(self.kept(index) && self.entry_value(index, value)) {
                    mark(value);
                }
            }
        }
        for (index, slot) in (0u32..).zip(read.iter_mut()) {
            *slot = *slot || !self.kept(index);
        }
        read
    }

    /// 値 `value` がレジスタの欄 `index` の入口の値そのものか。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 値 `value` がレジスタの欄 `index` の入口の値そのものか
    fn entry_value(&self, index: u32, value: Value) -> bool {
        Reg::ALL.into_iter().find(|reg| reg.number() == index).is_some_and(|reg| self.block.nodes.get(value.index()) == Some(&Node::Input(Input::Reg(reg))))
    }

    /// # 契約
    /// - 前: なし
    /// - 後: 命令 `instruction` を末尾へ足す
    /// - 変える: self.code
    fn op(&mut self, instruction: Instruction<'static>) {
        self.code.push(instruction);
    }

    /// # 契約
    /// - 前: なし
    /// - 後: 定数 `value` を積む命令を足す
    /// - 変える: self.code
    fn konst(&mut self, value: u32) {
        self.op(Instruction::I32Const(value.cast_signed()));
    }

    /// 値 `value` をスタックに積む: 局所変数に置く値はその局所変数を読み、式のまま書く値
    /// ([`inlined`]) はその式を書く。
    ///
    /// # 契約
    /// - 前: 値 `value` が式のまま書く値でなければ計算してある @caller
    /// - 後: 値 `value` を積む命令を足す (局所変数に置く値はその局所変数、式のまま書く値はその式)
    /// - 変える: self.code, self.inline
    fn value(&mut self, value: Value) {
        if self.inline.get(value.index()).copied().unwrap_or(false) {
            self.expression(value.index());
        } else {
            self.op(Instruction::LocalGet(local(self.block, value)));
        }
    }

    /// 値 `at` の式をスタックに積む (使う値は計算してある)。読み出しの値は作用が書いた局所変数。
    ///
    /// # 契約
    /// - 前: 値 `at` が使う値は計算してある @caller
    /// - 後: 値 `at` の式を積む命令を足す (読み出しの値は作用が書いた局所変数)
    /// - 変える: self.code, self.inline
    fn expression(&mut self, at: usize) {
        let Some(node) = self.block.nodes.get(at).copied() else { return };
        match node {
            Node::Const(k) => self.konst(k),
            Node::Input(input) => match input {
                Input::Reg(reg) => self.op(Instruction::LocalGet(ENTRY.saturating_add(reg.number()))),
                Input::Flags => self.op(Instruction::LocalGet(ENTRY_FLAGS)),
                Input::FsBase | Input::GsBase => {
                    self.konst(0);
                    self.op(Instruction::I32Load(at_state(input_offset(input))));
                }
            },
            Node::Load(_) => self.op(Instruction::LocalGet(FIRST_VALUE.saturating_add(u32::try_from(at).unwrap_or(u32::MAX)))),
            Node::Bin(op, a, b) => {
                for value in [a, b] {
                    self.value(value);
                    for instruction in widen(op) {
                        self.op(instruction.clone());
                    }
                }
                for instruction in bin(op) {
                    self.op(instruction.clone());
                }
            }
            Node::Un(op, a) => {
                self.value(a);
                self.op(match op {
                    Un::Ctz => Instruction::I32Ctz,
                    Un::Clz => Instruction::I32Clz,
                });
            }
            Node::Select(c, a, b) => {
                self.value(a);
                self.value(b);
                self.value(c);
                self.op(Instruction::Select);
            }
        }
    }

    /// 値 `at` を局所変数へ計算する (使う値は計算してある)。読み出しの値は作用が書き、式のまま書く値は
    /// 局所変数に置かない。
    ///
    /// # 契約
    /// - 前: 値 `at` が使う値は計算してある @caller
    /// - 後: 値 `at` を局所変数へ計算する命令を足す (読み出しの値と式のまま書く値は置かない)
    /// - 変える: self.code, self.inline
    fn compute(&mut self, at: usize) {
        let Some(node) = self.block.nodes.get(at).copied() else { return };
        if matches!(node, Node::Load(_) | Node::Input(Input::Reg(_) | Input::Flags)) || self.inline.get(at).copied().unwrap_or(false) {
            return;
        }
        self.expression(at);
        self.op(Instruction::LocalSet(FIRST_VALUE.saturating_add(u32::try_from(at).unwrap_or(u32::MAX))));
    }

    /// 本筋の値のうち、時 `time` までに決まるものを計算する。
    /// 本筋の値は決まる時の順 ([`Tier::order`]) に一度ずつ見る。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 本筋の値のうち、時 `time` までに決まるものを決まる時の順に一度ずつ計算する
    /// - 変える: self.code, self.done, self.inline, self.next
    fn advance(&mut self, times: &[u32], time: u32) {
        while let Some(at) = self.order.get(self.next).copied() {
            if times.get(at).is_none_or(|t| *t > time) {
                break;
            }
            self.next = self.next.saturating_add(1);
            if !self.done.get(at).copied().unwrap_or(true) {
                self.compute(at);
                if let Some(slot) = self.done.get_mut(at) {
                    *slot = true;
                }
            }
        }
    }

    /// 命令 `step` の後の状態 (周の入口なら `None`) を記憶へ書き、命令の数 (前の周まで + `steps`) と理由
    /// `code` で返る。本筋で計算していない値は、ここで計算する。周の入口の EFLAGS は、周を繰り返した後なら
    /// 局所変数から書く ([`Tier::store_loop_flags`])。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 命令 `step` の後の状態 (周の入口なら None: 入口の値のまま残らないレジスタだけ) を記憶へ書き、命令の数 (前の周まで + `steps`) と理由 `code` で返る命令を足す。本筋で計算していない値はここで計算する
    /// - 変える: self.code, self.inline, self.need
    fn exit(&mut self, step: Option<Step>, steps: u32, code: Code) {
        if step.is_none() {
            for (index, offset) in REG_SLOTS {
                if !self.kept(index) {
                    self.konst(0);
                    self.op(Instruction::LocalGet(ENTRY.saturating_add(index)));
                    self.op(Instruction::I32Store(at_state(offset)));
                }
            }
            self.konst(0);
            self.konst(self.block.start);
            self.op(Instruction::I32Store(at_state(abi::EIP)));
            self.store_loop_flags();
        }
        if let Some(step) = step {
            self.store_state(step);
        }
        let used = [Instruction::LocalGet(DONE), Instruction::I64Const(i64::from(steps)), Instruction::I64Add];
        crate::emit::add_steps(&mut self.code, crate::emit::Counter::Optimized, &used);
        if let (Some(step), Code::Next) = (step, code) {
            // つながらなければ chain が Next を返す。
            crate::emit::chain(&mut self.code, local(self.block, step.after.eip), &used, self.chain);
        } else {
            self.op(Instruction::I32Const(code.number()));
            self.op(Instruction::Return);
        }
    }

    /// 命令 `step` の後の状態を書くのに要る値 ([`state_uses`]) を計算して、記憶の状態の欄・EFLAGS (書き方は
    /// [`flags_write`])・EIP へ書く。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 命令 `step` の後の状態を書くのに要る値を計算して、記憶のレジスタの欄 (入口の値のまま残る欄は書かない)、EFLAGS (store_flags)、EIP へ書く命令を足す
    /// - 変える: self.code, self.inline, self.need
    fn store_state(&mut self, step: Step) {
        let mut need = core::mem::take(&mut self.need);
        need.clear();
        need.resize(self.block.nodes.len(), false);
        let top = reach(self.block, state_uses(self.block, &step).map(|(value, _)| value), &mut need);
        for at in 0..=top {
            if need.get(at).copied().unwrap_or(false) && !self.done.get(at).copied().unwrap_or(true) {
                self.compute(at);
            }
        }
        self.need = need;
        for ((index, offset), value) in REG_SLOTS.into_iter().zip(step.after.regs) {
            self.store_slot(index, offset, value);
        }
        self.store_flags(&step);
        self.store_eip(step.after.eip);
    }

    /// 記憶の `offset` へ値 `value` を書く。
    ///
    /// # 契約
    /// - 前: 値 `value` は計算してあるか式のまま書く値 @caller
    /// - 後: 記憶の `offset` へ値 `value` を書く命令を足す
    /// - 変える: self.code, self.inline
    fn store_word(&mut self, offset: u32, value: Value) {
        self.konst(0);
        self.value(value);
        self.op(Instruction::I32Store(at_state(offset)));
    }

    /// EIP の値 `eip` を局所変数に置き、記憶の EIP の欄へ書く。つなぎは EIP の局所変数を読む。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: EIP の値 `eip` を局所変数に置き、記憶の EIP の欄へ書く命令を足す (つなぎは EIP の局所変数を読む)
    /// - 変える: self.code, self.inline
    fn store_eip(&mut self, eip: Value) {
        let at = local(self.block, eip);
        if self.inline.get(eip.index()).copied().unwrap_or(false) {
            self.expression(eip.index());
            self.op(Instruction::LocalSet(at));
        }
        self.konst(0);
        self.op(Instruction::LocalGet(at));
        self.op(Instruction::I32Store(at_state(abi::EIP)));
    }

    /// 状態の欄 `index` (記憶の `offset`) へ値 `value` を書く。入口の値のまま残るなら書かない。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 状態の欄 `index` (記憶の `offset`) へ値 `value` を書く命令を足す。入口の値のまま残るなら何も足さない
    /// - 変える: self.code, self.inline
    fn store_slot(&mut self, index: u32, offset: u32, value: Value) {
        if !(self.kept(index) && self.entry_value(index, value)) {
            self.store_word(offset, value);
        }
    }

    /// スタックの上の i32 が 0 でなければ抜ける。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: スタックの上の i32 が 0 でなければ exit で抜ける命令を足す
    /// - 変える: self.code, self.inline, self.need
    fn exit_if(&mut self, step: Option<Step>, steps: u32, code: Code) {
        self.op(Instruction::If(wasm_encoder::BlockType::Empty));
        self.exit(step, steps, code);
        self.op(Instruction::End);
    }

    /// スタックの上の i32 が 0 でなければ、周の入口へ戻して返る ([`Code::Short`]、関数の一番外の
    /// ブロック `$short` へ移る)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: スタックの上の i32 が 0 でなければ関数の一番外の `$short` へ移る (周の入口で Short で返る) 命令を足す
    /// - 変える: self.code
    fn short_if(&mut self) {
        self.op(Instruction::BrIf(self.code.depth().saturating_sub(1)));
    }

    /// 作用 `effect` (作用 `k`、命令 `step` の中、命令の後の状態は `after`)。失敗したら命令の前の
    /// 状態で抜ける。
    ///
    /// # 契約
    /// - 前: 作用 `k` の値は計算してある @caller
    /// - 後: 作用 `effect` を速い経路で、外れたら import で行う命令を足す。失敗したら命令の前の状態 `before` で Fault で抜け、書き込みが実行中のブロックの命令を変えたら命令の後の状態 `after` で Next で抜ける
    /// - 変える: self.code, self.done, self.inline, self.need
    fn effect(&mut self, k: u32, effect: Effect, before: Option<Step>, step: u32, after: Step) {
        let len = effect.width().bytes();
        match effect {
            Effect::Load { addr, width } => {
                crate::fast::open(&mut self.code, crate::fast::Access::Load(width), local(self.block, addr), self.entry);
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
                if let Some(at_node) = self.block.nodes.iter().position(|node| *node == Node::Load(k)) {
                    self.op(Instruction::LocalSet(FIRST_VALUE.saturating_add(u32::try_from(at_node).unwrap_or(u32::MAX))));
                    if let Some(slot) = self.done.get_mut(at_node) {
                        *slot = true;
                    }
                } else {
                    self.op(Instruction::Drop);
                }
            }
            Effect::Store { addr, value, width } => {
                crate::fast::open(&mut self.code, crate::fast::Access::Store(width, local(self.block, value)), local(self.block, addr), self.entry);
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
        }
    }

    /// 受け渡しの領域の `len` バイトを `addr` へ書く。失敗したら命令の前の状態 `before` で抜け、
    /// 実行中のブロックの命令を書き換えたら ([`Stored::Code`]) この命令の後の状態 `after` で抜ける
    /// (続きは書き換えた後のバイトから翻訳し直す)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 受け渡しの領域の `len` バイトを `addr` へ書く命令を足す。失敗したら `before` で、実行中のブロックの命令を書き換えたら `after` で抜ける
    /// - 変える: self.code, self.inline, self.need
    fn block_transfer(&mut self, addr: Value, len: u32, before: Option<Step>, step: u32, after: Step) {
        self.op(Instruction::LocalGet(local(self.block, addr)));
        self.konst(len);
        self.op(Instruction::Call(Import::Store.index()));
        self.op(Instruction::LocalSet(self.status));
        self.op(Instruction::LocalGet(self.status));
        self.op(Instruction::I32Const(Stored::Fault.number()));
        self.op(Instruction::I32Eq);
        self.exit_if(before, step, Code::Fault);
        self.op(Instruction::LocalGet(self.status));
        self.op(Instruction::I32Const(Stored::Code.number()));
        self.op(Instruction::I32Eq);
        self.exit_if(Some(after), step.saturating_add(1), Code::Next);
    }
}

/// # 契約
/// - 前: なし
/// - 後: `len` 個の偽
fn alloc_flags(len: usize) -> Vec<bool> {
    vec![false; len]
}

/// # 契約
/// - 前: なし
/// - 後: 状態の記憶の `offset` への 4 バイトの揃えの即値
fn at_state(offset: u32) -> wasm_encoder::MemArg {
    at(offset, 2)
}

/// 最適化の段へ渡す前の Guest SSA のブロック。
#[derive(Debug)]
pub struct Prepared {
    /// 持ち上げ、簡約し、重複ロードを除いたブロック。
    pub block: Block,
    /// 重複ロードの削減が読み出しを除いたか (そのときだけ簡約し直した)。
    pub deduped: bool,
}

/// `eip` から持ち上げ、簡約と重複ロードの削減をする (段ごとに計測器の枠に入る)。実行の統括と、生成した
/// 命令を数える sake-bench が同じ道を通る。
///
/// # 契約
/// - 前: なし
/// - 後: `eip` から持ち上げ、簡約し、重複ロードを除いたブロック。読み出しを除いたときだけ簡約し直し、`deduped` が真になる。段ごとに計測器の枠に入る @test(optimized_blocks_run_the_same_as_the_reference)
/// - 変える: bus, meter
pub fn prepare<B: Bus, R: Meter + ?Sized>(bus: &mut B, eip: u32, gate: Option<Gate>, meter: &mut R) -> Prepared {
    let open = meter.enter(Frame::Phase(Phase::Lift));
    let lifted = sake_ssa::lift::lift(bus, eip, gate);
    meter.leave(open);
    let open = meter.enter(Frame::Phase(Phase::Simplify));
    let simple = sake_ssa::simplify::simplify(&lifted);
    meter.leave(open);
    let open = meter.enter(Frame::Phase(Phase::Dedupe));
    let deduped = sake_ssa::dedupe::dedupe_loads_changed(&simple);
    meter.leave(open);
    // 除いた読み出しが無ければ、簡約し直さず、無変更のブロックも複製しない。
    match deduped {
        Some(deduped) => {
            let open = meter.enter(Frame::Phase(Phase::Simplify));
            let again = sake_ssa::simplify::simplify(&deduped);
            meter.leave(open);
            Prepared { block: again, deduped: true }
        }
        None => Prepared { block: simple, deduped: false },
    }
}

/// ブロック `block` (約束の成り立つもの) の module。命令が一つも無ければ `None`。
///
/// # 契約
/// - 前: なし
/// - 拒む: 約束の成り立たないブロックか、命令が一つも無いか、数が 32 ビットに収まらなければ `None`
/// - 後: Guest SSA のブロック `block` の最適化の段の module: baseline と同じ約束 (状態の記憶・import・返る理由) で、参照実行器と同じ結果になる。TF が立っていれば何もせずに Interpret、周の命令の分の実行量が無ければ周の入口で Short、自分の先頭へ戻るなら module の中で次の周を続ける @test(optimized_blocks_run_the_same_as_the_reference) @test(a_loop_to_its_own_start_runs_many_rounds_in_one_call) @test(registers_the_loop_keeps_are_not_written_back)
#[must_use]
pub fn module(head: &Head, block: &Block) -> Option<Vec<u8>> {
    let times = block.times().filter(|_| block.well_formed())?;
    let last = *block.steps.last()?;
    let count = u32::try_from(block.steps.len()).ok()?;
    let effects = || block.effects.iter().flat_map(|effect| effect.operands()).map(|value| (value, sake_ssa::demand::ALL));
    // 入口の EFLAGS の要るビット: 作用と、どの statepoint を書くのにも要るもの (途中の出口も含む)。
    let exits = || block.steps.iter().flat_map(|step| state_uses(block, step));
    let entry_flags = block.nodes.iter().position(|node| *node == Node::Input(Input::Flags));
    let need_of = |roots: &mut dyn Iterator<Item = (Value, u32)>| entry_flags.and_then(|at| demand(block, roots).get(at).copied()).unwrap_or(0);
    let mut need = need_of(&mut effects().chain(exits()));
    // 周を繰り返すとき、遅延した形の決めるビットを本筋が入口から読むなら、次の周の入口に値そのものを置く。
    let loop_full = match flags_write(block, &last) {
        FlagsWrite::Lazy(lazy) => need & lazy.op.defines() != 0,
        FlagsWrite::Unchanged | FlagsWrite::Value(_) => false,
    };
    let mut last_roots: Vec<Value> = state_uses(block, &last).map(|(value, _)| value).collect();
    if loop_full {
        last_roots.push(last.after.flags);
        need = need_of(&mut effects().chain(exits()).chain([(last.after.flags, sake_ssa::demand::ALL)]));
    }
    let mut main = alloc_flags(block.nodes.len());
    reach(block, block.effects.iter().flat_map(|effect| effect.operands()).chain(last_roots.iter().copied()), &mut main);
    let values = u32::try_from(block.nodes.len()).ok()?;
    let status = FIRST_VALUE.saturating_add(values);
    let entry = status.saturating_add(1);
    let (loop_a, loop_b) = (entry.saturating_add(1), entry.saturating_add(2));
    // 最後の EIP が先頭と違う定数 (または先頭と違う定数どうしの選択) なら周を繰り返さない。
    let other = |value: Value| matches!(block.node(value), Some(Node::Const(k)) if k != block.start);
    let loops = match block.node(last.after.eip) {
        Some(Node::Const(k)) => k == block.start,
        Some(Node::Select(_, a, b)) => !(other(a) && other(b)),
        Some(Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Un(..)) | None => true,
    };
    let inline = inlined(block, &main, &last_roots);
    let mut order: Vec<usize> = (0..block.nodes.len()).filter(|at| main.get(*at).copied().unwrap_or(false)).collect();
    order.sort_by_key(|at| times.get(*at).copied().unwrap_or(u32::MAX));
    let code = Body::with_capacity(block.nodes.len().saturating_mul(16));
    let mut tier =
        Tier { block, code, done: alloc_flags(block.nodes.len()), order, next: 0, need: Vec::new(), inline, status, chain: head.chain(), entry, kept: [false; 8], flags: head.flags(), loop_full, loops, loop_flags: flags_write(block, &last), loop_a, loop_b };
    // 周を繰り返さないブロックでは、記憶のレジスタはどの抜け道でも入口の値なので、入口の値のままの欄は書かない。
    for ((index, _), value) in REG_SLOTS.into_iter().zip(last.after.regs) {
        let kept = !loops || tier.entry_value(index, value);
        if let Some(slot) = usize::try_from(index).ok().and_then(|at| tier.kept.get_mut(at)) {
            *slot = kept;
        }
    }
    let loaded = tier.entry_reads();
    crate::emit::enter(&mut tier.code, block.start);
    for ((index, offset), read) in REG_SLOTS.into_iter().zip(loaded) {
        if read {
            tier.konst(0);
            tier.op(Instruction::I32Load(at_state(offset)));
            tier.op(Instruction::LocalSet(ENTRY.saturating_add(index)));
        }
    }
    tier.konst(0);
    tier.op(Instruction::I32Load(at_state(input_offset(Input::Flags))));
    tier.op(Instruction::LocalSet(ENTRY_FLAGS));
    // 入口: TF が立っていれば何もせずに返る。実行量は 1 以上で呼ばれる。
    tier.op(Instruction::LocalGet(ENTRY_FLAGS));
    tier.konst(sake_cpu::Flags::TF);
    tier.op(Instruction::I32And);
    tier.exit_if(None, 0, Code::Interpret);
    tier.materialize_entry(need);
    // $short: 周の入口へ戻して返る (Code::Short)。関数の一番外のブロック。
    tier.op(Instruction::Block(wasm_encoder::BlockType::Empty));
    tier.op(Instruction::Loop(wasm_encoder::BlockType::Empty));
    // 周の全ての命令を実行するだけの実行量が無ければ、何もせずに周の入口で返る (命令ごとに実行量を
    // 確かめて、その statepoint の状態を書き戻す抜け道を作らない)。
    tier.op(Instruction::LocalGet(0));
    tier.op(Instruction::LocalGet(DONE));
    tier.op(Instruction::I64Sub);
    tier.op(Instruction::I64Const(i64::from(count)));
    tier.op(Instruction::I64LtU);
    tier.short_if();
    let mut before: Option<Step> = None;
    for (index, step) in (0u32..).zip(&block.steps) {
        for k in step.first..step.end {
            tier.advance(&times, k);
            let effect = block.effects.get(usize::try_from(k).ok()?).copied()?;
            tier.effect(k, effect, before, index, *step);
        }
        before = Some(*step);
    }
    tier.advance(&times, u32::MAX);
    if loops {
        tier.again(last, count);
    }
    tier.exit(Some(last), count, Code::Next);
    tier.op(Instruction::End);
    tier.op(Instruction::End);
    tier.exit(None, 0, Code::Short);
    tier.op(Instruction::End);
    Some(wrap(head, &tier.code, values.saturating_add(4).saturating_add(FIRST_VALUE.saturating_sub(ENTRY))))
}
