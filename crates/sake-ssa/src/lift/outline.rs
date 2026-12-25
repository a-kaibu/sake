//! ブロックの外形: 持ち上げずに、命令を読んで解読するだけで分かること。どのブロックを一つの Wasm の関数にまとめるかを、
//! 持ち上げる前に決めるのに使う。

use sake_cpu::exec::{BlockLimit, Bus, Gate, fetch_decode};
use sake_cpu::inst::{Op, Target};

use super::{Extent, Reach, walk};
use crate::ir::Stop;

/// ブロックの外形。[`super::lift`] の作るブロックと同じ区切り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outline {
    /// 最初の命令のアドレス。
    pub start: u32,
    /// 最後の命令の次のアドレス。
    pub end: u32,
    /// 命令の数。
    pub insts: usize,
    /// 最後の命令のバイトだけで決まる次のアドレス (条件つきの分岐なら二つ。間接の分岐と復帰なら無い)。
    pub targets: [Option<u32>; 2],
}

/// 直接 call の継続番地と ret を、実際の分岐先とは別に記録する外形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// 直接 call。復帰番地は命令の次の番地であるが、ret の結果を仮定しない。
    Call,
    /// スタックから実際の復帰先を読む ret (pop 即値を含む)。
    Return,
    /// 他の命令。
    Other,
}

/// 外形と最後の命令の制御種別。`outline.targets` は従来通り実際の分岐先だけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlledOutline {
    /// ブロックの外形。
    pub outline: Outline,
    /// 最後の命令の制御種別。
    pub control: Control,
}

/// `start` からのブロックの外形。引数は [`super::lift`] と同じ。
///
/// # 契約
/// - 後: 同じ引数の lift のブロックと、先頭・終わり・命令の数が等しく、targets はその最後の EIP が取りうるアドレスの全て (間接の分岐と復帰なら空) @test(an_outline_agrees_with_the_lifted_block)
/// - 変える: bus
///
/// 篩型で絞らない: 番地は 32 ビットで巡回し、どの値からでも読み始める
#[flux_rs::spec(fn<B>(&mut B, u32, Option<Gate>, BlockLimit) -> Outline)]
pub fn outline<B: Bus>(bus: &mut B, start: u32, gate: Option<Gate>, limit: BlockLimit) -> Outline {
    outline_control(bus, start, gate, limit).outline
}

/// 外形と最後の命令の制御種別を同じ解読で求める。call の復帰番地は targets に足さない。
///
/// # 契約
/// - 後: outline は従来の外形と同じ。Control::Call は直接 call、Return は実際の ret のときだけ @test(an_outline_agrees_with_the_lifted_block) @test(a_resume_is_not_a_static_call_target)
/// - 変える: bus
#[flux_rs::spec(fn<B>(&mut B, u32, Option<Gate>, BlockLimit) -> ControlledOutline)]
pub fn outline_control<B: Bus>(bus: &mut B, start: u32, gate: Option<Gate>, limit: BlockLimit) -> ControlledOutline {
    let mut extent = Extent::default();
    let mut insts = 0usize;
    let mut branch = None;
    let (end, _) = walk(start, gate, limit, |eip| {
        let inst = fetch_decode(bus, eip).map_err(|_| Stop::Undecodable)?;
        let last = match extent.take(inst.op) {
            Reach::Inside => false,
            Reach::Last => true,
            Reach::Before(stop) => return Err(stop),
        };
        insts = insts.saturating_add(1);
        branch = last.then_some(inst.op);
        Ok((eip.wrapping_add(u32::from(inst.len)), last))
    });
    let targets = match branch {
        None => [(insts > 0).then_some(end), None],
        Some(Op::Jmp { target: Target::Direct(to) } | Op::Call { target: Target::Direct(to) }) => [Some(to), None],
        Some(Op::Jcc { target, .. } | Op::Loop { target, .. }) => [Some(target), (target != end).then_some(end)],
        Some(_) => [None; 2],
    };
    let control = if matches!(branch, Some(Op::Call { target: Target::Direct(_) })) {
        Control::Call
    } else if matches!(branch, Some(Op::Ret { .. })) {
        Control::Return
    } else {
        Control::Other
    };
    ControlledOutline { outline: Outline { start, end, insts, targets }, control }
}
