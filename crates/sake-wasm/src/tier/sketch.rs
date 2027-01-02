//! 命令を書く前に、ブロックごとに決めておくこと: 本筋で計算する値とその順、式のまま書く値、入口の EFLAGS の要るビット、
//! XMM・x87・MMX の見通し。

use sake_num::{Absent, OrAbsent as _};
use sake_ssa::demand::{ALL, FlagsWrite, demand_at, flags_write, materialized_uses, state_uses};
use sake_ssa::ir::{Block, Effect, Input, Node, Step, Value};
use wasm_encoder::Instruction;

use super::layout::{Layout, Room, SCRATCH, Size};
use super::{REG_SLOTS, Tier, at_state, input_offset, mmx, placed, region, x87, xmm, ENTRY, ENTRY_FLAGS};
use crate::body::Body;
use crate::head::Head;
use crate::plan::{alloc_flags, count_inline_use, inlined, inlined_with_uses, inlined_with_counts, loaded_nodes, order, reach, repeats};

/// 局所変数を置く前の、XMM・x87・MMX の見通し。
pub(super) struct Plans {
    pub(super) xmm: xmm::Plan,
    pub(super) x87: x87::Plan,
    pub(super) mmx: mmx::Plan,
}

/// 一つのブロックの見通し。
pub(super) struct Sketch<'a> {
    pub(super) block: &'a Block,
    /// 値ごとの、決まる時。
    times: Vec<u32>,
    /// 最後の statepoint。
    pub(super) last: Step,
    /// 命令の数。
    pub(super) count: u32,
    /// 入口の EFLAGS の要るビット。
    pub(super) need: u32,
    /// 次に走るブロック (次の周か領域の次のブロック) が、最後の statepoint の EFLAGS の値そのものを入口から読むか。
    pub(super) full: bool,
    /// 自分の先頭へ戻る周を繰り返すか。
    pub(super) loops: bool,
    /// 本筋の値の順。
    order: Vec<usize>,
    /// 式のまま書く値。
    inline: Vec<bool>,
    loaded: Vec<Option<usize>>,
    pub(super) plans: Plans,
}

/// 命令の書き方。
#[derive(Clone, Copy)]
pub(super) struct Style {
    pub(super) compact_exits: bool,
    /// 表の先頭と領域の先頭を局所変数から読むか。
    pub(super) shared_bases: bool,
    pub(super) region: Option<region::Shared>,
}

/// 命令を書き始められる形。
pub(super) struct Drawn<'a> {
    pub(super) tier: Tier<'a>,
    pub(super) times: Vec<u32>,
    pub(super) size: Size,
}

/// 周の実行量は入口で確かめる。途中の出口は作用からだけ開く:
/// 失敗なら作用のある命令の前、コードへの書き込みならその命令の後。
/// 終端は含めない (呼び出し側が別に扱う)。
fn fault_boundary(pair: &[Step]) -> Option<Step> {
    let step = *pair.first()?;
    let next = pair.get(1)?;
    if step.range().is_empty() && next.range().is_empty() {
        None
    } else {
        Some(step)
    }
}

/// 途中の抜け道に使う値を、後でそのまま配置に使う表に数える。
fn fault_uses(block: &Block) -> Vec<u8> {
    let mut uses = vec![0u8; block.nodes.len()];
    for step in block.steps.windows(2).filter_map(fault_boundary) {
        for (value, _) in state_uses(block, &step).into_iter().flatten() {
            count_inline_use(&mut uses, value);
        }
    }
    uses
}

/// 入口の EFLAGS の要るビット: 作用と、書く可能性のある statepoint に要るもの (作用の前後と終端)。`full` なら最後の
/// statepoint の EFLAGS の値の全てのビットにも要るもの。
///
/// # 契約
/// - 後: 実際に使う EFLAGS のビットを含む需要解析 ([`demand_at`]) の見積もり @test(joined_programs_match_the_reference)
pub(super) fn entry_need(block: &Block, full: bool) -> u32 {
    let effects = block.effects.iter().flat_map(|effect| effect.operands()).map(|value| (value, ALL));
    let exits = block.steps.windows(2).filter_map(fault_boundary).chain(block.steps.last().copied()).flat_map(|step| state_uses(block, &step).into_iter().flatten());
    let value = block.steps.last().filter(|_| full).into_iter().flat_map(|last| materialized_uses(block, last).into_iter().flatten());
    block.nodes.iter().position(|node| *node == Node::Input(Input::Flags)).and_then(Value::at)
        .map(|target| demand_at(block, effects.chain(exits).chain(value), target)).absent(Absent::Omitted, 0)
}

impl<'a> Sketch<'a> {
    /// 一つで module になるブロック。
    ///
    /// # 契約
    /// - 拒む: 命令が無いか、値の時が決まらなければ `None`
    /// - 後: 先頭へ戻りうるなら周を繰り返し、入口から読む状態フラグを周が決めるなら full な見通し @test(optimized_blocks_run_the_same_as_the_reference)
    pub(super) fn alone(block: &'a Block, form: x87::Form) -> Option<Sketch<'a>> {
        let last = *block.steps.last()?;
        let need = entry_need(block, false);
        // 周を繰り返すとき、遅延した形の決めるビットを本筋が入口から読むなら、次の周の入口に値そのものを置く。
        let full = match flags_write(block, &last) {
            FlagsWrite::Lazy(lazy) => need & lazy.op.defines() != 0,
            FlagsWrite::Unchanged | FlagsWrite::Value(_) => false,
        };
        let need = if full { entry_need(block, true) } else { need };
        Sketch::new(block, form, need, full, Some(last.after().eip), repeats(block, last.after().eip))
    }

    /// 領域の中のブロック。`leaves` は最後の statepoint の EIP の代わりに終わりで要る値 (行き先を選ぶ条件など)。
    ///
    /// # 契約
    /// - 拒む: 命令が無いか、値の時が決まらなければ `None`
    /// - 後: 周を繰り返さない、`need` と `full` の見通し @test(joined_programs_match_the_reference)
    pub(super) fn within(block: &'a Block, form: x87::Form, need: u32, full: bool, leaves: Option<Value>) -> Option<Sketch<'a>> {
        Sketch::new(block, form, need, full, leaves, false)
    }

    /// 作用と最後の状態と `leaves` に要る値を、時の順に本筋で計算する見通し。x87 のスタックの形が周で変わるなら周を繰り返さない。
    fn new(block: &'a Block, form: x87::Form, need: u32, full: bool, leaves: Option<Value>, loops: bool) -> Option<Sketch<'a>> {
        let times = block.checked_times()?;
        let last = *block.steps.last()?;
        let count = u32::try_from(block.steps.len()).ok()?;
        let eip = last.after().eip;
        // state_uses は固定長の配列で、追加の根も高々三つ。順番と重複を保ったまま、局所の反復子を再利用する。
        let state = state_uses(block, &last);
        let roots = |terminal: Option<Value>| state.into_iter().flatten().filter_map(|(value, _)| (value != eip).then_some(value))
            .chain(last.after().regs.contains(&eip).then_some(eip))
            .chain(terminal)
            .chain(if full { materialized_uses(block, &last).into_iter().flatten().map(|(value, _)| value).collect::<Vec<_>>() } else { Vec::new() });
        let mut main = alloc_flags(block.nodes.len());
        reach(block, block.effects.iter().flat_map(|effect| effect.operands()).chain(roots(leaves)), &mut main);
        // x87 は、周の終わりのスタックの形が入口と同じときだけ周を繰り返す。
        let mmx = mmx::Plan::new(block);
        let x87 = x87::plan(block, loops, mmx.any, form);
        let loops = x87.loopable;
        // XMM の欄の書き込みの値は使う所で積む (局所変数を受け取らない)。
        let inline = if loops {
            // 行き先の番地は、反復そのものには要らない。EIP 専用であれば出口だけで組み立てる。
            let defer = !full && count > 1 && super::round::direct(block, eip)
                && state.into_iter().flatten().filter(|(value, _)| *value == eip).count() == 1;
            let effects = block.effects.iter().flat_map(placed);
            if defer {
                inlined_with_uses(block, &main, roots(None).chain(effects), core::iter::once(eip))
            } else {
                inlined(block, &main, roots(leaves).chain(effects))
            }
        } else {
            // 終端は value() で読む。途中の抜け道で使う根も数え、同じ式を何度も書かない。
            // 作用へ局所変数の番号で渡す値は、従来どおり局所変数に置く。
            let uses = fault_uses(block);
            inlined_with_counts(block, &main, block.effects.iter().flat_map(placed), roots(leaves), uses)
        };
        let order = order(&main, &times);
        let loaded = loaded_nodes(block);
        let xmm = xmm::plan(block, &loaded);
        Some(Sketch { block, times, last, count, need, full, loops, order, inline, loaded, plans: Plans { xmm, x87, mmx } })
    }

    /// 広さ `room` の局所変数を置いて、`code` の続きに命令を書き始める。
    pub(super) fn draw(self, head: &Head, room: Room, mut code: Body, style: Style) -> Drawn<'a> {
        let Sketch { block, times, last, count: _, need: _, full, loops, order, mut inline, loaded, plans } = self;
        let Layout { scratch, floats, fast_mxcsr, xmm, x87, mmx, size } = Layout::new(room, style.region.map(region::Shared::locals).absent(Absent::Omitted, 0), plans);
        code.compact_locals(size.i32s);
        let at = |n: u32| scratch.saturating_add(n);
        const { assert!(SCRATCH == 14, "作業用の局所変数は 14 個") };
        // 周の EIP を式のまま出口まで遅らせられるときだけ、実行量不足と通常の出口を共用。
        // 別々の出口を選んだ場合は、従来通り反復の判定も局所変数の番地を読む。
        let partial = if loops && let Some(slot) = inline.get_mut(last.after().eip.index()) {
            *slot &= style.compact_exits;
            (*slot).then_some(at(6))
        } else {
            None
        };
        let tier = Tier {
            block,
            compact_exits: style.compact_exits,
            code,
            fault_exit: None,
            done: alloc_flags(block.nodes.len()),
            loaded,
            order,
            next: 0,
            need: Vec::new(),
            pending: Vec::new(),
            inline,
            status: at(0),
            chain: head.chain(),
            entry: at(1),
            wide: at(7),
            entries: [at(8), at(9), at(10), at(11), at(12), at(13)],
            hoisted: smallvec::SmallVec::new(),
            located: None,
            forwarded: None,
            kept: style.region.map(|region| region.untouched.regs()).absent(Absent::Omitted, [false; 8]),
            flags: head.flags(),
            loop_full: full,
            loops,
            loop_flags: flags_write(block, &last),
            loop_a: at(2),
            loop_b: at(3),
            partial,
            bases: if style.shared_bases { crate::fast::Bases::Locals { tlb: at(4), region: at(5) } } else { crate::fast::Bases::State },
            floats,
            fast_mxcsr,
            xmm,
            xmm_dirty: 0,
            xmm_known: [None; xmm::HALVES],
            xmm_i32_origin: 0,
            mxcsr_checked: false,
            vec_valid: 0,
            vec_known: [None; 8],
            vec_stale: 0,
            x87,
            mmx,
            region: style.region,
        };
        Drawn { tier, times, size }
    }
}

impl Tier<'_> {
    /// 関数の入口: 走っているブロックの印を書き、`loaded` のレジスタと EFLAGS を読み、TF が立っていれば何もせずに返る。
    ///
    /// # 契約
    /// - 後: 印と `loaded` のレジスタ・EFLAGS を読む命令と、TF が立っていれば返る命令を足す @test(only_the_registers_a_block_uses_are_read_at_entry) @test(trap_flag_exit_preserves_reused_backing_state)
    #[flux_rs::spec(fn(&mut Self, [bool; 8]) -> ())]
    pub(super) fn prologue(&mut self, loaded: [bool; 8]) {
        crate::emit::enter(&mut self.code, self.block.start());
        for ((index, offset), read) in REG_SLOTS.into_iter().zip(loaded) {
            if read {
                self.konst(0);
                self.op(Instruction::I32Load(at_state(offset)));
                self.op(Instruction::LocalSet(ENTRY.saturating_add(index)));
            }
        }
        self.konst(0);
        self.op(Instruction::I32Load(at_state(input_offset(Input::Flags))));
        // 実行量は 1 以上で呼ばれる。
        self.op(Instruction::LocalTee(ENTRY_FLAGS));
        self.konst(sake_cpu::Flags::TF);
        self.op(Instruction::I32And);
        self.trap_flag_exit();
    }

    /// ブロックの全ての命令を順に書く。後は、本筋の値が全て計算してあり、XMM の半分の局所変数が新しい。
    ///
    /// # 契約
    /// - 拒む: 作用の番号が表の外なら `None`
    /// - 後: 作用を順に、その前に決まる値の後に書く命令を足す @test(optimized_blocks_run_the_same_as_the_reference)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Option<()>)]
    pub(super) fn steps(&mut self, times: &[u32]) -> Option<()> {
        let block = self.block;
        let mut before: Option<Step> = None;
        for (index, step) in (0u32..).zip(&block.steps) {
            // 整数の読み書きは同じ命令の前の状態へ抜ける。コードへの書き込みは
            // 命令の後の状態へ別に抜ける。ベクトル・x87・MMX の状態が変わる場合はまとめない。
            let range = step.range();
            let shared = self.compact_exits && self.xmm.count == 0 && self.xmm.vector_count == 0
                && !self.x87.plan.any && !self.mmx.plan.any && range.len() > 1
                && range.clone().all(|k| usize::try_from(k).ok().and_then(|k| block.effects.get(k))
                    .is_some_and(|effect| matches!(effect, Effect::Load { .. } | Effect::Store { .. })));
            if shared {
                self.op(Instruction::Block(wasm_encoder::BlockType::Empty));
                self.op(Instruction::Block(wasm_encoder::BlockType::Empty));
                self.fault_exit = Some(self.code.depth());
            }
            for k in range {
                self.advance(times, k);
                let effect = block.effects.get(usize::try_from(k).ok()?).copied()?;
                self.effect(k, effect, before, index, *step);
            }
            if shared {
                self.op(Instruction::Br(1));
                self.op(Instruction::End);
                self.fault_exit = None;
                self.exit(before, index, crate::abi::Code::Fault);
                self.op(Instruction::End);
            }
            before = Some(*step);
        }
        // 写しの方が新しい半分を局所変数へ戻す (次の周と後の抜け道は半分の局所変数を読む)。
        self.settle_mask(u16::MAX);
        self.advance(times, u32::MAX);
        Some(())
    }
}
