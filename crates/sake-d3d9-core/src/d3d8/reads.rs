//! 頂点シェーダーが一部だけ書いた色の、書かない成分が画素に届くか。
//!
//! 実機の書かない成分の値は、前の処理の残りで決まらない (D3D8.VS.PARTIAL)。届かない描画だけは、値に依らず画素が決まる。

use super::pipeline::stages_on;
use super::state::{Key, State};
use crate::common::shader::vs::Outputs;

/// 値が書かない成分に依りうる、色と不透明度。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Taint {
    rgb: bool,
    alpha: bool,
}

impl Taint {
    const ALL: Taint = Taint { rgb: true, alpha: true };

    const fn or(self, other: Taint) -> Taint {
        Taint { rgb: self.rgb || other.rgb, alpha: self.alpha || other.alpha }
    }

    /// 不透明度を全ての成分に掛ける値。
    const fn replicated(self) -> Taint {
        Taint { rgb: self.alpha, alpha: self.alpha }
    }
}

/// D3DTA_TEMP。
const TEMP: u32 = 5;

/// 段の引数の出どころ。
#[derive(Clone, Copy)]
struct Registers {
    diffuse: Taint,
    specular: Taint,
    current: Taint,
    temp: Taint,
    /// 段のテクスチャ。テクスチャの無い段の D3DTA_TEXTURE は、頂点の色か前の段の値になる。
    texture: Taint,
}

impl Registers {
    /// D3DTA_* の語 `word` の引数。
    const fn argument(self, word: u32) -> Taint {
        let read = match word & 0xF {
            0 => self.diffuse,
            1 => self.current,
            2 => self.texture,
            3 => Taint { rgb: false, alpha: false },
            4 => self.specular,
            TEMP => self.temp,
            _ => Taint::ALL,
        };
        // D3DTA_ALPHAREPLICATE。
        if word & 0x20 != 0 { read.replicated() } else { read }
    }

    /// 演算 `operation` (D3DTOP_*) が、一つ目・二つ目・零番目の引数 `words` から作る値。
    const fn combined(self, operation: u32, [first, second, zeroth]: [u32; 3]) -> Taint {
        let (first, second) = (self.argument(first), self.argument(second));
        match operation {
            2 => first,
            3 => second,
            // MODULATE から ADDSMOOTH、BLENDFACTORALPHA、DOTPRODUCT3。
            4..=11 | 14 | 24 => first.or(second),
            // BLENDDIFFUSEALPHA・BLENDTEXTUREALPHA(PM)・BLENDCURRENTALPHA は、その不透明度で二つを混ぜる。
            12 => first.or(second).or(self.diffuse.replicated()),
            13 | 15 => first.or(second).or(self.texture.replicated()),
            16 => first.or(second).or(self.current.replicated()),
            25 | 26 => first.or(second).or(self.argument(zeroth)),
            _ => Taint::ALL,
        }
    }
}

/// 状態 `state` の固定の段の画素が、出力 `written` の一部だけ書いた色の書かない成分に依りうるか。
///
/// # 契約
/// - 後: 書かない成分が段の引数と反射の色の足し込みのどれにも届かないと分かる時だけ偽 @test(tests::an_unread_component_cannot_reach_a_pixel) @test(sake::guests d3d8vsreads::the_default_host_matches_windows)
#[must_use]
pub fn observed(state: &State, written: &Outputs) -> bool {
    let [diffuse, specular] = written.colors.map(|color| {
        let partial = color.written != 0 && color.written != 0xF;
        Taint { rgb: partial && color.written & 7 != 7, alpha: partial && color.written & 8 == 0 }
    });
    // 段の読む反射の色の不透明度は、oD1 に何を書いても 0 (D3D8.VS.DRAW)。
    let specular = Taint { rgb: specular.rgb, alpha: false };
    let mut registers = Registers { diffuse, specular, current: diffuse, temp: Taint::default(), texture: Taint::default() };
    for stage in 0..stages_on(state) {
        let word = |index: u32| state.word(Key::Stage(stage, index), 0);
        let bound = state.word(Key::Texture(stage), 0) != 0;
        registers.texture = if bound { Taint::default() } else { diffuse.or(registers.current) };
        let color = registers.combined(word(1), [word(2), word(3), word(26)]);
        let into_temp = word(28) == TEMP;
        let kept = if into_temp { registers.temp } else { registers.current };
        let alpha = match word(4) {
            // DOTPRODUCT3 の色の演算は、不透明度にも同じ値を書く。
            _ if word(1) == 24 => color.rgb || color.alpha,
            1 => kept.alpha,
            operation => registers.combined(operation, [word(5), word(6), word(27)]).alpha,
        };
        let made = Taint { rgb: color.rgb, alpha };
        if into_temp {
            registers.temp = made;
        } else {
            registers.current = made;
        }
    }
    // D3DRS_SPECULARENABLE。
    let added = specular.rgb && state.word(Key::Render(29), 0) != 0;
    registers.current.rgb || registers.current.alpha || added
}

#[cfg(test)]
mod tests;
