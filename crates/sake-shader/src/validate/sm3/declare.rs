//! vs_3_0 の宣言と定数の定義。

use super::*;
use super::super::registers::Target;

/// 位置の使い道。
const POSITION: u32 = 0;
/// 点の大きさの使い道。
const PSIZE: u32 = 4;

/// 番号 `index` が種類 `file` の最も大きい番号 `most` を超えた宣言の誤り。
fn number(index: u32, file: char, most: u32) -> Fault {
    Fault::new(0x275, format!("Invalid register number: {index}. Max allowed for {file}# register is {most}."))
}

/// 同じレジスタの成分の重なる宣言の誤り。
fn overlap(file: char, index: u32, marked: u32) -> Fault {
    let list = starred(NAMES, marked);
    Fault::new(0x279, format!("Declaration for register {file}{index} overlaps previous declaration for the following component(s) of the same register (*): {list}"))
}

impl Declared {
    /// 使い道 `named` を、レジスタ `index` の成分 `mask` に宣言する。
    ///
    /// # 契約
    /// - 拒む: 番号が 15 を超えれば `None`
    /// - 後: 宣言した成分と使い道を覚える @test(sake::guests d3d9sm3::the_default_host_matches_windows)
    pub(super) fn add(&mut self, named: (u32, u32), index: u32, mask: u32) -> Option<()> {
        let held = usize::try_from(index).ok().and_then(|at| self.masks.get_mut(at))?;
        *held |= mask;
        self.usages.push(named);
        Some(())
    }
}

impl Shader3 {
    /// 宣言 (dcl) を覚える。
    ///
    /// # 契約
    /// - 後: 測った誤りならその報告。成分の重なる宣言の後の誤りは、宣言したことになるか測っていないので報告しない @test(sake::guests d3d9sm3::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Step)]
    pub(super) fn declare(&mut self, usage: u32, word: u32) -> Step {
        let Some(Target { register, mask, saturate: false }) = Target::from_word(word) else {
            return Step::Unmeasured;
        };
        if self.body {
            self.doubtful = true;
            return Step::fault(Fault::new(0x26F, "def and dcl instructions must appear before other instructions.".to_owned()));
        }
        if register.file == File::Sampler {
            return self.declare_sampler(usage, register.index, mask);
        }
        let named = (usage & 0x1F, usage >> 16 & 0xF);
        if usage & 0xFFF0_FFE0 != 0x8000_0000 || !matches!(named.0, 0..=7 | 10..=12) || named.0 == 8 || named.0 == 9 {
            return Step::Unmeasured;
        }
        match register.file {
            File::Input => self.declare_input(named, register.index, mask),
            // 出力 o# は 2.0 の oT# と同じ種類。
            File::Texcoord => self.declare_output(named, register.index, mask),
            File::Temp | File::Constant | File::Address | File::Raster | File::Color | File::Integer | File::Pixel | File::Depth | File::Sampler | File::Boolean | File::Misc => Step::Unmeasured,
        }
    }

    fn declare_sampler(&mut self, usage: u32, index: u32, mask: u32) -> Step {
        // 2D・立方体・立体。
        if !matches!(usage, 0x9000_0000 | 0x9800_0000 | 0xA000_0000) || mask != 15 {
            return Step::Unmeasured;
        }
        if index > 3 {
            return Step::fault(number(index, 's', 3));
        }
        if self.samplers.has(index) {
            return Step::Unmeasured;
        }
        self.samplers.declare(index, usage);
        Step::fits(true)
    }

    fn declare_input(&mut self, named: (u32, u32), index: u32, mask: u32) -> Step {
        if matches!(named.0, PSIZE | 11 | 12) {
            return Step::Unmeasured;
        }
        if index > 15 {
            return Step::fault(number(index, 'v', 15));
        }
        let held = self.inputs.mask(index);
        match (self.inputs.usages.contains(&named), held & mask) {
            (false, 0) => Step::fits(self.inputs.add(named, index, mask).is_some()),
            (true, 0) if named.0 == POSITION => {
                self.doubtful = true;
                Step::fault(Fault::new(0x27E, format!("dcl usage+index: position,{} has already been specified for an input register.", named.1)))
            }
            (false, marked) => {
                self.doubtful = true;
                Step::fault(overlap('v', index, marked))
            }
            (true, _) => Step::Unmeasured,
        }
    }

    fn declare_output(&mut self, named: (u32, u32), index: u32, mask: u32) -> Step {
        if index > 11 {
            return Step::fault(number(index, 'o', 11));
        }
        if named.0 == PSIZE {
            return self.declare_size(named, index, mask);
        }
        let held = self.outputs.mask(index);
        if self.sizes >> index & 1 != 0 {
            return Step::Unmeasured;
        }
        match (self.outputs.usages.contains(&named), held & mask) {
            (false, 0) => Step::fits(self.outputs.add(named, index, mask).is_some()),
            // この宣言は無かったことになる (semantic_twice)。
            (true, 0) if named.0 == POSITION => Step::fault(Fault::new(0x27F, format!("dcl usage+index: position,{} has already been specified for an output register.", named.1))),
            (false, marked) => {
                self.doubtful = true;
                Step::fault(overlap('o', index, marked))
            }
            (true, _) => Step::Unmeasured,
        }
    }

    fn declare_size(&mut self, named: (u32, u32), index: u32, mask: u32) -> Step {
        if named.1 != 0 || self.outputs.mask(index) != 0 || self.outputs.usages.contains(&named) {
            return Step::Unmeasured;
        }
        if mask != 15 {
            // この宣言は無かったことになる (psize_x)。
            return Step::fault(Fault::new(0x3D5, "Output register dcl'd with usage+index psize0 takes as special meaning as a scalar, so no writemask must be specified (identical to full write mask). In addition, no other semantics may declared for the same output register as one assigned to psize0. ".to_owned()));
        }
        self.sizes |= 1 << index;
        Step::fits(self.outputs.add(named, index, mask).is_some())
    }

    pub(super) fn define(&mut self, word: u32) -> Step {
        let Some(Target { register, mask: 15, saturate: false }) = Target::from_word(word) else {
            return Step::Unmeasured;
        };
        if register.file != File::Constant || register.index > 255 || self.constants.contains(&register.index) {
            return Step::Unmeasured;
        }
        self.constants.push(register.index);
        Step::fits(true)
    }

    pub(super) fn define_integer(&mut self, word: u32) -> Step {
        let Some(Target { register, mask: 15, saturate: false }) = Target::from_word(word) else {
            return Step::Unmeasured;
        };
        if register.file != File::Integer || register.index > 15 || self.integers >> register.index & 1 != 0 {
            return Step::Unmeasured;
        }
        self.integers |= 1 << register.index;
        Step::fits(true)
    }

    pub(super) fn define_boolean(&mut self, word: u32, value: u32) -> Step {
        let Some(Target { register, mask: 15, saturate: false }) = Target::from_word(word) else {
            return Step::Unmeasured;
        };
        if register.file != File::Boolean || register.index > 15 || value > 1 || self.booleans >> register.index & 1 != 0 {
            return Step::Unmeasured;
        }
        self.booleans |= 1 << register.index;
        Step::fits(true)
    }
}
