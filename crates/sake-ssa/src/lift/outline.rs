//! ブロックの外形: 持ち上げずに、命令を読んで解読するだけで分かること。どのブロックを一つの Wasm の関数にまとめるかを、
//! 持ち上げる前に決めるのに使う。形と区切りは CPU によらず、命令の読み方だけを CPU ごとの `outline` が渡す。

use sake_cpu::exec::{BlockLimit, Bus, Gate, fetch_decode};
use sake_cpu::inst::{Op, Target};

use sake_num::{Absent, OrAbsent as _};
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
    /// 終わり方。
    pub ending: Ending<A>,
}

/// ブロックの終わり方のうち、命令のバイトだけで決まること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending<A> {
    /// 分岐でない命令で終わり、命令があれば次の番地へ続く。
    Through,
    /// いつも同じ番地へ移る。
    Jump(A),
    /// 番地へ移るか、次の番地へ続く。
    Fork(A),
    /// 番地を呼び出す。戻り先は次の番地だが、戻るとは限らない。
    Call(A),
    /// 呼び出した所へ戻る。
    Return,
    /// 他の、実行するまで行き先の決まらない分岐。
    Elsewhere,
}

impl<A: Copy + Eq> Outline<A> {
    /// 命令のバイトだけで決まる次の番地 (呼び出しの戻り先は含まない)。
    pub fn targets(self) -> impl Iterator<Item = A> {
        let both = match self.ending {
            Ending::Through => [(self.insts > 0).then_some(self.end), None],
            Ending::Jump(to) | Ending::Call(to) => [Some(to), None],
            Ending::Fork(to) => [Some(to), (to != self.end).then_some(self.end)],
            Ending::Return | Ending::Elsewhere => [None; 2],
        };
        both.into_iter().flatten()
    }
}

/// `start` から命令を順に `take` へ渡して作る外形。`take` は命令の次の番地と、そこで終わる命令ならその終わり方を返す。
pub(crate) fn outlined<A: Copy + Ord, F: FnMut(A) -> Result<(A, Option<Ending<A>>), Stop>>(start: A, gate: Option<Gate<A>>, limit: BlockLimit, mut take: F) -> Outline<A> {
    let mut insts = 0usize;
    let mut ending = Ending::Through;
    let (end, _) = walk(start, gate, limit, |at| {
        let (next, last) = take(at)?;
        insts = insts.saturating_add(1);
        ending = last.absent(Absent::Omitted, Ending::Through);
        Ok((next, last.is_some()))
    });
    Outline { start, end, insts, ending }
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
        let ending = match (extent.take(inst.op), inst.op) {
            (Reach::Before(stop), _) => return Err(stop),
            (Reach::Inside, _) => None,
            (Reach::Last, Op::Jmp { target: Target::Direct(to) }) => Some(Ending::Jump(to)),
            (Reach::Last, Op::Call { target: Target::Direct(to) }) => Some(Ending::Call(to)),
            (Reach::Last, Op::Jcc { target, .. } | Op::Loop { target, .. }) => Some(Ending::Fork(target)),
            (Reach::Last, Op::Ret { .. }) => Some(Ending::Return),
            (Reach::Last, _) => Some(Ending::Elsewhere),
        };
        Ok((eip.wrapping_add(u32::from(inst.len)), ending))
    })
}
