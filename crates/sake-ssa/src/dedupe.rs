//! 重複ロードの削減と書き込みの転送: 前の読み出しと同じ番地・同じ幅の読み出しで、その間に書き込みが
//! 無ければ、前の読み出しの値を使い、読み出しの作用を除く。前の書き込みと同じ番地・同じ幅の読み出しは、
//! 書いた値をそのまま使い、読み出しの作用を除く (書き込みが成功していれば同じ番地の読み出しは失敗しない:
//! x86 の頁に書き込みだけできるものは無い)。
//!
//! 同じ番地・同じ幅の読み出しは、メモリの内容が変わらない限り同じ値を返し、前の読み出しが成功
//! していれば失敗しない (アクセスの成否は番地・幅・種類だけで決まる)。書き込みがあれば、それより前の
//! 読み出しは全て忘れ、記す書き込みも最新の一つだけにする: 仮想アドレスが重ならない書き込みでも、
//! 二つの頁が同じ実体の別名なら前の読み出しの値や前の書き込みの内容を変える (Backing は別名を許す。
//! kome のメモリの契約)。作用の数が変わるので、変換の前後は試験が、仮想の頁から実体の頁への対応を
//! 任意に置いたメモリの模型つきの問い ([`crate::smt::outcome`]) で確かめる。模型には、書き込みの成功は
//! 同じ番地・同じ幅の読み出しの成功を含意することを、アクセスごとに公理として置く。
//!
//! 不可分な命令 (LOCK) は他の CPU との順序を決めるバリアなので、その読み出しは除かず、その前の
//! 読み出しの値をその後で使い回さない。

use alloc::vec::Vec;

use sake_cpu::inst::Atomicity;

use sake_num::{Absent, OrAbsent as _};
use crate::ir::{Bin, Block, EffectId, Kind, Lanes, Node, Step, Value};
use crate::isa::{Action, Isa, Read, Word};

/// 重複した読み出しを除いたブロック。約束の成り立たないブロックは、そのまま返す。
///
/// # 契約
/// - 後: 前の読み出しと同じ番地・同じ幅の読み出しで、間に書き込みも不可分な命令も無いものを前の値で置き換え、その作用を除いたブロック (値の番号は変えない)。約束の成り立たないブロックはそのまま @test(deduplicated_loads_match_the_reference) @test(dedupe_loads_is_equivalent_on_stack_blocks) @test(deduplication_does_not_reuse_a_load_across_a_locked_instruction)
#[must_use]
pub fn dedupe_loads<M: Isa>(block: &Block<M>) -> Block<M> {
    dedupe_loads_changed(block).absent_with(Absent::Declined, || block.clone())
}

/// 読み出しを除いた場合だけ新しいブロックを返す。無変更、または約束の成り立たないブロックは
/// `None` を返す。呼び出し側が元のブロックを所有していれば、不要な複製を作らずに使い続けられる。
///
/// # 契約
/// - 拒む: 読み出しが二つ未満、約束の成り立たないブロック、除く読み出しが無いブロックは `None`
/// - 後: dedupe_loads と同じに読み出しを除いたブロックで、作用の数は元より少ない @test(lifted_blocks_and_their_rewrites_match_the_reference) @test(malformed_blocks_are_refused)
#[must_use]
pub fn dedupe_loads_changed<M: Isa>(block: &Block<M>) -> Option<Block<M>> {
    if (!possibly_repeated_read(&block.effects) && !possibly_forwarded(&block.effects)) || !block.well_formed() {
        return None;
    }
    // 読み出しの作用から、その値を一度だけ索引にする。検査済みなので同じ作用の値は二つない。
    let mut loaded = alloc::vec![None; block.effects.len()];
    for (at, node) in block.nodes.iter().enumerate() {
        if let Node::Load(k) = *node {
            *loaded.get_mut(k.index())? = Some(Value::at(at)?);
        }
    }
    let load_node = |k: usize| loaded.get(k).copied().flatten();
    let removal = removal(block, load_node)?;
    let (same, renumber) = (removal.same, removal.renumber);
    let mut effects = Vec::with_capacity(renumber.kept);
    for (k, effect) in block.effects.iter().enumerate() {
        if same.get(k).copied().flatten().is_some() {
            continue;
        }
        // 作用が指す前の作用 (欄の読み出しの広い読み出し) は除かないので必ず残る。
        effects.push(effect.renumber(|of| renumber.renumbered(of))?);
    }
    let mut steps = Vec::with_capacity(block.steps.len());
    for step in &block.steps {
        steps.push(Step { first: renumber.kept_before(step.first)?, end: renumber.kept_before(step.end)?, ..*step });
    }
    let mut nodes = Vec::with_capacity(block.nodes.len());
    for node in &block.nodes {
        nodes.push(match *node {
            Node::Load(k) => match same.get(k.index()).copied().flatten() {
                // 前の読み出しか書き込みの値と同じ: 自分との和 (OR) にする (値の番号を変えずに置き換える)。
                Some(Same::Load(j)) => {
                    let earlier = load_node(j)?;
                    match block.effects.get(k.index())?.kind() {
                        Kind::Word => Node::Bin(Bin::Or, earlier, earlier),
                        Kind::Vector => Node::Packed(M::Lanes::same(earlier)?),
                    }
                }
                Some(Same::Stored(value)) => match block.effects.get(k.index())?.kind() {
                    Kind::Word => Node::Bin(Bin::Or, value, value),
                    Kind::Vector => return None,
                },
                None => Node::Load(renumber.renumbered(k)?),
            },
            Node::Const(_) | Node::Input(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) | Node::Packed(_) => *node,
        });
    }
    Some(Block { start: block.start, end: block.end, nodes, effects, steps, stop: block.stop })
}

/// 作用列に重複しうる読み出しがあるか。検査前の軽い判定なので、LOCK は無視し、
/// 読み出しの番地と幅を 64 ビットの表に混ぜる。衝突は真になるが、同じ読み出しを逃さない。
/// 偽なら、元の検査後の走査でも除く読み出しはない。
fn possibly_repeated_read<E: Action>(effects: &[E]) -> bool {
    let mut seen = 0u64;
    for effect in effects {
        if let Some(read) = effect.read() {
            let mix = read.addr.0.wrapping_mul(0x9E37_79B9).wrapping_add(read.bytes.wrapping_mul(0x85EB_CA6B));
            let bit = 1u64 << ((mix >> 26) & 63);
            if seen & bit != 0 {
                return true;
            }
            seen |= bit;
        } else if effect.writes_memory() {
            seen = 0;
        }
    }
    false
}


/// 除く読み出しの値の置き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Same {
    /// 前の読み出しと同じ値 (その作用の番号)。
    Load(usize),
    /// 前の書き込みが書いた値 (広い書き込みの欄も)。広い読み出しそのものは値を返さないので、
    /// この値は欄の読み出しだけに着く (広い読み出しの欄は外から見えない)。
    Stored(Value),
}

/// 重複して除く読み出しと、残す作用の新しい番号。
pub(crate) struct Removal {
    /// 元の作用ごとに、同じ値を返す前の読み出しか書き込みの値 (この作用を除く)。
    pub(crate) same: Vec<Option<Same>>,
    /// 残す作用の新しい番号。
    pub(crate) renumber: Renumber,
}

/// 検査済みのブロックの、重複して除く読み出しを見つける。`load_node` は作用が返す値の番号。
///
/// # 契約
/// - 前: ブロックは整っている (well_formed) @caller
/// - 後: 除く読み出しがあればその対応と残す作用の番号。無ければ None @test(deduplicated_loads_match_the_reference)
pub(crate) fn removal<M: Isa>(block: &Block<M>, load_node: impl Fn(usize) -> Option<Value>) -> Option<Removal> {
    if !possibly_repeated_read(&block.effects) && !possibly_forwarded(&block.effects) {
        return None;
    }
    // 作用ごとに、同じ値を返す前の読み出しか書き込み (除く作用) か、残す作用か。
    let mut same: Vec<Option<Same>> = alloc::vec![None; block.effects.len()];
    // 広い読み出し (作用の番号) ごとに、転送する広い書き込みの欄の値。
    let mut wides: Vec<Option<[Value; 4]>> = alloc::vec![None; block.effects.len()];
    let mut known: Vec<(usize, Read)> = Vec::new();
    // 直前の書き込み (どの書き込みも、それより前の書き込みを別名で変えうるので、記すのは最新の一つ)。
    let mut stored: Option<crate::isa::Written> = None;
    let word = M::Word::BITS;
    // 検査済みの作用範囲は順に並び、重ならない。
    for step in &block.steps {
        let first = usize::try_from(step.first).ok()?;
        let effects = block.effects_of(step)?;
        if step.atomicity == Atomicity::Locked {
            // バリア (Arm64 の壁の命令のように、作用が無くても): 前の読み出しと書き込みを忘れ、この命令の読み出しも覚えない。
            known.clear();
            stored = None;
            continue;
        }
        for (offset, effect) in effects.iter().enumerate() {
            let k = first.saturating_add(offset);
            if let Some(read) = effect.read() {
                // 書き込みの転送は、幅が一語ちょうどで切り詰め・拡張の要らないときだけ (値がそのまま読める)。
                let forward = stored.filter(|written| written.addr == read.addr && written.bytes == read.bytes && written.bytes.saturating_mul(8) == word);
                if let Some(written) = forward {
                    if let Some(slot) = same.get_mut(k) {
                        *slot = Some(Same::Stored(written.lanes[0]));
                    }
                } else if let Some((earlier, _)) = known.iter().find(|(_, known)| *known == read) {
                    if let Some(slot) = same.get_mut(k) {
                        *slot = Some(Same::Load(*earlier));
                    }
                } else if load_node(k).is_some() {
                    known.push((k, read));
                }
            } else if let Some(crate::isa::Wide::Load { addr, bytes }) = effect.wide_read() {
                if let Some(written) = stored.filter(|written| written.addr == addr && written.bytes == bytes) {
                    // 広い読み出しは書き込みが成功していれば失敗しない (書き込める頁は読める) ので除き、
                    // 欄の読み出しは書いた欄で置き換える。読み出しは値を返さないので、置き方は欄の読み出しにだけ着く。
                    if let (Some(slot), Some(lanes)) = (same.get_mut(k), wides.get_mut(k)) {
                        *slot = Some(Same::Stored(written.lanes[0]));
                        *lanes = Some(written.lanes);
                    }
                }
            } else if let Some(crate::isa::Wide::Lane { of, lane }) = effect.wide_read() {
                let forwarded = wides.get(of.index()).copied().flatten().and_then(|lanes| lanes.get(usize::from(lane)).copied());
                if let (Some(value), Some(slot)) = (forwarded, same.get_mut(k)) {
                    *slot = Some(Same::Stored(value));
                }
            }
            if let Some(written) = effect.written() {
                // 別名の頁があれば、どの書き込みも前の読み出しの値を変えうる。記すのはこの書き込みだけ。
                known.clear();
                stored = Some(written);
            } else if effect.writes_memory() {
                known.clear();
                stored = None;
            }
        }
    }
    if same.iter().all(Option::is_none) {
        return None;
    }
    // 残す作用の新しい番号。
    let renumber = Renumber::keeping(&same)?;
    Some(Removal { same, renumber })
}

/// 作用列に転送しうる書き込みと読み出しがあるか。検査前の軽い判定なので、LOCK は無視し、
/// 書き込みが一つでもあれば読み出しとの対がありうるとする。偽なら転送はない。
fn possibly_forwarded<E: Action>(effects: &[E]) -> bool {
    let mut written = false;
    for effect in effects {
        if effect.written().is_some() {
            written = true;
        } else if written && (effect.read().is_some() || effect.wide_read().is_some()) {
            return true;
        }
    }
    false
}

/// 読み出しを除いた後の作用の新しい番号。新しい番号はここだけが作る。
pub(crate) struct Renumber {
    /// 元の作用ごとに、その直前までに残す作用の数と、この作用を残すか。
    slots: Vec<Rank>,
    /// 残す作用の数。
    pub(crate) kept: usize,
}

struct Rank {
    before: EffectId,
    kept: bool,
}

impl Renumber {
    /// 除く作用 (`same` が `Some`) を飛ばして、残す作用に前から番号を付け直す。番号が 32 ビットに収まらなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 新しい番号が 32 ビットに収まらなければ `None`
    /// - 後: 元の作用ごとに、残すなら前から数えた新しい番号、除くなら `None` @test(deduplicated_loads_match_the_reference)
    pub(crate) fn keeping<T>(same: &[Option<T>]) -> Option<Renumber> {
        let mut slots = Vec::with_capacity(same.len());
        let mut kept = 0usize;
        for removed in same {
            let keep = removed.is_none();
            slots.push(Rank { before: EffectId::at(kept)?, kept: keep });
            if keep {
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
    pub(crate) fn renumbered(&self, old: EffectId) -> Option<EffectId> {
        let rank = self.slots.get(old.index())?;
        rank.kept.then_some(rank.before)
    }

    /// 元の位置 `end` より前に残す作用の数 (命令の作用の範囲の付け直し)。列の長さを越える位置や 32 ビットに収まらない数は `None`。
    ///
    /// # 契約
    /// - 拒む: 列の長さを越える位置なら `None`
    /// - 後: 元の位置 `end` より前に残す作用の数 @test(deduplicated_loads_match_the_reference) @test(every_small_removal_mask_has_the_same_ranks_as_a_prefix_scan)
    pub(crate) fn kept_before(&self, end: u32) -> Option<u32> {
        let at = EffectId(end).index();
        if at == self.slots.len() {
            u32::try_from(self.kept).ok()
        } else {
            self.slots.get(at).map(|rank| rank.before.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 64 個の欄の衝突、異なる幅・番地、書き込みで忘れる境界。
    #[test]
    fn preflight_only_skips_impossible_repeats() {
        use crate::ir::Effect;
        use sake_cpu::Width;
        let load = |addr| Effect::Load { addr: Value(addr), width: Width::W32 };
        let store = Effect::Store { addr: Value(1), value: Value(0), width: Width::W32 };
        let narrow = Effect::Load { addr: Value(0), width: Width::W8 };
        assert!(!possibly_repeated_read(&[load(0), narrow]));
        assert!(possibly_repeated_read(&[load(0), narrow, load(0)]));
        assert!(!possibly_repeated_read(&[load(0), store, load(0)]));
        assert!(possibly_repeated_read(&[load(0), store, load(0), load(0)]));
        assert!(!possibly_repeated_read(&[load(0), load(1)]));
        assert!(!possibly_repeated_read(&[load(0), load(1), load(2)]));
        // 65 個の異なる番地は必ず衝突する。衝突は詳しい検査を呼ぶだけで、読み出しの除去を決めない。
        let many: Vec<_> = (0..65).map(load).collect();
        assert!(possibly_repeated_read(&many));
        for n in 0..64 {
            let mut effects: Vec<_> = (0..n).map(load).collect();
            assert!(!possibly_repeated_read(&[load(n), store, load(n)]));
            effects.extend([load(n), load(n)]);
            assert!(possibly_repeated_read(&effects));
        }
    }

    /// 小さい除去の全組合せを、従来の先頭から数える方法と照合する。
    #[test]
    fn every_small_removal_mask_has_the_same_ranks_as_a_prefix_scan() {
        for len in 0..=8u32 {
            for mask in 0u16..1u16.checked_shl(len).unwrap() {
                let same: Vec<_> = (0..len).map(|at| ((mask.checked_shr(at).unwrap()) & 1 != 0).then_some(0)).collect();
                let ranks = Renumber::keeping(&same).unwrap();
                let mut kept = 0;
                for (at, removed) in same.iter().enumerate() {
                    let old = EffectId::at(at).unwrap();
                    assert_eq!(ranks.kept_before(old.0), Some(kept));
                    assert_eq!(ranks.renumbered(old), removed.is_none().then_some(EffectId(kept)));
                    kept = kept.checked_add(u32::from(removed.is_none())).unwrap();
                }
                assert_eq!(ranks.kept_before(len), Some(kept));
                assert_eq!(ranks.kept, usize::try_from(kept).unwrap());
                assert_eq!(ranks.kept_before(u32::MAX), None);
                assert_eq!(ranks.renumbered(EffectId(u32::MAX)), None);
            }
        }
    }
}
