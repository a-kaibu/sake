//! ブロックの外形: 持ち上げずに、命令を読んで解読するだけで分かること。どのブロックを一つの Wasm の関数にまとめるかを、
//! 持ち上げる前に決めるのに使う。

use sake_cpu::exec::{BlockLimit, Bus, Gate, fetch_decode};
use sake_cpu::inst::{Op, Target};

use super::{Extent, Reach, walk};
use crate::ir::Stop;

/// ブロックの外形。持ち上げ ([`super::lift`] と、CPU ごとの `lift`) の作るブロックと同じ区切り。`A` は番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outline<A = u32> {
    /// 最初の命令のアドレス。
    pub start: A,
    /// 最後の命令の次のアドレス。
    pub end: A,
    /// 命令の数。
    pub insts: usize,
    /// 最後の命令のバイトだけで決まる次のアドレス (条件つきの分岐なら二つ。間接の分岐と復帰なら無い)。
    pub targets: [Option<A>; 2],
}

/// 条件つきの分岐の行き先。
///
/// # 契約
/// - 後: 飛び先 `target` と、違えば次の番地 `next` @test(an_outline_agrees_with_the_lifted_block)
pub(crate) fn fork<A: Copy + Eq>(target: A, next: A) -> [Option<A>; 2] {
    [Some(target), (target != next).then_some(next)]
}

/// `start` から命令を順に `take` へ渡して作る外形。`take` は番地の命令の次の番地と、そこで終わる命令ならその行き先を返す。
///
/// # 契約
/// - 後: 区切りは [`walk`] と同じ。行き先は、終わる命令ならその行き先、命令があって途中で終わったなら終わりの番地 @test(an_outline_agrees_with_the_lifted_block) @test(a_wide_outline_agrees_with_the_lifted_block)
///
/// 篩型で絞らない: 番地は巡回し、どの値でもよい
#[flux_rs::spec(fn<A, F>(A, Option<Gate<A>>, BlockLimit, F) -> Outline<A>)]
pub(crate) fn outlined<A: Copy + Ord, F: FnMut(A) -> Result<(A, Option<[Option<A>; 2]>), Stop>>(start: A, gate: Option<Gate<A>>, limit: BlockLimit, mut take: F) -> Outline<A> {
    let mut insts = 0usize;
    let mut branch = None;
    let (end, _) = walk(start, gate, limit, |at| {
        let (next, targets) = take(at)?;
        insts = insts.saturating_add(1);
        branch = targets;
        Ok((next, targets.is_some()))
    });
    Outline { start, end, insts, targets: branch.unwrap_or([(insts > 0).then_some(end), None]) }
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
    let mut extent = Extent::default();
    outlined(start, gate, limit, |eip| {
        let inst = fetch_decode(bus, eip).map_err(|_| Stop::Undecodable)?;
        let next = eip.wrapping_add(u32::from(inst.len));
        let targets = match extent.take(inst.op) {
            Reach::Inside => None,
            Reach::Last => Some(match inst.op {
                Op::Jmp { target: Target::Direct(to) } | Op::Call { target: Target::Direct(to) } => [Some(to), None],
                Op::Jcc { target, .. } | Op::Loop { target, .. } => fork(target, next),
                _ => [None; 2],
            }),
            Reach::Before(stop) => return Err(stop),
        };
        Ok((next, targets))
    })
}
