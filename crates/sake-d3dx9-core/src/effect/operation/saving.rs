//! 状態を保存する Begin が持つ状態のブロック (guest/d3dxfxsave.golden)。
//!
//! ブロックは頂点シェーダー、画素シェーダー、頂点のサンプラー、画素のサンプラー、残りの五つ。Begin は現在の値を覚え、End は
//! 戻す。覚える範囲は初めはパスの状態が書くものだけで、BeginPass でシェーダーがその外の定数やサンプラーを書くときに、
//! ブロックを作り直して広げる。定数は 0 番から書いた所まで。

use sake_ordered::BTreeMap;
use sake_save::Save;

use super::script::Item;
use crate::effect::apply::calls::Call;

mod coverage;

pub use coverage::Coverage;

/// D3DXFX_DONOTSAVESTATE。
const DO_NOT_SAVE_STATE: u32 = 1;
/// D3DXFX_DONOTSAVESHADERSTATE。
const DO_NOT_SAVE_SHADERS: u32 = 2;
/// D3DXFX_DONOTSAVESAMPLERSTATE。
const DO_NOT_SAVE_SAMPLERS: u32 = 4;
/// ブロックの持つ値の組。並びは Begin が覚える順。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Group {
    /// 頂点シェーダーとその定数。
    Vertex,
    /// 画素シェーダーとその定数。
    Pixel,
    /// 頂点のサンプラー。
    VertexSamplers,
    /// 画素のサンプラー。
    PixelSamplers,
    /// 他の全て。
    Rest,
    /// テクニックを確かめる前の、シェーダーと頂点の宣言。[`Saving`] は扱わない。
    Probe,
}

/// ブロックを持つ場所。作り直す間だけ、古いものと途中のものを持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Role {
    /// 使っているもの。
    Kept,
    /// 作り直す前のもの。
    Old,
    /// 作り直す間の一時のもの。
    Scratch,
}

/// ブロックの場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct Slot {
    /// テクニックの番号。
    pub technique: u32,
    /// 値の組。
    pub group: Group,
    /// 役目。
    pub role: Role,
}

/// ブロックの方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Action {
    /// Capture。
    Capture,
    /// Apply。
    Apply,
    /// Release。
    Release,
}

/// Begin のフラグ `flags` で、組 `group` のブロックを作るか。
const fn made(flags: u32, group: Group) -> bool {
    let shaders = flags & DO_NOT_SAVE_SHADERS == 0;
    flags & DO_NOT_SAVE_STATE == 0 && (shaders || !matches!(group, Group::Vertex | Group::Pixel))
}

/// Begin のフラグ `flags` で、組 `group` を覚えて戻すか。
const fn saved(flags: u32, group: Group) -> bool {
    let samplers = flags & DO_NOT_SAVE_SAMPLERS == 0;
    made(flags, group) && (samplers || !matches!(group, Group::VertexSamplers | Group::PixelSamplers))
}

/// 一つの効果のブロックの呼び出しを並べる道具。
#[derive(Clone, Copy)]
pub struct Saving<'a> {
    /// テクニックの番号。
    pub technique: u32,
    /// Begin のフラグ。
    pub flags: u32,
    /// 覚える範囲。
    pub coverage: &'a Coverage,
    /// 残りの組の中身。
    pub rest: &'a [Call],
}

impl Saving<'_> {
    const fn slot(&self, group: Group, role: Role) -> Slot {
        Slot { technique: self.technique, group, role }
    }

    fn record(&self, group: Group, role: Role, items: &mut Vec<Item>) {
        items.push(Item::BeginRecord);
        items.extend(self.coverage.record(group, self.rest).into_iter().map(Item::Apply));
        items.push(Item::EndRecord(self.slot(group, role)));
    }

    /// 無いシェーダーとサンプラーのブロックを作る。二つ作って両方で覚え、初めのものを適用して返し、後のものを使う。
    fn keep_paired(&self, blocks: &BTreeMap<Slot, u32>, groups: &[Group], items: &mut Vec<Item>) {
        for &group in groups {
            if made(self.flags, group) && !blocks.contains_key(&self.slot(group, Role::Kept)) {
                self.record(group, Role::Scratch, items);
                self.record(group, Role::Kept, items);
                let at = |role, action| Item::Block(self.slot(group, role), action);
                items.extend([at(Role::Scratch, Action::Capture), at(Role::Kept, Action::Capture), at(Role::Scratch, Action::Apply), at(Role::Scratch, Action::Release)]);
            }
        }
    }

    /// 無い残りの組のブロックを作る。記録の中で、組 `grown` を範囲 `wider` に広げる。広げる呼び出しがあれば `true`。
    fn keep_rest(&self, blocks: &BTreeMap<Slot, u32>, (wider, grown): (&Coverage, &[Group]), items: &mut Vec<Item>) -> bool {
        if !made(self.flags, Group::Rest) || blocks.contains_key(&self.slot(Group::Rest, Role::Kept)) {
            return false;
        }
        let mut record = Vec::new();
        self.record(Group::Rest, Role::Kept, &mut record);
        let mut growth = Saving { coverage: wider, ..*self }.grow(grown);
        let nested = if let Some(first) = growth.first_mut() {
            *first = Item::Nest;
            growth.push(Item::Nested);
            true
        } else {
            false
        };
        record.splice(1..1, growth);
        items.append(&mut record);
        nested
    }

    fn each(&self, groups: &[Group], action: Action, items: &mut Vec<Item>) {
        for &group in groups {
            if saved(self.flags, group) {
                items.push(Item::Block(self.slot(group, Role::Kept), action));
            }
        }
    }

    /// 無いシェーダーとサンプラーの組を作る呼び出し (呼ぶ順)。Begin の中の BeginPass は、OnLostDevice が返した組を作り直し、
    /// 残りの組は次の Begin まで作らない (guest/d3dxfxlost.golden)。
    ///
    /// @test(effect::operation::saving::tests::begin_captures_and_end_applies_in_the_measured_order)
    #[must_use]
    pub fn keep(&self, blocks: &BTreeMap<Slot, u32>) -> Vec<Item> {
        let mut items = Vec::new();
        self.keep_paired(blocks, &[Group::Vertex, Group::VertexSamplers, Group::Pixel, Group::PixelSamplers], &mut items);
        items
    }

    /// Begin の呼び出し (呼ぶ順) と、記録の中で組を広げるか。`wider` は全てのパスの書く所までの範囲と、広がる組。
    ///
    /// @test(effect::operation::saving::tests::begin_captures_and_end_applies_in_the_measured_order)
    #[must_use]
    pub fn begin(&self, blocks: &BTreeMap<Slot, u32>, wider: (&Coverage, &[Group])) -> (Vec<Item>, bool) {
        let mut items = self.keep(blocks);
        self.each(&[Group::Vertex, Group::Pixel, Group::VertexSamplers, Group::PixelSamplers], Action::Capture, &mut items);
        let nested = self.keep_rest(blocks, wider, &mut items);
        self.each(&[Group::Rest], Action::Capture, &mut items);
        (items, nested)
    }

    /// End の呼び出し (呼ぶ順)。OnLostDevice が返して無くなったブロックは戻さない。
    ///
    /// @test(effect::operation::saving::tests::begin_captures_and_end_applies_in_the_measured_order)
    #[must_use]
    pub fn end(&self, blocks: &BTreeMap<Slot, u32>) -> Vec<Item> {
        let mut items = Vec::new();
        self.each(&[Group::Rest, Group::PixelSamplers, Group::VertexSamplers, Group::Pixel, Group::Vertex], Action::Apply, &mut items);
        items.retain(|item| matches!(item, Item::Block(slot, _) if blocks.contains_key(slot)));
        items
    }

    /// 範囲の広がった組 `grown` のブロックを作り直す呼び出し (呼ぶ順)。新しいブロックは、古い範囲は Begin の時の値を、
    /// 広がった範囲は今の値を持つ。
    ///
    /// @test(effect::operation::saving::tests::a_grown_block_keeps_the_old_values)
    #[must_use]
    pub fn grow(&self, grown: &[Group]) -> Vec<Item> {
        let mut items = Vec::new();
        for &group in grown {
            if !made(self.flags, group) {
                continue;
            }
            self.record(group, Role::Scratch, &mut items);
            items.push(Item::Retire(self.slot(group, Role::Kept)));
            self.record(group, Role::Kept, &mut items);
            let at = |role, action| Item::Block(self.slot(group, role), action);
            items.extend([
                at(Role::Scratch, Action::Capture),
                at(Role::Old, Action::Apply),
                at(Role::Kept, Action::Capture),
                at(Role::Scratch, Action::Apply),
                at(Role::Old, Action::Release),
                at(Role::Scratch, Action::Release),
            ]);
        }
        items
    }
}

/// 持っている全てのブロックを返す呼び出し。
pub struct Dropped {
    /// 状態のブロック。技法ごとに、残りの組、頂点、頂点のサンプラー、画素、画素のサンプラーの順。
    pub state: Vec<Item>,
    /// テクニックを確かめる前のブロック。装置を失う時は初めに、効果を忘れる時はテクスチャと宣言の後に返す。
    pub probe: Vec<Item>,
}

/// 持っている全てのブロックを返す呼び出し (guest/d3dxfxmanager.golden の順)。
///
/// @test(effect::operation::saving::tests::a_grown_block_keeps_the_old_values)
#[must_use]
pub fn dropped(blocks: &BTreeMap<Slot, u32>) -> Dropped {
    const fn rank(group: Group) -> u32 {
        match group {
            Group::Rest => 0,
            Group::Vertex => 1,
            Group::VertexSamplers => 2,
            Group::Pixel => 3,
            Group::PixelSamplers => 4,
            Group::Probe => 5,
        }
    }
    let mut slots: Vec<Slot> = blocks.keys().copied().collect();
    slots.sort_by_key(|slot| (slot.technique, rank(slot.group), slot.role));
    let (probe, state): (Vec<Slot>, Vec<Slot>) = slots.into_iter().partition(|slot| slot.group == Group::Probe);
    let release = |slots: Vec<Slot>| slots.into_iter().map(|slot| Item::Block(slot, Action::Release)).collect();
    Dropped { state: release(state), probe: release(probe) }
}

#[cfg(test)]
mod tests;
