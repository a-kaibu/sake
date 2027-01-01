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

    /// 無いブロックを作り、覚える。
    fn keep(&self, blocks: &BTreeMap<Slot, u32>, groups: &[Group], items: &mut Vec<Item>) {
        for &group in groups {
            if made(self.flags, group) && !blocks.contains_key(&self.slot(group, Role::Kept)) {
                self.record(group, Role::Kept, items);
            }
        }
    }

    fn each(&self, groups: &[Group], action: Action, items: &mut Vec<Item>) {
        for &group in groups {
            if saved(self.flags, group) {
                items.push(Item::Block(self.slot(group, Role::Kept), action));
            }
        }
    }

    /// Begin の呼び出し (呼ぶ順)。
    ///
    /// @test(effect::operation::saving::tests::begin_captures_and_end_applies_in_the_measured_order)
    #[must_use]
    pub fn begin(&self, blocks: &BTreeMap<Slot, u32>) -> Vec<Item> {
        let mut items = Vec::new();
        self.keep(blocks, &[Group::Vertex, Group::VertexSamplers, Group::Pixel, Group::PixelSamplers], &mut items);
        self.each(&[Group::Vertex, Group::Pixel, Group::VertexSamplers, Group::PixelSamplers], Action::Capture, &mut items);
        self.keep(blocks, &[Group::Rest], &mut items);
        self.each(&[Group::Rest], Action::Capture, &mut items);
        items
    }

    /// End の呼び出し (呼ぶ順)。
    ///
    /// @test(effect::operation::saving::tests::begin_captures_and_end_applies_in_the_measured_order)
    #[must_use]
    pub fn end(&self) -> Vec<Item> {
        let mut items = Vec::new();
        self.each(&[Group::Rest, Group::PixelSamplers, Group::VertexSamplers, Group::Pixel, Group::Vertex], Action::Apply, &mut items);
        items
    }

    /// 範囲の広がった組 `grown` のブロックを作り直す呼び出し (呼ぶ順)。新しいブロックは、古い範囲は Begin の時の値を、
    /// 広がった範囲は今の値を持つ。
    ///
    /// @test(effect::operation::saving::tests::a_grown_block_keeps_the_old_values)
    #[must_use]
    pub fn grow(&self, blocks: &mut BTreeMap<Slot, u32>, grown: &[Group]) -> Vec<Item> {
        let mut items = Vec::new();
        for &group in grown {
            if !saved(self.flags, group) {
                continue;
            }
            let Some(old) = blocks.remove(&self.slot(group, Role::Kept)) else { continue };
            blocks.insert(self.slot(group, Role::Old), old);
            self.record(group, Role::Scratch, &mut items);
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

/// 持っている全てのブロックを返す呼び出し (呼ぶ順)。
///
/// @test(effect::operation::saving::tests::a_grown_block_keeps_the_old_values)
#[must_use]
pub fn dropped(blocks: &BTreeMap<Slot, u32>) -> Vec<Item> {
    let mut items = Vec::new();
    for &slot in blocks.keys() {
        items.push(Item::Block(slot, Action::Release));
    }
    items
}

#[cfg(test)]
mod tests;
