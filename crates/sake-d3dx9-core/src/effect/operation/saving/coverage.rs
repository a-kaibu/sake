//! 状態のブロックが覚える範囲と、ブロックを記録するときに書く呼び出し。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::Group;
use crate::effect::apply::calls::{Call, Constants};

/// 頂点シェーダーの 0 番のサンプラーの段 (D3DVERTEXTEXTURESAMPLER0)。
const VERTEX_SAMPLERS: u32 = 257;
/// サンプラーを覚えるときに書く値 (D3DSAMP の 1 番から 12 番の初めの値)。
const SAMPLER_DEFAULTS: [u32; 12] = [3, 3, 3, 0, 1, 1, 1, 0, 0, 1, 0, 0];
/// float の定数の、覚える範囲の初めの本数。ブロックを作り直すと、書いていなくても c0 を覚える。
const FIRST_FLOATS: u32 = 1;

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
                Group::VertexSamplers | Group::PixelSamplers | Group::Rest | Group::Probe => continue,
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
            Group::Probe => Vec::new(),
        }
    }
}

/// シェーダーを外し、覚える定数を書く呼び出し。
fn shader(vertex: bool, banks: &Banks) -> Vec<Call> {
    let mut calls = vec![if vertex { Call::VertexShader(0) } else { Call::PixelShader(0) }];
    // 本物は実数、真偽、整数の順に書く (guest/d3dxfxmanager.golden)。
    for bank in [0, 2, 1] {
        let (Some(&end), Some(true)) = (banks.ends.get(bank), banks.recorded.get(bank).copied()) else { continue };
        if end == 0 {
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
