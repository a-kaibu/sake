//! 一つの並びを、GPU の実行へ渡す一件にする。

use super::*;
use crate::shading::run::Lane;

/// 標本は座標をそのまま返す ([`ECHO`] と同じ)。
pub(super) struct Echo;

impl Sampling for Echo {
    fn sample(&self, _view: usize, _sampler: usize, at: &Register, _level: Level<'_>, _reference: Option<&Lane>, _moved: [i32; 3]) -> Register {
        *at
    }

    fn gather(&self, _view: usize, _sampler: usize, at: &Register, _pick: &crate::shading::run::Pick) -> Register {
        *at
    }

    fn extent(&self, _view: usize, _level: u32) -> crate::shading::sizes::Extent {
        crate::shading::sizes::Extent::default()
    }

    fn texel(&self, _view: usize, at: &Register) -> Register {
        *at
    }
}

/// 一つの並びの、JSON の一件。`inputs` は GPU の並びの順。
pub(super) fn case<S: Sampling>(code: &Recipe, constants: &[Vec<[u32; 4]>], inputs: &[u32], from: &S, sample: &str, bound: Option<&Bindings>) -> String {
    let mut machine = Machine::new(code, constants);
    let places: Vec<usize> = (0..LANES).map(|at| cpu_lane(at / 4, at % 4)).collect();
    for (at, register) in machine.inputs.iter_mut().enumerate() {
        for (part, lanes) in register.iter_mut().enumerate() {
            for (gpu, cpu) in places.iter().enumerate() {
                lanes[*cpu] = inputs[gpu.saturating_mul(REGISTERS).saturating_add(at).saturating_mul(4).saturating_add(part)];
            }
        }
    }
    machine.run(from);
    let mut want = Vec::new();
    for cpu in places {
        for register in &machine.outputs {
            want.extend(register.iter().map(|lanes| lanes[cpu]));
        }
        want.extend([machine.depth[cpu], machine.kept[cpu]]);
    }
    let tables: Vec<Vec<u32>> = constants.iter().map(|table| table.concat()).collect();
    let steps = format!("{:?}", code.steps);
    let code = format!("{}\n{sample}", translate(code));
    let textures = bound.map_or_else(String::new, |bound| format!(",\"texels\":{:?},\"tables\":{:?}", bound.texels, bound.tables));
    format!("{{\"code\":{code:?},\"steps\":{steps:?},\"inputs\":{inputs:?},\"constants\":{tables:?},\"want\":{want:?}{textures}}}")
}
