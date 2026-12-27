//! 頂点の段と画素の段を、呼び手の用意した値で動かす。三角形を塗る規則を持たない呼び手 (OpenGL) のためのもの。

use super::*;
use super::vertices::Nothing;

/// 一組の頂点と画素のシェーダーと、二つが読む定数のバッファ。
#[derive(Clone, Copy, Debug)]
pub struct Linkage<'a> {
    /// 頂点の段。
    pub vertex: &'a Recipe,
    /// 画素の段。
    pub pixel: &'a Recipe,
    /// 定数のバッファの口ごとの、四つの要素の並び。
    pub constants: &'a [Vec<[u32; PARTS]>],
}

/// 頂点の段の答え。
#[derive(Clone, Debug, PartialEq)]
pub struct Shaded {
    /// 同次の座標の位置。
    pub position: [f32; PARTS],
    /// 画素の段の読む値。読む順。
    pub varyings: Vec<f32>,
}

/// レジスタの要素 `part` の、並びの値を置く。
fn placed(registers: &mut [Register], register: usize, part: usize, lane: usize, word: u32) {
    if let Some(value) = registers.get_mut(register).and_then(|register| register.get_mut(part)).and_then(|lanes| lanes.get_mut(lane)) {
        *value = word;
    }
}

/// レジスタの要素 `part` の、並びの値。
fn taken(registers: &[Register], register: usize, part: usize, lane: usize) -> u32 {
    registers.get(register).and_then(|register| register.get(part)).and_then(|lanes| lanes.get(lane)).copied().absent(Absent::PastEnd, 0)
}

impl Linkage<'_> {
    /// 頂点を頂点の段に通す。`inputs` は頂点ごとの、入力のレジスタの順の値。
    ///
    /// # 契約
    /// - 後: 頂点と同じ順の、位置と画素の段の読む値。渡していないレジスタは 0 @test(stages_carry_values_from_vertex_to_pixel)
    #[must_use]
    pub fn vertices(&self, inputs: &[Vec<[f32; PARTS]>]) -> Vec<Shaded> {
        let mut machine = Machine::new(self.vertex, self.constants);
        let place = self.vertex.position.absent(Absent::Omitted, usize::MAX);
        let mut made = Vec::with_capacity(inputs.len());
        for batch in inputs.chunks(LANES) {
            for (lane, values) in batch.iter().enumerate() {
                for (register, value) in values.iter().enumerate() {
                    for (part, value) in value.iter().enumerate() {
                        placed(&mut machine.inputs, register, part, lane, value.to_bits());
                    }
                }
            }
            machine.run(&Nothing);
            let word = |register: usize, part: usize, lane: usize| f32::from_bits(taken(&machine.outputs, register, part, lane));
            made.extend((0..batch.len()).map(|lane| Shaded {
                position: [0, 1, 2, 3].map(|part| word(place, part, lane)),
                varyings: self.pixel.reads.iter().map(|(register, part)| word(*register, *part, lane)).collect(),
            }));
        }
        made
    }

    /// 画素を画素の段に通す。`values` は画素ごとの、[`Shaded::varyings`] の順の値。
    ///
    /// # 契約
    /// - 後: 画素と同じ順の、一つ目の描く先の色。捨てた画素は `None` @test(stages_carry_values_from_vertex_to_pixel)
    #[must_use]
    pub fn pixels(&self, values: &[Vec<f32>]) -> Vec<Option<[f32; PARTS]>> {
        let mut machine = Machine::new(self.pixel, self.constants);
        let mut made = Vec::with_capacity(values.len());
        for batch in values.chunks(LANES) {
            for (lane, values) in batch.iter().enumerate() {
                for ((register, part), value) in self.pixel.reads.iter().zip(values) {
                    placed(&mut machine.inputs, *register, *part, lane, value.to_bits());
                }
            }
            machine.run(&Nothing);
            made.extend((0..batch.len()).map(|lane| {
                let color = [0, 1, 2, 3].map(|part| f32::from_bits(taken(&machine.outputs, 0, part, lane)));
                machine.kept.get(lane).is_some_and(|kept| *kept != 0).then_some(color)
            }));
        }
        made
    }
}
