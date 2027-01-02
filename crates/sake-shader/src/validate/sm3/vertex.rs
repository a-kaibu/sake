//! vs_3_0 の元の読みと書く先の決まり。

use super::*;
use super::operand::Operand;
use super::super::registers::{Target, plural};

/// 書く先を a0 にする mova。
const MOVA: u32 = 0x2E;

impl Shader3 {
    /// 元を読む決まり。
    pub(super) fn reads(&mut self, opcode: u32, source: &Operand, places: u32) -> Option<Vec<Fault>> {
        let index = source.register.index;
        match source.register.file {
            File::Temp if index < 32 => Some(Vec::new()),
            File::Constant => {
                self.wide |= !source.relative && index > 255;
                Some(Vec::new())
            }
            File::Input if index < 16 => {
                let missing = source.components(places) & !self.inputs.mask(index);
                if missing == 0 {
                    return Some(Vec::new());
                }
                let (plural, list) = (plural(missing), starred(NAMES, missing));
                matches!(opcode, MOV | 0x5F).then(|| vec![Fault::new(0x2BF, format!("Attempt to read undeclared component{plural} of input register v{index} (*): {list}. Components of v# registers to be read must be declared by a dcl statement."))])
            }
            File::Temp | File::Input | File::Address | File::Raster | File::Color | File::Texcoord | File::Integer | File::Pixel | File::Depth | File::Sampler | File::Boolean | File::Misc => None,
        }
    }

    /// texldl の標本を読む決まり。
    pub(super) fn sampled(&self, source: &Operand) -> Option<Vec<Fault>> {
        let index = source.register.index;
        if source.register.file != File::Sampler || source.swizzle != 0xE4 {
            return None;
        }
        if index > 3 {
            let text = format!("Invalid reg num: {index} for second source param. Max allowed for this type is 3.");
            return Some(vec![Fault::new(0x2AB, text.clone()), Fault::new(0x2AF, text)]);
        }
        if !self.samplers.has(index) {
            return Some(vec![Fault::new(0x241, format!("Sampler register s{index} has not been declared."))]);
        }
        Some(Vec::new())
    }

    /// 書く先の決まり。
    pub(super) fn write(&self, opcode: u32, target: Target, sources: &[Operand]) -> Option<Vec<Fault>> {
        let index = target.register.index;
        let range = |most: u32| Some(vec![Fault::new(0x2D1, format!("Invalid dest reg num: {index}. Max allowed for this reg type is {most}."))]);
        match target.register.file {
            File::Temp if index < 32 => Some(Vec::new()),
            File::Temp => range(31),
            File::Address if opcode == MOVA && index == 0 => Some(Vec::new()),
            File::Address if opcode == MOV && index == 0 => Some(vec![Fault::new(0x2C8, "Only the mova instruction is allowed to write to the address register.".to_owned())]),
            File::Raster | File::Color if opcode == MOV => Some(vec![Fault::new(0x2CE, "Invalid reg type for dest param.".to_owned())]),
            File::Texcoord if index > 11 => range(11),
            File::Texcoord if self.sizes >> index & 1 != 0 => {
                let [source] = sources else {
                    return None;
                };
                if opcode != MOV || target.mask != 15 {
                    return None;
                }
                if source.replicated() {
                    return Some(Vec::new());
                }
                Some(vec![Fault::new(0x308, "When writing to scalar output register, mov instruction must use replicate swizzle on source parameter(s), in order to select single component. i.e. .x | .y | .z | .w (or rgba equivalent)".to_owned())])
            }
            File::Texcoord => {
                let missing = target.mask & !self.outputs.mask(index);
                if missing == 0 {
                    return Some(Vec::new());
                }
                let (plural, list) = (plural(missing), starred(NAMES, missing));
                Some(vec![Fault::new(0x2C0, format!("Attempt to write undeclared component{plural} of output register o{index} (*): {list}. Components of o# registers to be written must be declared by a dcl statement."))])
            }
            File::Address | File::Raster | File::Color | File::Input | File::Constant | File::Integer | File::Pixel | File::Depth | File::Sampler | File::Boolean | File::Misc => None,
        }
    }
}
