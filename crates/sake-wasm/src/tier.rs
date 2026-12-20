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
use sake_cpu::exec::{BlockLimit, Bus, Gate};
use sake_meter::{Frame, Meter, Phase};
use sake_ssa::demand::{FlagsWrite, demand, flags_write, state_uses};
use sake_ssa::ir::{Block, Input, Node, Step, Un, Value};
use wasm_encoder::Instruction;

use crate::abi::{self, Code};
use crate::body::Body;
use crate::compiler::Passes;
use crate::head::Head;
use crate::emit::at;

pub(crate) use crate::ops::{bin, operands, widen};

mod effect;
mod entry;
mod lazy;
mod round;
mod xmm;

/// 局所変数: 0 は引数 `budget`、1 は前の周までに実行した命令の数 (i64)、2 から周の入口の
/// レジスタ 8 つと EFLAGS、その後に値 (値の番号の順)、その後に作業用が二つ (`status`・`entry`)。
const DONE: u32 = 1;
const ENTRY: u32 = 2;
const ENTRY_FLAGS: u32 = 10;
const FIRST_VALUE: u32 = 11;

impl crate::divide::Stack for Tier<'_> {
    fn value(&mut self, value: Value) {
        Tier::value(self, value);
    }

    fn op(&mut self, instruction: Instruction<'static>) {
        Tier::op(self, instruction);
    }
}

struct Tier<'a> {
    block: &'a Block,
    /// 出口の命令列を詰めるか。翻訳時だけ用い、実行器には渡さない。
    compact_exits: bool,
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
    /// 速い経路の表の先頭と領域の先頭の読み方 (読み書きが二つ以上あれば入口で局所変数へ読む)。
    bases: crate::fast::Bases,
    /// SSE の計算の作業用の f64 の局所変数の最初の番号 (f32 はその [`crate::emit::FLOAT_LOCALS`] 個後)。浮動小数点の
    /// 作用があるブロックだけが宣言する。
    floats: u32,
    /// MXCSR が速い経路の値か (1 か 0) の i32 の局所変数 (浮動小数点の作用があるブロックだけ)。ブロックの中では MXCSR は
    /// 変わらない (変えうる計算は参照実行器へ抜ける) ので、入口で一度だけ読む。
    fast_mxcsr: u32,
    /// XMM の半分の局所変数の割り当て ([`xmm`])。
    xmm: xmm::Plan,
    /// 抜けるときに記憶へ書き戻す半分 (ここまでに書いた半分。周を繰り返すなら書く半分の全て)。
    xmm_dirty: u16,
    /// 半分ごとに、周の中で作った下位のスカラー値について分かること。入口の値には仮定を置かない。
    xmm_known: [Option<sake_cpu::ieee::Size>; xmm::HALVES],
    /// 半分ごとに、上の精度で符号付き i32 から作った値か (ビット half)。
    xmm_i32_origin: u16,
    /// MXCSR を確かめたか (周の中で最初に確かめる計算の後は、MXCSR は既定と分かっている: ブロックは一本道で、MXCSR は
    /// ブロックの中で変わらない)。
    mxcsr_checked: bool,
    /// XMM ごとに、v128 の写しの局所変数が二つの半分の局所変数と同じ値か (ビット xmm)。
    vec_valid: u8,
    /// XMM ごとに、全ての欄が (この周のパックの計算が作った) 正規化数か 0 と分かっている大きさ。
    vec_known: [Option<sake_cpu::ieee::Size>; 8],
    /// XMM ごとに、v128 の写しが半分の局所変数より新しいか (ビット xmm。vec_valid に含まれる)。
    vec_stale: u8,
}

/// 値の局所変数。周の入口のレジスタ・EFLAGS の値は、周の入口の局所変数そのもの (写さない)。
///
/// # 契約
/// - 後: 値 `value` の局所変数 (入口のレジスタ・EFLAGS は周の入口の局所変数、他は FIRST_VALUE + 番号)
///
/// 篩型で絞らない: 局所変数の番号は割り当てで決まる (並びの位置を探すので絞らない)
#[flux_rs::spec(fn(&Block, Value) -> u32)]
fn local(block: &Block, value: Value) -> u32 {
    match block.nodes.get(value.index()) {
        Some(Node::Input(Input::Reg(reg))) => ENTRY.saturating_add(reg.number()),
        Some(Node::Input(Input::Flags)) => ENTRY_FLAGS,
        Some(Node::Const(_) | Node::Input(Input::FsBase | Input::GsBase) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..)) | None => {
            FIRST_VALUE.saturating_add(value.0)
        }
    }
}

/// 使う所で式のまま書く値: 定数と周の入口のレジスタ・EFLAGS と、本筋で一度だけ使う演算。作用と
/// 最後の statepoint を書くのに要る値 (`forced_roots`) は局所変数に置く (速い経路とつなぎは局所変数の番号を受け取り、最後の
/// statepoint の値は周の入口の局所変数へ写す)。
///
/// # 契約
/// - 前: `main` の長さは値の数 @caller
/// - 後: 値ごとに、使う所で式のまま書くか: 作用と `forced_roots` が使わない定数と、本筋で一度だけ使う演算
///
/// 篩型で絞らない: 切れ端はどの長さでも (調べるだけ)
#[flux_rs::spec(fn(&Block, &[bool], &[Value]) -> Vec<bool>)]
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
    let mut force = |value: Value| {
        if let Some(slot) = forced.get_mut(value.index()) {
            *slot = true;
        }
    };
    for effect in &block.effects {
        // XMM の欄の書き込みの値は使う所で積む (局所変数を受け取らない)。
        if !matches!(effect, sake_ssa::ir::Effect::XmmStore { .. }) {
            effect.operands().for_each(&mut force);
        }
    }
    forced_roots.iter().copied().for_each(&mut force);
    block
        .nodes
        .iter()
        .zip(uses.iter().zip(&forced))
        .map(|(node, (uses, forced))| {
            !*forced
                && match node {
                    Node::Const(_) => true,
                    Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) => *uses == 1,
                    // 入口のレジスタ・EFLAGS は入口の局所変数を読む ([`local`])。
                    Node::Input(_) | Node::Load(_) => false,
                }
        })
        .collect()
}

/// `roots` から辿れる値。辿れる値の番号の上限 (根の番号の最大、根が無ければ 0) を返す。
///
/// # 契約
/// - 後: `roots` から辿れる値に `into` で印を付け (付けた印は消さない)、根の番号の最大 (根が無ければ 0) を返す
/// - 変える: into
///
/// 篩型で絞らない: 個数はどの値でも (辿るだけ)
#[flux_rs::spec(fn<I>(&Block, I, &mut [bool]) -> usize)]
fn reach<I: Iterator<Item = Value>>(block: &Block, roots: I, into: &mut [bool]) -> usize {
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

/// # 契約
/// - 後: 入口の状態 `input` の状態の記憶の中の位置
///
/// 篩型で絞らない: 記憶の位置は入力ごとの定数 (abi の配置を辿るので絞らない)
#[flux_rs::spec(fn(Input) -> u32)]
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
    /// - 後: レジスタの欄 `index` を最後の statepoint が入口の値のまま残すか
    ///
    /// 篩型で絞らない: 番号はどの値でも (調べるだけ)
    #[flux_rs::spec(fn(&Self, u32) -> bool)]
    fn kept(&self, index: u32) -> bool {
        usize::try_from(index).ok().and_then(|at| self.kept.get(at)).copied().unwrap_or(false)
    }

    /// 値 `value` がレジスタの欄 `index` の入口の値そのものか。
    ///
    /// # 契約
    /// - 後: 値 `value` がレジスタの欄 `index` の入口の値そのものか
    ///
    /// 篩型で絞らない: 番号はどの値でも (調べるだけ)
    #[flux_rs::spec(fn(&Self, u32, Value) -> bool)]
    fn entry_value(&self, index: u32, value: Value) -> bool {
        Reg::ALL.into_iter().find(|reg| reg.number() == index).is_some_and(|reg| self.block.nodes.get(value.index()) == Some(&Node::Input(Input::Reg(reg))))
    }

    /// # 契約
    /// - 後: 命令 `instruction` を末尾へ足す
    /// - 変える: self.code
    fn op(&mut self, instruction: Instruction<'static>) {
        self.code.push(instruction);
    }

    /// # 契約
    /// - 後: 定数 `value` を積む命令を足す
    /// - 変える: self.code
    ///
    /// 篩型で絞らない: 値はどの値でも (定数の命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    fn konst(&mut self, value: u32) {
        self.op(Instruction::I32Const(value.cast_signed()));
    }

    /// 値 `value` をスタックに積む: 局所変数に置く値はその局所変数を読み、式のまま書く値
    /// ([`inlined`]) はその式を書く。
    ///
    /// # 契約
    /// - 前: 値 `value` が式のまま書く値でなければ計算してある @caller
    /// - 後: 値 `value` を積む命令を足す (局所変数に置く値はその局所変数、式のまま書く値はその式)
    /// - 変える: self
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, usize) -> ())]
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
            Node::Wide(op, hi, lo, divisor) => crate::divide::wide(self, op, hi, lo, divisor),
        }
    }

    /// 値 `at` を局所変数へ計算する (使う値は計算してある)。読み出しの値は作用が書き、式のまま書く値は
    /// 局所変数に置かない。
    ///
    /// # 契約
    /// - 前: 値 `at` が使う値は計算してある @caller
    /// - 後: 値 `at` を局所変数へ計算する命令を足す (読み出しの値と式のまま書く値は置かない)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, usize) -> ())]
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
    /// - 後: 本筋の値のうち、時 `time` までに決まるものを決まる時の順に一度ずつ計算する
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (並べるだけ)
    #[flux_rs::spec(fn(&mut Self, &[u32], u32) -> ())]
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
    /// - 後: 命令 `step` の後の状態 (周の入口なら None: 入口の値のまま残らないレジスタだけ) を記憶へ書き、命令の数 (前の周まで + `steps`) と理由 `code` で返る命令を足す。本筋で計算していない値はここで計算する
    /// - 変える: self
    ///
    /// 篩型で絞らない: 個数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Option<Step>, u32, Code) -> ())]
    fn exit(&mut self, step: Option<Step>, steps: u32, code: Code) {
        self.flush_halves();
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
            self.store_state(step, code == Code::Next);
        }
        // 繰り返さないなら DONE の局所変数は初期値 0 のまま。実行数 0 の足し込みは共有されない状態の記憶を変えない。
        let used = [Instruction::LocalGet(DONE), Instruction::I64Const(i64::from(steps)), Instruction::I64Add];
        let used = if !self.compact_exits { &used[..] } else if !self.loops { &used[1..2] } else if steps == 0 { &used[..1] } else { &used[..] };
        if !self.compact_exits || self.loops || steps != 0 {
            crate::emit::add_steps(&mut self.code, crate::emit::Counter::Optimized, used);
        }
        if let (Some(step), Code::Next) = (step, code) {
            // つながらなければ chain が Next を返す。
            crate::emit::chain(&mut self.code, local(self.block, step.after.eip), used, self.chain);
        } else {
            self.return_code(code);
        }
    }

    /// # 契約
    /// - 後: Code を積んで関数から返る命令を足す
    /// - 変える: self.code
    fn return_code(&mut self, code: Code) {
        self.op(Instruction::I32Const(code.number()));
        self.op(Instruction::Return);
    }

    /// まだ周に入らない TF の抜け道。レジスタ・EFLAGS・XMM と実行数は入口の記憶のまま。
    ///
    /// # 契約
    /// - 前: スタックの上に TF の真偽、周に入る前 (DONE は 0、レジスタ・EFLAGS・XMM の記憶はまだ変えていない) @caller
    /// - 後: TF が立っていれば EIP をブロック先頭に戻し、それ以外の CPU の状態と実行数を変えず Interpret で返る命令を足す @test(trap_flag_exit_preserves_reused_backing_state)
    /// - 変える: self
    fn trap_flag_exit(&mut self) {
        if !self.compact_exits {
            self.exit_if(None, 0, Code::Interpret);
            return;
        }
        self.op(Instruction::If(wasm_encoder::BlockType::Empty));
        self.konst(0);
        self.konst(self.block.start);
        self.op(Instruction::I32Store(at_state(abi::EIP)));
        self.return_code(Code::Interpret);
        self.op(Instruction::End);
    }

    /// 命令 `step` の後の状態を書くのに要る値 ([`state_uses`]) を計算して、記憶の状態の欄・EFLAGS (書き方は
    /// [`flags_write`])・EIP へ書く。
    ///
    /// # 契約
    /// - 後: 命令 `step` の後の状態を書くのに要る値を計算して、記憶のレジスタの欄 (入口の値のまま残る欄は書かない)、EFLAGS (store_flags)、EIP へ書く命令を足す
    /// - 変える: self
    fn store_state(&mut self, step: Step, chain: bool) {
        let mut need = core::mem::take(&mut self.need);
        need.clear();
        need.resize(self.block.nodes.len(), false);
        let top = reach(self.block, state_uses(self.block, &step).into_iter().flatten().map(|(value, _)| value), &mut need);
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
        self.store_eip(step.after.eip, chain);
    }

    /// 記憶の `offset` へ値 `value` を書く。
    ///
    /// # 契約
    /// - 前: 値 `value` は計算してあるか式のまま書く値 @caller
    /// - 後: 記憶の `offset` へ値 `value` を書く命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Value) -> ())]
    fn store_word(&mut self, offset: u32, value: Value) {
        self.konst(0);
        self.value(value);
        self.op(Instruction::I32Store(at_state(offset)));
    }

    /// EIP の値 `eip` を記憶の EIP の欄へ書く。つなぎのある場合だけ局所変数にも残す。
    ///
    /// # 契約
    /// - 後: EIP の値 `eip` を記憶の EIP の欄へ書く命令を足す。chain ならつなぎの読む局所変数にも置く @test(compiled_exit_eip_and_steps_match_each_exit_kind)
    /// - 変える: self
    fn store_eip(&mut self, eip: Value, chain: bool) {
        if self.compact_exits && !chain {
            self.store_word(abi::EIP, eip);
            return;
        }
        let at = local(self.block, eip);
        let inline = self.inline.get(eip.index()).copied().unwrap_or(false);
        if inline && !self.compact_exits {
            self.expression(eip.index());
            self.op(Instruction::LocalSet(at));
        }
        self.konst(0);
        if inline && self.compact_exits {
            self.expression(eip.index());
            self.op(Instruction::LocalTee(at));
        } else {
            self.op(Instruction::LocalGet(at));
        }
        self.op(Instruction::I32Store(at_state(abi::EIP)));
    }

    /// 状態の欄 `index` (記憶の `offset`) へ値 `value` を書く。入口の値のまま残るなら書かない。
    ///
    /// # 契約
    /// - 後: 状態の欄 `index` (記憶の `offset`) へ値 `value` を書く命令を足す。入口の値のまま残るなら何も足さない
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号と位置はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32, Value) -> ())]
    fn store_slot(&mut self, index: u32, offset: u32, value: Value) {
        if !(self.kept(index) && self.entry_value(index, value)) {
            self.store_word(offset, value);
        }
    }

    /// スタックの上の i32 が 0 でなければ抜ける。
    ///
    /// # 契約
    /// - 後: スタックの上の i32 が 0 でなければ exit で抜ける命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 個数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Option<Step>, u32, Code) -> ())]
    fn exit_if(&mut self, step: Option<Step>, steps: u32, code: Code) {
        self.op(Instruction::If(wasm_encoder::BlockType::Empty));
        self.exit(step, steps, code);
        self.op(Instruction::End);
    }

    /// スタックの上の i32 が 0 でなければ、周の入口へ戻して返る ([`Code::Short`]、関数の一番外の
    /// ブロック `$short` へ移る)。
    ///
    /// # 契約
    /// - 後: スタックの上の i32 が 0 でなければ関数の一番外の `$short` へ移る (周の入口で Short で返る) 命令を足す
    /// - 変える: self.code
    fn short_if(&mut self) {
        self.op(Instruction::BrIf(self.code.depth().saturating_sub(1)));
    }
}

/// # 契約
/// - 後: `len` 個の偽
///
/// 篩型で絞らない: 長さはどの値でも (確保の数)
#[flux_rs::spec(fn(usize) -> Vec<bool>)]
fn alloc_flags(len: usize) -> Vec<bool> {
    vec![false; len]
}

/// # 契約
/// - 後: 状態の記憶の `offset` への 4 バイトの揃えの即値
///
/// 篩型で絞らない: 位置はどの値でも (即値へ写すだけ)
#[flux_rs::spec(fn(u32) -> wasm_encoder::MemArg)]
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
/// - 後: `eip` から持ち上げ、簡約し、重複ロードを除いたブロック。読み出しを除いたときだけ簡約し直し、`deduped` が真になる。段ごとに計測器の枠に入る @test(optimized_blocks_run_the_same_as_the_reference)
/// - 変える: bus, meter
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
#[flux_rs::spec(fn<B, R>(&mut B, u32, Option<Gate>, BlockLimit, &mut R) -> Prepared)]
pub fn prepare<B: Bus, R: Meter + ?Sized>(bus: &mut B, eip: u32, gate: Option<Gate>, limit: BlockLimit, meter: &mut R) -> Prepared {
    prepare_with(bus, eip, gate, Passes::default(), limit, meter)
}

/// # 契約
/// - 後: 実行時の命令読み出しで持ち上げ、選んだ最適化を順に行う。各段で計測器の枠に入る
/// - 変える: bus, meter
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
#[flux_rs::spec(fn<B, R>(&mut B, u32, Option<Gate>, Passes, BlockLimit, &mut R) -> Prepared)]
pub(crate) fn prepare_with<B: Bus, R: Meter + ?Sized>(bus: &mut B, eip: u32, gate: Option<Gate>, passes: Passes, limit: BlockLimit, meter: &mut R) -> Prepared {
    let open = meter.enter(Frame::Phase(Phase::Lift));
    let lifted = sake_ssa::lift::lift(bus, eip, gate, limit);
    meter.leave(open);
    optimize(lifted, passes, meter)
}

/// # 契約
/// - 前: lifted は持ち上げたブロック
/// - 後: 選んだ簡約と重複ロードの除去を順に行う。除いたときだけ deduped を立て、簡約が有効なら再び簡約する
/// - 変える: meter
pub(crate) fn optimize<R: Meter + ?Sized>(lifted: Block, passes: Passes, meter: &mut R) -> Prepared {
    let simplify = |block: Block, meter: &mut R| {
        if !passes.simplify {
            return block;
        }
        let open = meter.enter(Frame::Phase(Phase::Simplify));
        let simple = sake_ssa::simplify::simplify(&block);
        meter.leave(open);
        simple
    };
    let simple = simplify(lifted, meter);
    if !passes.dedupe_loads {
        return Prepared { block: simple, deduped: false };
    }
    let open = meter.enter(Frame::Phase(Phase::Dedupe));
    let deduped = sake_ssa::dedupe::dedupe_loads_changed(&simple);
    meter.leave(open);
    // 除いた読み出しが無ければ、簡約し直さず、無変更のブロックも複製しない。
    match deduped {
        Some(block) => Prepared { block: simplify(block, meter), deduped: true },
        None => Prepared { block: simple, deduped: false },
    }
}

/// ブロック `block` (約束の成り立つもの) の module。命令が一つも無ければ `None`。
///
/// # 契約
/// - 拒む: 約束の成り立たないブロックか、命令が一つも無いか、数が 32 ビットに収まらなければ `None`
/// - 後: Guest SSA のブロック `block` の最適化の段の module: baseline と同じ約束 (状態の記憶・import・返る理由) で、参照実行器と同じ結果になる。TF が立っていれば何もせずに Interpret、周の命令の分の実行量が無ければ周の入口で Short、自分の先頭へ戻るなら module の中で次の周を続ける @test(optimized_blocks_run_the_same_as_the_reference) @test(a_loop_to_its_own_start_runs_many_rounds_in_one_call) @test(registers_the_loop_keeps_are_not_written_back)
#[must_use]
///
/// 篩型で絞らない: 整数を受け取らず返さない (module のバイト列を作るだけ)
#[flux_rs::spec(fn(&Head, &Block) -> Option<Vec<u8>>)]
pub fn module(head: &Head, block: &Block) -> Option<Vec<u8>> {
    module_with_exits(head, block, true)
}

/// # 契約
/// - 拒む: module と同じ
/// - 後: module と同じ境界の Wasm を作る。compact_exits は出口の命令の書き方だけを選ぶ @test(compact_exits_are_enabled_by_default_and_change_only_the_emission)
///
/// 篩型で絞らない: 整数を受け取らず返さない (module のバイト列を作るだけ)
#[flux_rs::spec(fn(&Head, &Block, bool) -> Option<Vec<u8>>)]
pub(crate) fn module_with_exits(head: &Head, block: &Block, compact_exits: bool) -> Option<Vec<u8>> {
    let times = block.checked_times()?;
    let last = *block.steps.last()?;
    let count = u32::try_from(block.steps.len()).ok()?;
    let effects = || block.effects.iter().flat_map(|effect| effect.operands()).map(|value| (value, sake_ssa::demand::ALL));
    // 入口の EFLAGS の要るビット: 作用と、どの statepoint を書くのにも要るもの (途中の出口も含む)。
    let exits = || block.steps.iter().flat_map(|step| state_uses(block, step).into_iter().flatten());
    let entry_flags = block.nodes.iter().position(|node| *node == Node::Input(Input::Flags));
    let at_entry = |need: Vec<u32>| entry_flags.and_then(|at| need.get(at).copied()).unwrap_or(0);
    let mut need = at_entry(demand(block, effects().chain(exits())));
    // 周を繰り返すとき、遅延した形の決めるビットを本筋が入口から読むなら、次の周の入口に値そのものを置く。
    let loop_full = match flags_write(block, &last) {
        FlagsWrite::Lazy(lazy) => need & lazy.op.defines() != 0,
        FlagsWrite::Unchanged | FlagsWrite::Value(_) => false,
    };
    // 状態の根は多くて STATE_USES 個、それに一周の EFLAGS を足しても一度の確保で足りる。
    let mut last_roots: Vec<Value> = Vec::with_capacity(sake_ssa::demand::STATE_USES + 1);
    last_roots.extend(state_uses(block, &last).into_iter().flatten().map(|(value, _)| value));
    if loop_full {
        last_roots.push(last.after.flags);
        need = at_entry(demand(block, effects().chain(exits()).chain([(last.after.flags, sake_ssa::demand::ALL)])));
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
        Some(Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Wide(..)) | None => true,
    };
    // 読み書きが二つ以上か、読み書きのある周を繰り返しうるなら、表の先頭と領域の先頭を入口で一度だけ読む
    // (繰り返さない一つの読み書きなら読む回数は同じ)。
    let bases = if block.effects.len() >= 2 || (loops && !block.effects.is_empty()) {
        crate::fast::Bases::Locals { tlb: entry.saturating_add(3), region: entry.saturating_add(4) }
    } else {
        crate::fast::Bases::State
    };
    let inline = inlined(block, &main, &last_roots);
    let mut order: Vec<usize> = (0..block.nodes.len()).filter(|at| main.get(*at).copied().unwrap_or(false)).collect();
    order.sort_by_key(|at| times.get(*at).copied().unwrap_or(u32::MAX));
    let code = Body::with_capacity(block.nodes.len().saturating_mul(16));
    let has_floats = block.effects.iter().any(|effect| matches!(effect, sake_ssa::ir::Effect::Float(_)));
    let i32_locals = values.saturating_add(6).saturating_add(FIRST_VALUE.saturating_sub(ENTRY)).saturating_add(u32::from(has_floats));
    let floats = ENTRY.saturating_add(i32_locals);
    let fast_mxcsr = floats.saturating_sub(1);
    let float_count = if has_floats { crate::emit::FLOAT_LOCALS.saturating_mul(2) } else { 0 };
    let plan = xmm::plan(block, floats.saturating_add(float_count));
    let halves = plan.count;
    let mut tier =
        Tier { block, compact_exits, code, done: alloc_flags(block.nodes.len()), order, next: 0, need: Vec::new(), inline, status, chain: head.chain(), entry, kept: [false; 8], flags: head.flags(), loop_full, loops, loop_flags: flags_write(block, &last), loop_a, loop_b, bases, floats, fast_mxcsr, xmm: plan, xmm_dirty: 0, xmm_known: [None; xmm::HALVES], xmm_i32_origin: 0, mxcsr_checked: false, vec_valid: 0, vec_known: [None; 8], vec_stale: 0 };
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
    tier.trap_flag_exit();
    tier.load_halves();
    tier.materialize_entry(need);
    crate::fast::load_bases(&mut tier.code, bases);
    if has_floats {
        tier.load_fast_mxcsr();
    }
    // 周を繰り返すなら、どの抜け道でも前の周が書いた半分を書き戻す。
    if loops {
        tier.xmm_dirty = tier.xmm.written;
    }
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
    // 周の終わり: 写しの方が新しい半分を局所変数へ戻す (次の周と後の抜け道は半分の局所変数を読む)。
    tier.settle_mask(u16::MAX);
    tier.advance(&times, u32::MAX);
    if loops {
        tier.again(last, count);
    }
    tier.exit(Some(last), count, Code::Next);
    tier.op(Instruction::End);
    tier.op(Instruction::End);
    tier.exit(None, 0, Code::Short);
    tier.op(Instruction::End);
    Some(crate::emit::wrap_with(head, &tier.code, i32_locals, has_floats, (halves, tier.xmm.vector_count)))
}
