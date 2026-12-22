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

use crate::ir::{Bin, Block, Effect, EffectId, Node, Step, Value};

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
    let load_node = |k: usize| EffectId::at(k).and_then(|k| block.nodes.iter().position(|node| *node == Node::Load(k)));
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
                // 別名の頁があれば、どの書き込みも前の読み出しの値を変えうる (x87 と MMX の命令の書き込みも)。
                Effect::Store { .. } | Effect::StoreWide { .. } => known.clear(),
                Effect::X87(step) if step.writes() => known.clear(),
                Effect::Mmx(step) if step.writes() => known.clear(),
                // 例外と XMM の作用と書かない x87・MMX の作用はメモリを変えない。
                // 広い読み出しは除かない (欄の読み出しが続く)。
                Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Float(_) | Effect::X87Wait | Effect::X87(_) | Effect::Mmx(_) => {}
            }
        }
    }
    if same.iter().all(Option::is_none) {
        return None;
    }
    // 残す作用の新しい番号。
    let renumber = Renumber::keeping(&same)?;
    let mut effects = Vec::with_capacity(renumber.kept);
    for (k, effect) in block.effects.iter().enumerate() {
        if same.get(k).copied().flatten().is_some() {
            continue;
        }
        // 欄の読み出しは、番号を付け直した広い読み出しを指す (広い読み出しは除かないので必ず残る)。
        effects.push(match *effect {
            Effect::LoadLane { of, lane } => Effect::LoadLane { of: renumber.renumbered(of)?, lane },
            other @ (Effect::Load { .. } | Effect::Store { .. } | Effect::Trap { .. } | Effect::LoadWide { .. } | Effect::StoreWide { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Float(_) | Effect::X87Wait | Effect::X87(_) | Effect::Mmx(_)) => other,
        });
    }
    let mut steps = Vec::with_capacity(block.steps.len());
    for step in &block.steps {
        steps.push(Step { first: renumber.kept_before(step.first)?, end: renumber.kept_before(step.end)?, ..*step });
    }
    let mut nodes = Vec::with_capacity(block.nodes.len());
    for node in &block.nodes {
        nodes.push(match *node {
            Node::Load(k) => match same.get(k.index()).copied().flatten() {
                // 前の読み出しの値と同じ: 0 を足した値にする (値の番号を変えずに置き換える)。
                Some(j) => {
                    let earlier = Value::at(load_node(j)?)?;
                    Node::Bin(Bin::Or, earlier, earlier)
                }
                None => Node::Load(renumber.renumbered(k)?),
            },
            Node::Const(_) | Node::Input(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) => *node,
        });
    }
    Some(Block { start: block.start, end: block.end, nodes, effects, steps, stop: block.stop })
}

/// 読み出しを除いた後の作用の新しい番号。新しい番号はここだけが作る。
struct Renumber {
    /// 元の作用ごとの新しい番号 (除いた作用は `None`)。
    slots: Vec<Option<EffectId>>,
    /// 残す作用の数。
    kept: usize,
}

impl Renumber {
    /// 除く作用 (`same` が `Some`) を飛ばして、残す作用に前から番号を付け直す。番号が 32 ビットに収まらなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 新しい番号が 32 ビットに収まらなければ `None`
    /// - 後: 元の作用ごとに、残すなら前から数えた新しい番号、除くなら `None` @test(deduplicated_loads_match_the_reference)
    ///
    /// 篩型で絞らない: 列はどの長さでも
    #[flux_rs::spec(fn(&[Option<usize>]) -> Option<Renumber>)]
    fn keeping(same: &[Option<usize>]) -> Option<Renumber> {
        let mut slots = Vec::with_capacity(same.len());
        let mut kept = 0usize;
        for removed in same {
            if removed.is_some() {
                slots.push(None);
            } else {
                slots.push(Some(EffectId::at(kept)?));
                kept = kept.checked_add(1)?;
            }
        }
        Some(Renumber { slots, kept })
    }

    /// 元の作用 `old` の新しい番号。除いた作用か列の外なら `None` (呼ぶ側はブロックを変えない)。
    ///
    /// # 契約
    /// - 拒む: 除いた作用か列の外なら `None`
    /// - 後: 元の作用 `old` の新しい番号 @test(deduplicated_loads_match_the_reference)
    ///
    /// 篩型で絞らない: 番号はどの値でも (列の外は拒む)
    #[flux_rs::spec(fn(&Renumber, EffectId) -> Option<EffectId>)]
    fn renumbered(&self, old: EffectId) -> Option<EffectId> {
        self.slots.get(old.index()).copied().flatten()
    }

    /// 元の位置 `end` より前に残す作用の数 (命令の作用の範囲の付け直し)。列の長さを越える位置や 32 ビットに収まらない数は `None`。
    ///
    /// # 契約
    /// - 拒む: 列の長さを越える位置なら `None`
    /// - 後: 元の位置 `end` より前に残す作用の数 @test(deduplicated_loads_match_the_reference)
    ///
    /// 篩型で絞らない: 位置はどの値でも (列の外は拒む)
    #[flux_rs::spec(fn(&Renumber, u32) -> Option<u32>)]
    fn kept_before(&self, end: u32) -> Option<u32> {
        let before = self.slots.get(..EffectId(end).index())?;
        u32::try_from(before.iter().filter(|slot| slot.is_some()).count()).ok()
    }
}
