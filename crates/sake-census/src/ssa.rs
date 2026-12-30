//! SSA の命令の数え方。

use super::*;

/// Guest SSA のブロックの中身の数。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SsaCensus {
    /// 本筋で計算する演算 (作用と、最後の statepoint を書くのに要る値から辿れる、定数と入口の状態でない値)。
    pub main: u64,
    /// そのうち、最後の statepoint の EFLAGS を書くのにだけ要る演算。
    pub flags: u64,
    /// 途中の出口でだけ計算する演算。
    pub exits: u64,
    /// メモリの作用。
    pub effects: u64,
    /// 一覧。
    pub listing: String,
}

/// `roots` から辿れる値の印。
fn reach(block: &Block, roots: impl Iterator<Item = Value>) -> Vec<bool> {
    let mut seen = vec![false; block.nodes.len()];
    for root in roots {
        if let Some(slot) = seen.get_mut(root.index()) {
            *slot = true;
        }
    }
    for at in (0..block.nodes.len()).rev() {
        if !seen.get(at).copied().unwrap_or(false) {
            continue;
        }
        let operands: [Option<Value>; 3] = match block.nodes.get(at).copied() {
            Some(Node::Bin(_, a, b)) => [Some(a), Some(b), None],
            Some(Node::Un(_, a)) => [Some(a), None, None],
            Some(Node::Select(c, a, b)) => [Some(c), Some(a), Some(b)],
            Some(Node::Wide(_, hi, lo, divisor)) => [Some(hi), Some(lo), Some(divisor)],
            Some(Node::Const(_) | Node::Input(_) | Node::Load(_)) | None => [None; 3],
        };
        for operand in operands.into_iter().flatten() {
            if let Some(slot) = seen.get_mut(operand.index()) {
                *slot = true;
            }
        }
    }
    seen
}

/// 演算の値か (定数・入口の状態でない)。
const fn computed(node: Node) -> bool {
    match node {
        Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) => true,
        Node::Const(_) | Node::Input(_) => false,
    }
}

/// ブロック `block` の中身を数える。
///
/// # 契約
/// - 後: 本筋の演算・そのうち最後の EFLAGS だけが使う演算・途中の出口だけの演算・作用の数と一覧 @test(the_ssa_census_tells_flag_work_from_the_rest)
#[must_use]
pub fn ssa_census(block: &Block) -> SsaCensus {
    let last = block.steps.last();
    let effects = || block.effects.iter().flat_map(|effect| effect.operands());
    let main = reach(block, effects().chain(last.into_iter().flat_map(|step| state_uses(block, step).into_iter().flatten().map(|(value, _)| value))));
    let others = reach(block, effects().chain(last.into_iter().flat_map(|step| step.after.regs.into_iter().chain([step.after.eip]))));
    let exits = reach(block, block.steps.iter().flat_map(|step| state_uses(block, step).into_iter().flatten().map(|(value, _)| value)));
    let mut census = SsaCensus { effects: u64::clamped(block.effects.len()), ..SsaCensus::default() };
    for (at, node) in block.nodes.iter().enumerate() {
        let main = main.get(at).copied().unwrap_or(false);
        let flags_only = main && !others.get(at).copied().unwrap_or(false);
        let exit_only = !main && exits.get(at).copied().unwrap_or(false);
        if !(main || exit_only) {
            continue;
        }
        if computed(*node) {
            let count = if exit_only { &mut census.exits } else { &mut census.main };
            *count = count.saturating_add(1);
            if flags_only {
                census.flags = census.flags.saturating_add(1);
            }
        }
        let tag = match (exit_only, flags_only) {
            (true, _) => "exit ",
            (false, true) => "flags",
            (false, false) => "main ",
        };
        census.listing.push_str(&format!("{tag} v{at} = {}\n", node_text(*node)));
    }
    for (k, effect) in block.effects.iter().enumerate() {
        let text = match effect {
            Effect::Load { width, addr } => format!("effect {k}: load {width:?} [v{}]\n", addr.0),
            Effect::Store { width, addr, value } => format!("effect {k}: store {width:?} [v{}] = v{}\n", addr.0, value.0),
            Effect::Trap { when, trap } => format!("effect {k}: trap {trap:?} if v{}\n", when.0),
            Effect::LoadWide { addr, span } => format!("effect {k}: load {} bytes [v{}]\n", span.bytes(), addr.0),
            Effect::LoadLane { of, lane } => format!("effect {k}: lane {lane} of effect {}\n", of.0),
            Effect::StoreWide { addr, chunk } => {
                let lanes: Vec<String> = chunk.lanes().iter().map(|lane| format!("v{}", lane.0)).collect();
                format!("effect {k}: store {} bytes [v{}] = {}\n", chunk.span().bytes(), addr.0, lanes.join(" "))
            }
            Effect::XmmLoad { xmm, lane } => format!("effect {k}: xmm{xmm}.{lane}\n"),
            Effect::XmmStore { xmm, lane, value } => format!("effect {k}: xmm{xmm}.{lane} = v{}\n", value.0),
            Effect::Mxcsr => format!("effect {k}: mxcsr\n"),
            Effect::Float(float) => format!("effect {k}: {float:?}\n"),
            Effect::X87Wait => format!("effect {k}: x87 wait\n"),
            Effect::X87(step) => {
                let [low, high, top] = step.src;
                format!("effect {k}: x87 {:?} src v{} v{} v{} at v{} flags v{}\n", step.op, low.0, high.0, top.0, step.addr.0, step.flags.0)
            }
        };
        census.listing.push_str(&text);
    }
    for (index, step) in block.steps.iter().enumerate() {
        let state = step.after;
        let regs: Vec<String> = state.regs.iter().map(|value| format!("v{}", value.0)).collect();
        census.listing.push_str(&format!("step {index} (effects {}..{}): regs [{}] flags v{} eip v{}\n", step.first, step.end, regs.join(" "), state.flags.0, state.eip.0));
    }
    census.listing.push_str(&format!("stop {:?}, end {:#x}\n", block.stop, block.end));
    census
}

/// 値の式の文字列。
fn node_text(node: Node) -> String {
    match node {
        Node::Const(k) => format!("{k:#x}"),
        Node::Input(input) => match input {
            Input::Reg(reg) => format!("in {reg:?}"),
            Input::Flags => "in flags".to_owned(),
            Input::FsBase => "in fs".to_owned(),
            Input::GsBase => "in gs".to_owned(),
        },
        Node::Load(effect) => format!("load#{}", effect.0),
        Node::Bin(op, a, b) => format!("{op:?} v{} v{}", a.0, b.0),
        Node::Un(op, a) => format!("{op:?} v{}", a.0),
        Node::Select(c, a, b) => format!("select v{} ? v{} : v{}", c.0, a.0, b.0),
        Node::Wide(op, hi, lo, divisor) => format!("{op:?} v{}:v{} v{}", hi.0, lo.0, divisor.0),
    }
}
