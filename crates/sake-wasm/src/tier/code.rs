//! 値と出口の命令の書き出し。

use crate::ops::{bin, widen};
use sake_num::{Absent, Clamped, OrAbsent as _};
use sake_ssa::ir::{Bin, Effect, Input, Node, Step, Un, Value};
use wasm_encoder::Instruction;
use crate::abi::{self, Code};
use crate::plan::DONE;
use super::{ENTRY, ENTRY_FLAGS, FIRST_VALUE, Hoisted, Tier, at_state, input_offset, local};

impl Tier<'_> {
    /// レジスタの欄 `index` を最後の statepoint が入口の値のまま残すか。
    pub(super) fn kept(&self, index: u32) -> bool {
        usize::try_from(index).ok().and_then(|at| self.kept.get(at)).copied().absent(Absent::PastEnd, false)
    }

    /// 命令 `instruction` を末尾へ足す。
    pub(super) fn op(&mut self, instruction: Instruction<'static>) {
        self.code.push(instruction);
    }

    /// 定数 `value` を積む命令を足す。
    #[flux_rs::spec(fn(&mut Self, u32) -> ())]
    pub(super) fn konst(&mut self, value: u32) {
        self.op(Instruction::I32Const(value.cast_signed()));
    }

    /// 値 `value` をスタックに積む: 局所変数に置く値はその局所変数を読み、式のまま書く値
    /// ([`inlined`]) はその式を書く。
    pub(super) fn value(&mut self, value: Value) {
        if self.inline.get(value.index()).copied().absent(Absent::PastEnd, false) {
            self.expression(value.index());
        } else {
            self.op(Instruction::LocalGet(local(self.block, value)));
        }
    }

    /// 値 `at` の式をスタックに積む (使う値は計算してある)。読み出しの値は作用が書いた局所変数。
    #[flux_rs::spec(fn(&mut Self, usize) -> ())]
    pub(super) fn expression(&mut self, at: usize) {
        let Some(node) = self.block.node_at(at) else { return };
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
            Node::Load(_) => self.op(Instruction::LocalGet(FIRST_VALUE.saturating_add(u32::clamped(at)))),
            Node::Bin(op, a, b) => {
                if op == Bin::Eq && let Some(value) = crate::plan::equal_zero(self.block, a, b) {
                    self.value(value);
                    self.op(Instruction::I32Eqz);
                } else {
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
            }
            Node::Un(op, a) => {
                self.value(a);
                self.op(match op {
                    Un::Ctz => Instruction::I32Ctz,
                    Un::Clz => Instruction::I32Clz,
                });
            }
            Node::Select(c, a, b) => {
                let (c, a, b) = self.selected(c, a, b);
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
    #[flux_rs::spec(fn(&mut Self, usize) -> ())]
    pub(super) fn compute(&mut self, at: usize) {
        let Some(node) = self.block.node_at(at) else { return };
        if matches!(node, Node::Load(_) | Node::Input(Input::Reg(_) | Input::Flags)) || self.inline.get(at).copied().absent(Absent::PastEnd, false) {
            return;
        }
        self.expression(at);
        self.op(Instruction::LocalSet(FIRST_VALUE.saturating_add(u32::clamped(at))));
    }

    /// 本筋の値のうち、時 `time` までに決まるものを計算する。
    /// 本筋の値は決まる時の順 ([`Tier::order`]) に一度ずつ見る。
    #[flux_rs::spec(fn(&mut Self, &[u32], u32) -> ())]
    pub(super) fn advance(&mut self, times: &[u32], time: u32) {
        while let Some(at) = self.order.get(self.next).copied() {
            if times.get(at).is_none_or(|t| *t > time) {
                break;
            }
            self.next = self.next.saturating_add(1);
            if !self.done.get(at).copied().absent(Absent::PastEnd, true) {
                self.compute(at);
                if let Some(slot) = self.done.get_mut(at) {
                    *slot = true;
                }
            }
        }
    }

    /// 値 `value` が周で変わらなければ真 (`invariant` は番号ごとの判定の途中経過)。
    /// セグメントの基底は入口で読むきりで周では変わらない。局所変数に置かれることがある (使う所が
    /// 二つ以上か作用が番号で受け取る) ので、式だけでなく入力そのものも不変として扱う。
    #[flux_rs::spec(fn(&Self, &[bool], Value) -> bool)]
    fn invariant_operand(&self, invariant: &[bool], value: Value) -> bool {
        match self.block.nodes.get(value.index()) {
            Some(Node::Const(_) | Node::Input(Input::FsBase | Input::GsBase)) => true,
            Some(Node::Input(Input::Reg(reg))) => self.kept(reg.number()),
            Some(Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..)) => invariant.get(value.index()).copied().absent(Absent::PastEnd, false),
            Some(Node::Input(_) | Node::Load(_) | Node::Packed(_)) | None => false,
        }
    }

    /// 周の前に、周で変わらない値 (定数と、周の入口の局所変数が書き換わらないレジスタの入口の値だけから決まる式) を
    /// 一度だけ計算する。周の中で計算すると一周ごとに掛かる分だけ無駄。計算した値は `done` に入れ、本筋では計算しない。
    /// 読み出しと、周の終わりに写し直すレジスタ (`kept` が偽) の入口の値に依存する式は周ごとに変わるので対象外。
    /// あわせて、周で変わらない番地への読み書きの表の項目の番地を周の前に計算する (項目の中身は読み書きごとに読み直す)。
    #[flux_rs::spec(fn(&mut Self) -> ())]
    pub(super) fn hoist_invariants(&mut self) {
        let mut invariant: smallvec::SmallVec<[bool; 256]> = smallvec::smallvec![false; self.block.nodes.len()];
        for at in 0..self.block.nodes.len() {
            let Some(&node) = self.block.nodes.get(at) else { break };
            // 引き算の桁の演算は全て全域で計算できる。割り算 (Wide) は除数が 0 なら実行量不足の出口より先で
            // 止まると見え方が変わるので対象外。判定は番号の順なので、式が読む値は先に決まっている。
            let fixed = match node {
                Node::Const(_) | Node::Input(Input::FsBase | Input::GsBase) => true,
                Node::Bin(..) | Node::Un(..) | Node::Select(..) => crate::ops::operands(node).into_iter().flatten().all(|value| self.invariant_operand(&invariant, value)),
                Node::Wide(..) | Node::Input(_) | Node::Load(_) | Node::Packed(_) => false,
            };
            if let Some(slot) = invariant.get_mut(at) {
                *slot = fixed;
            }
        }
        for position in 0..self.order.len() {
            let Some(&at) = self.order.get(position) else { break };
            if !invariant.get(at).copied().absent(Absent::PastEnd, false) || self.done.get(at).copied().absent(Absent::PastEnd, true) {
                continue;
            }
            self.compute(at);
            if let Some(slot) = self.done.get_mut(at) {
                *slot = true;
            }
        }
        // 読み書きの番地のうち、周で変わらないものは、表の項目を探す計算 (項目の番地・最後のバイトの頁・領域の
        // 先頭に番地を足したもの) を周の前に済ませる。番地の値は作用が番号で受け取るので局所変数にあり、上で
        // 周の前に計算してある。頁はアクセスのバイト数で変わるので、(番地, バイト数) ごとに二つまで。
        for effect in self.block.effects.iter().copied() {
            let pair = match effect {
                Effect::Load { addr, width } | Effect::Store { addr, width, .. } => Some((addr, width.bytes())),
                Effect::LoadWide { addr, span } => Some((addr, span.bytes())),
                Effect::StoreWide { addr, chunk } => Some((addr, match chunk {
                    sake_ssa::ir::Chunk::Eight(_) => 8,
                    sake_ssa::ir::Chunk::Sixteen(_) => 16,
                })),
                Effect::X87(step) => step.stored_bits().map(|bits| (step.addr, bits / 8)),
                Effect::Trap { .. } | Effect::LoadLane { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr | Effect::Float(_) | Effect::X87Wait => None,
            };
            let Some((addr, bytes)) = pair else { continue };
            // アクセスの幅は 16 バイトまで (それ以上は表の項目の確かめの形が成り立たない)。
            if bytes == 0 || bytes > 16 || !invariant.get(addr.index()).copied().absent(Absent::PastEnd, false) || self.hoisted.iter().any(|hoisted| hoisted.addr == addr && hoisted.bytes == bytes) {
                continue;
            }
            let base = self.hoisted.len().saturating_mul(3);
            let Some(&entry) = self.entries.get(base) else { break };
            let (Some(&page), Some(&region)) = (self.entries.get(base.saturating_add(1)), self.entries.get(base.saturating_add(2))) else { break };
            crate::fast::hoist_address(&mut self.code, local(self.block, addr), bytes, entry, page, region, self.bases);
            self.hoisted.push(Hoisted { addr, bytes, entry, page, region });
        }
    }

    /// 命令 `step` の後の状態 (周の入口なら `None`) を記憶へ書き、命令の数 (DONE + 未計上の `steps`) と理由
    /// `code` で返る。本筋で計算していない値は、ここで計算する。周の入口の EFLAGS は、周を繰り返した後なら
    /// 局所変数から書く ([`Tier::store_loop_flags`])。
    #[flux_rs::spec(fn(&mut Self, Option<Step>, u32, Code) -> ())]
    pub(super) fn exit(&mut self, step: Option<Step>, steps: u32, code: Code) {
        self.flush_halves();
        self.x87_flush(step);
        self.mmx_flush(step);
        if let Some(region) = self.region {
            self.region_leave(region, step, steps, code);
            return;
        }
        if step.is_none() {
            self.store_entry_registers();
            self.konst(0);
            self.konst(self.block.start());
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
            if steps == 0 && let Some(partial) = self.partial {
                // 周の共通の出口。端数が残れば関数のラベルへ Short を渡し、他は連結する。
                self.op(Instruction::I32Const(Code::Short.number()));
                self.op(Instruction::LocalGet(partial));
                self.op(Instruction::BrIf(self.code.depth()));
                self.op(Instruction::Drop);
            }
            // つながらなければ chain が Next を返す。
            crate::emit::chain(&mut self.code, local(self.block, step.after().eip), used, self.chain);
        } else if code == Code::Short {
            // $short は関数の末尾に一つだけあり、直後の end がこの値を返す。
            self.op(Instruction::I32Const(code.number()));
        } else {
            self.return_code(code);
        }
    }

    /// Code を積んで関数から返る命令を足す。
    pub(super) fn return_code(&mut self, code: Code) {
        self.op(Instruction::I32Const(code.number()));
        self.op(Instruction::Return);
    }

    /// まだ周に入らない TF の抜け道。レジスタ・EFLAGS・XMM と実行数は入口の記憶のまま。
    ///
    /// # 契約
    /// - 前: スタックの上に TF の真偽、周に入る前 (DONE は 0、レジスタ・EFLAGS・XMM の記憶はまだ変えていない) @caller
    /// - 後: TF が立っていれば EIP をブロック先頭に戻し、それ以外の CPU の状態と実行数を変えず Interpret で返る命令を足す @test(trap_flag_exit_preserves_reused_backing_state)
    pub(super) fn trap_flag_exit(&mut self) {
        if !self.compact_exits {
            self.exit_if(None, 0, Code::Interpret);
            return;
        }
        self.leave_before_start(Code::Interpret);
    }

    /// まだ一周も走っていなければ、入口の番地だけを戻して返せる。
    pub(super) fn leave_before_start(&mut self, code: Code) {
        self.op(Instruction::If(wasm_encoder::BlockType::Empty));
        self.konst(0);
        self.konst(self.block.start());
        self.op(Instruction::I32Store(at_state(abi::EIP)));
        self.return_code(code);
        self.op(Instruction::End);
    }

    /// スタックの上の i32 が 0 でなければ抜ける。
    #[flux_rs::spec(fn(&mut Self, Option<Step>, u32, Code) -> ())]
    pub(super) fn exit_if(&mut self, step: Option<Step>, steps: u32, code: Code) {
        if code == Code::Fault
            && let Some(depth) = self.fault_exit
        {
            self.op(Instruction::BrIf(self.code.depth().saturating_sub(depth)));
            return;
        }
        self.op(Instruction::If(wasm_encoder::BlockType::Empty));
        self.exit(step, steps, code);
        self.op(Instruction::End);
    }

    /// スタックの上の i32 が 0 でなければ、周の入口へ戻して返る ([`Code::Short`]、関数の一番外の
    /// ブロック `$short` へ移る)。
    pub(super) fn short_if(&mut self) {
        self.op(Instruction::BrIf(self.code.depth().saturating_sub(1)));
    }
}
