//! 重複ロードの削減: 前の読み出しと同じ番地・同じ幅の読み出しで、その間に書き込みが無ければ、前の
//! 読み出しの値を使い、読み出しの作用を除く。
//!
//! 同じ番地・同じ幅の読み出しは、メモリの内容が変わらない限り同じ値を返し、前の読み出しが成功
//! していれば失敗しない (アクセスの成否は番地・幅・種類だけで決まる)。書き込みがあれば、それより前の
//! 読み出しは全て忘れる: 仮想アドレスが重ならない書き込みでも、二つの頁が同じ実体の別名なら前の
//! 読み出しの値を変える (Backing は別名を許す。kome のメモリの契約)。作用の数が変わるので、変換の前後は
//! 試験が、仮想の頁から実体の頁への対応を任意に置いたメモリの模型つきの問い ([`crate::smt::outcome`])
//! で確かめる。
//!
//! 不可分な命令 (LOCK) は他の CPU との順序を決めるバリアなので、その読み出しは除かず、その前の
//! 読み出しの値をその後で使い回さない。

use alloc::vec::Vec;

use sake_cpu::inst::Atomicity;

use crate::ir::{Bin, Block, Effect, Node, Step, Value};

/// 重複した読み出しを除いたブロック。約束の成り立たないブロックは、そのまま返す。
///
/// # 契約
/// - 後: 前の読み出しと同じ番地・同じ幅の読み出しで、間に書き込みも不可分な命令も無いものを前の値で置き換え、その作用を除いたブロック (値の番号は変えない)。約束の成り立たないブロックはそのまま @test(deduplicated_loads_match_the_reference) @test(dedupe_loads_is_equivalent_on_stack_blocks) @test(deduplication_does_not_reuse_a_load_across_a_locked_instruction)
#[must_use]
pub fn dedupe_loads(block: &Block) -> Block {
    dedupe_loads_changed(block).unwrap_or_else(|| block.clone())
}

/// 読み出しを除いた場合だけ新しいブロックを返す。無変更、または約束の成り立たないブロックは
/// `None` を返す。呼び出し側が元のブロックを所有していれば、不要な複製を作らずに使い続けられる。
///
/// # 契約
/// - 拒む: 読み出しが二つ未満、約束の成り立たないブロック、除く読み出しが無いブロックは `None`
/// - 後: dedupe_loads と同じに読み出しを除いたブロックで、作用の数は元より少ない @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(malformed_blocks_are_refused)
#[must_use]
pub fn dedupe_loads_changed(block: &Block) -> Option<Block> {
    if block.effects.iter().filter(|effect| matches!(effect, Effect::Load { .. })).take(2).count() < 2 || !block.well_formed() {
        return None;
    }
    // 読み出しの作用 k の値の位置。
    let load_node = |k: usize| block.nodes.iter().position(|node| *node == Node::Load(u32::try_from(k).unwrap_or(u32::MAX)));
    // 作用ごとに、同じ値を返す前の読み出し (除く作用) か、残す作用か。
    let mut same: Vec<Option<usize>> = alloc::vec![None; block.effects.len()];
    let mut known: Vec<(usize, Value, u32)> = Vec::new();
    // 検査済みの作用範囲は順に並び、重ならない。空の LOCK には作用が無い。
    for step in &block.steps {
        let first = usize::try_from(step.first).ok()?;
        let end = usize::try_from(step.end).ok()?;
        let effects = block.effects.get(first..end)?;
        if step.atomicity == Atomicity::Locked {
            // バリア: 前の読み出しを忘れ、この命令の読み出しも覚えない。
            if !effects.is_empty() {
                known.clear();
            }
            continue;
        }
        for (offset, effect) in effects.iter().enumerate() {
            let k = first.saturating_add(offset);
            match *effect {
                Effect::Load { width, addr } => {
                    let found = known.iter().find(|(_, at, w)| *at == addr && *w == width.bytes()).map(|(j, _, _)| *j);
                    match found {
                        Some(j) => {
                            if let Some(slot) = same.get_mut(k) {
                                *slot = Some(j);
                            }
                        }
                        None => {
                            if load_node(k).is_some() {
                                known.push((k, addr, width.bytes()));
                            }
                        }
                    }
                }
                // 別名の頁があれば、どの書き込みも前の読み出しの値を変えうる (x87 の命令の書き込みも)。
                Effect::Store { .. } | Effect::StoreWide { .. } => known.clear(),
                Effect::X87(step) if step.writes() => known.clear(),
                // 例外と XMM の作用と書かない x87 の作用はメモリを変えない。
                // 広い読み出しは除かない (欄の読み出しが続く)。
                Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Float(_) | Effect::X87Wait | Effect::X87(_) => {}
            }
        }
    }
    if same.iter().all(Option::is_none) {
        return None;
    }
    // 残す作用の新しい番号。
    let mut renumber: Vec<Option<u32>> = Vec::with_capacity(block.effects.len());
    let mut effects = Vec::new();
    for (k, effect) in block.effects.iter().enumerate() {
        if same.get(k).copied().flatten().is_some() {
            renumber.push(None);
        } else {
            renumber.push(u32::try_from(effects.len()).ok());
            // 欄の読み出しは、番号を付け直した広い読み出しを指す。
            effects.push(match *effect {
                Effect::LoadLane { of, lane } => Effect::LoadLane { of: renumber.get(usize::try_from(of).unwrap_or(usize::MAX)).copied().flatten().unwrap_or(u32::MAX), lane },
                other @ (Effect::Load { .. } | Effect::Store { .. } | Effect::Trap { .. } | Effect::LoadWide { .. } | Effect::StoreWide { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Float(_) | Effect::X87Wait | Effect::X87(_)) => other,
            });
        }
    }
    let steps = block
        .steps
        .iter()
        .map(|step| {
            let kept = |end: u32| -> u32 {
                let end = usize::try_from(end).unwrap_or(usize::MAX);
                let count = renumber.iter().take(end).filter(|slot| slot.is_some()).count();
                u32::try_from(count).unwrap_or(u32::MAX)
            };
            Step { first: kept(step.first), end: kept(step.end), ..*step }
        })
        .collect();
    let nodes = block
        .nodes
        .iter()
        .map(|node| match *node {
            Node::Load(k) => {
                let at = usize::try_from(k).unwrap_or(usize::MAX);
                match same.get(at).copied().flatten() {
                    // 前の読み出しの値と同じ: 0 を足した値にする (値の番号を変えずに置き換える)。
                    Some(j) => match load_node(j) {
                        Some(earlier) => Node::Bin(Bin::Or, Value(u32::try_from(earlier).unwrap_or(u32::MAX)), Value(u32::try_from(earlier).unwrap_or(u32::MAX))),
                        None => *node,
                    },
                    None => Node::Load(renumber.get(at).copied().flatten().unwrap_or(u32::MAX)),
                }
            }
            Node::Const(_) | Node::Input(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) => *node,
        })
        .collect();
    Some(Block { start: block.start, end: block.end, nodes, effects, steps, stop: block.stop })
}
