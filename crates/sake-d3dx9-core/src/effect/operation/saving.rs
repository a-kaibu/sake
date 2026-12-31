//! 状態を保存する Begin が持つ状態のブロック (guest/d3dxfxsave.golden)。
//!
//! ブロックは頂点シェーダー、画素シェーダー、頂点のサンプラー、画素のサンプラー、残りの五つ。Begin は現在の値を覚え、End は
//! 戻す。覚える範囲は初めはパスの状態が書くものだけで、BeginPass でシェーダーがその外の定数やサンプラーを書くときに、
//! ブロックを作り直して広げる。定数は 0 番から書いた所まで。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;

use super::script::Item;
use crate::effect::apply::calls::{Call, Constants};

/// D3DXFX_DONOTSAVESTATE。
const DO_NOT_SAVE_STATE: u32 = 1;
/// D3DXFX_DONOTSAVESHADERSTATE。
const DO_NOT_SAVE_SHADERS: u32 = 2;
/// D3DXFX_DONOTSAVESAMPLERSTATE。
const DO_NOT_SAVE_SAMPLERS: u32 = 4;
/// 頂点シェーダーの 0 番のサンプラーの段 (D3DVERTEXTEXTURESAMPLER0)。
const VERTEX_SAMPLERS: u32 = 257;
/// サンプラーを覚えるときに書く値 (D3DSAMP の 1 番から 12 番の初めの値)。
const SAMPLER_DEFAULTS: [u32; 12] = [3, 3, 3, 0, 1, 1, 1, 0, 0, 1, 0, 0];
/// float の定数の、覚える範囲の初めの本数。ブロックを作り直すと、書いていなくても c0 を覚える。
const FIRST_FLOATS: u32 = 1;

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

/// 一つのシェーダーの定数の置き場 (float、int、bool) の、0 番からの本数と、ブロックに書くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Banks {
    ends: [u32; 3],
    recorded: [bool; 3],
}

impl Default for Banks {
    fn default() -> Self {
        Self { ends: [FIRST_FLOATS, 0, 0], recorded: [false; 3] }
    }
}

/// 一つのテクニックの、覚える範囲。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Coverage {
    vertex: Banks,
    pixel: Banks,
    /// 覚える頂点のサンプラーの段の数。
    vertex_stages: u32,
    /// 覚える画素のサンプラーの段の数。
    pixel_stages: u32,
}

/// 呼び出し `call` の書く定数の置き場の番号、先の番号の次。
fn constants(call: &Call) -> Option<(bool, usize, u32)> {
    let Call::Constant { vertex, start, values } = call else { return None };
    let (bank, words, per) = match values {
        Constants::Float(words) => (0, words, 4),
        Constants::Int(words) => (1, words, 4),
        Constants::Bool(words) => (2, words, 1),
    };
    let count = sake_num::len32(words.chunks(per).count()).absent(Absent::OutOfRange, u32::MAX);
    Some((*vertex, bank, start.saturating_add(count)))
}

/// 呼び出し `call` の使うサンプラーの (頂点のものか、0 番からの本数)。
const fn stages(call: &Call) -> Option<(bool, u32)> {
    let stage = match call {
        Call::Sampler(stage, ..) | Call::Texture(stage, _) => *stage,
        Call::Render(..)
        | Call::Stage(..)
        | Call::Transform(..)
        | Call::Material(_)
        | Call::Light(..)
        | Call::LightEnable(..)
        | Call::NPatch(_)
        | Call::Fvf(_)
        | Call::VertexShader(_)
        | Call::PixelShader(_)
        | Call::Constant { .. } => return None,
    };
    Some(match stage.checked_sub(VERTEX_SAMPLERS) {
        Some(number) => (true, number.saturating_add(1)),
        None => (false, stage.saturating_add(1)),
    })
}

impl Coverage {
    /// 呼び出し `calls` の書く所を覚える範囲に足し、広がった組を返す。`written` はその置き場を必ず書くか (パスの状態)。
    fn cover(&mut self, calls: &[Call], written: bool) -> Vec<Group> {
        let mut grown = Vec::new();
        for call in calls {
            if let Some((vertex, bank, end)) = constants(call) {
                let (banks, group) = if vertex { (&mut self.vertex, Group::Vertex) } else { (&mut self.pixel, Group::Pixel) };
                if let (Some(covered), Some(recorded)) = (banks.ends.get_mut(bank), banks.recorded.get_mut(bank)) {
                    *recorded |= written;
                    if end > *covered {
                        *covered = end;
                        grown.push(group);
                    }
                }
            }
            if let Some((vertex, count)) = stages(call) {
                let (covered, group) =
                    if vertex { (&mut self.vertex_stages, Group::VertexSamplers) } else { (&mut self.pixel_stages, Group::PixelSamplers) };
                if count > *covered {
                    *covered = count;
                    grown.push(group);
                }
            }
        }
        grown.sort_unstable();
        grown.dedup();
        grown
    }

    /// パスの状態 (定数、サンプラー、テクスチャ) の書く所。
    ///
    /// @test(effect::operation::saving::tests::states_are_covered_from_the_start_and_shaders_when_they_write)
    pub fn state(&mut self, calls: &[Call]) {
        self.cover(calls, true);
    }

    /// BeginPass の呼び出し `calls` で広がった組。広がった組の定数の置き場は、本数のあるものを全て書く。
    ///
    /// @test(effect::operation::saving::tests::states_are_covered_from_the_start_and_shaders_when_they_write)
    pub fn grow(&mut self, calls: &[Call]) -> Vec<Group> {
        let grown = self.cover(calls, false);
        for group in &grown {
            let banks = match group {
                Group::Vertex => &mut self.vertex,
                Group::Pixel => &mut self.pixel,
                Group::VertexSamplers | Group::PixelSamplers | Group::Rest => continue,
            };
            for (covered, recorded) in banks.ends.iter().zip(&mut banks.recorded) {
                *recorded |= *covered != 0;
            }
        }
        grown
    }

    /// 組 `group` のブロックに書く呼び出し。`rest` は [`Group::Rest`] の中身。
    ///
    /// @test(effect::operation::saving::tests::states_are_covered_from_the_start_and_shaders_when_they_write)
    #[must_use]
    pub fn record(&self, group: Group, rest: &[Call]) -> Vec<Call> {
        match group {
            Group::Vertex => shader(true, &self.vertex),
            Group::Pixel => shader(false, &self.pixel),
            Group::VertexSamplers => samplers(VERTEX_SAMPLERS, self.vertex_stages),
            Group::PixelSamplers => samplers(0, self.pixel_stages),
            Group::Rest => rest.to_vec(),
        }
    }
}

/// シェーダーを外し、覚える定数を書く呼び出し。
fn shader(vertex: bool, banks: &Banks) -> Vec<Call> {
    let mut calls = vec![if vertex { Call::VertexShader(0) } else { Call::PixelShader(0) }];
    for (bank, (&end, &recorded)) in banks.ends.iter().zip(&banks.recorded).enumerate() {
        if !recorded || end == 0 {
            continue;
        }
        let zeros = |per: u32| vec![0; sake_num::host_len(end.saturating_mul(per))];
        let values = match bank {
            0 => Constants::Float(zeros(4)),
            1 => Constants::Int(zeros(4)),
            _ => Constants::Bool(zeros(1)),
        };
        calls.push(Call::Constant { vertex, start: 0, values });
    }
    calls
}

/// `first` 段目から `count` 段の、テクスチャとサンプラーの全ての状態を書く呼び出し。
fn samplers(first: u32, count: u32) -> Vec<Call> {
    let mut calls = Vec::new();
    for stage in (first..).take(sake_num::host_len(count)) {
        calls.push(Call::Texture(stage, 0));
        calls.extend((1..).zip(SAMPLER_DEFAULTS).map(|(state, value)| Call::Sampler(stage, state, value)));
    }
    calls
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
    /// 持っているブロック。
    pub blocks: &'a mut BTreeMap<Slot, u32>,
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
    fn keep(&self, groups: &[Group], items: &mut Vec<Item>) {
        for &group in groups {
            if made(self.flags, group) && !self.blocks.contains_key(&self.slot(group, Role::Kept)) {
                self.record(group, Role::Kept, items);
            }
        }
    }

    fn each(&self, groups: &[Group], action: Action, items: &mut Vec<Item>) {
        items.extend(groups.iter().filter(|&&group| saved(self.flags, group)).map(|&group| Item::Block(self.slot(group, Role::Kept), action)));
    }

    /// Begin の呼び出し (呼ぶ順)。
    ///
    /// @test(effect::operation::saving::tests::begin_captures_and_end_applies_in_the_measured_order)
    #[must_use]
    pub fn begin(&self) -> Vec<Item> {
        let mut items = Vec::new();
        self.keep(&[Group::Vertex, Group::VertexSamplers, Group::Pixel, Group::PixelSamplers], &mut items);
        self.each(&[Group::Vertex, Group::Pixel, Group::VertexSamplers, Group::PixelSamplers], Action::Capture, &mut items);
        self.keep(&[Group::Rest], &mut items);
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
    pub fn grow(&mut self, grown: &[Group]) -> Vec<Item> {
        let mut items = Vec::new();
        for &group in grown {
            if !saved(self.flags, group) {
                continue;
            }
            let Some(old) = self.blocks.remove(&self.slot(group, Role::Kept)) else { continue };
            self.blocks.insert(self.slot(group, Role::Old), old);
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
    blocks.keys().map(|&slot| Item::Block(slot, Action::Release)).collect()
}

#[cfg(test)]
mod tests;
