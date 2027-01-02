//! ps_3_0 の標本の命令が座標と微分の元を読む決まり (Windows 実機 guest/d3d9ps3coord.golden)。

use super::*;
use super::compute::{Reading, TEXLD};

/// texldl。
const TEXLDL: u32 = 0x5F;
/// texldd。
const TEXLDD: u32 = 0x5D;

impl Shader3 {
    /// 標本の命令 `head` の、`at` 番目の元 (座標か微分) を読む決まり。`sampler` は二番目の元の番号。
    pub(super) fn sample_source(&self, head: u32, at: usize, reading: &Reading, sampler: u32) -> Option<Vec<Fault>> {
        let opcode = head & 0xFFFF;
        // 微分の元は、宣言していない成分を読んでも誤りにならない。
        if at > 1 {
            return self.source(opcode, at, reading, 0);
        }
        let operand = reading.operand;
        let places = self.samplers.coordinate(sampler, opcode == TEXLDL || (opcode == TEXLD && head >> 16 & 0xFF != 0));
        if operand.register.file == File::Misc && operand.register.index == 0 {
            if opcode == TEXLDD || self.vpos == 0 || reading.modifier != 0 {
                return None;
            }
            return Some(vec![Fault::new(0x20D, "First source parameter for texld* must be temp (r#), input (v#) or constant (c#) register.".to_owned())]);
        }
        let input = operand.register.file == File::Input && !operand.counted && operand.register.index < 10 && matches!(reading.modifier, 0 | 11 | 12 | 1);
        if !input || (opcode == TEXLD && reading.modifier != 0) {
            return self.source(opcode, at, reading, places.absent(Absent::Unset, 15));
        }
        let missing = operand.components(places.absent(Absent::Unset, 15)) & !self.inputs.mask(operand.register.index);
        match places {
            // 標本の分からない命令の、足りない座標は測っていない。
            None if missing != 0 => None,
            Some(_) if missing.is_power_of_two() => Some(vec![Fault::new(0x3D8, format!("Component of register v{} being read, but not declared. v# registers must be declared using dcl statement(s) (down to the component level). Affected components (*): {}", operand.register.index, starred(NAMES_COLOR, missing)))]),
            None | Some(_) => self.source(opcode, at, reading, places.absent(Absent::Unset, 15)),
        }
    }
}
