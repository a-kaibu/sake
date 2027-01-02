//! ps_3_0 の宣言と定数の定義 (Windows 実機 guest/d3d9ps3.golden)。

use super::*;
use super::super::registers::Target;

/// 入力の使い道のうち、ps_3_0 で使えないものの番号と文。
const fn refused(usage: u32) -> Option<(u32, &'static str)> {
    match usage {
        0 => Some((0x3CB, "dcl for input v# register must specify usage+index (semantic). i.e. dcl_texcoord5 v0. Note that the semantics position0, positiont0, psize0, tessfactor(n) and sample(n) are not permitted.")),
        4 => Some((0x219, "dcl usage+index psize0 cannot be used in a pixel shader.")),
        9 => Some((0x3CC, "dcl usage+index positiont0 cannot be used in a pixel shader.")),
        13 => Some((0x3CE, "dcl usage 'sample' is not avaliable to the pixel shader. ")),
        _ => None,
    }
}

fn told(id: u32, text: &str) -> Step {
    Step::fault(Fault::new(id, text.to_owned()))
}

impl Shader3 {
    /// 宣言 (dcl) を覚える。測った誤りの宣言は無かったことになる。
    ///
    /// # 契約
    /// - 拒む: 測っていない書き方なら `Unmeasured`
    /// - 後: 宣言した成分を覚えるか、その誤り @test(sake::guests d3d9ps3::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Step)]
    pub(super) fn declare_pixel(&mut self, usage: u32, word: u32) -> Step {
        if self.body {
            self.doubtful = true;
            return told(0x129, "def and dcl instructions must appear before other instructions.");
        }
        // _sat・_pp・_centroid の修飾。
        let modifier = word >> 20 & 0xF;
        let Some(Target { register, mask, .. }) = Target::from_word(word & !0x00F0_0000) else {
            return Step::Unmeasured;
        };
        match register.file {
            File::Sampler => self.declare_pixel_sampler(usage, register.index, (mask, modifier)),
            File::Misc if usage == 0x8000_0000 && modifier == 0 => self.declare_misc(register.index, mask),
            File::Input => self.declare_pixel_input(usage, register.index, (mask, modifier)),
            File::Temp | File::Constant | File::Address | File::Raster | File::Color | File::Texcoord | File::Integer | File::Pixel | File::Depth | File::Boolean | File::Misc => Step::Unmeasured,
        }
    }

    fn declare_pixel_input(&mut self, usage: u32, index: u32, (mask, modifier): (u32, u32)) -> Step {
        let named = (usage & 0x1F, usage >> 16 & 0xF);
        if usage & 0xFFF0_FFE0 != 0x8000_0000 || named.0 > 13 || named.0 == 8 {
            return Step::Unmeasured;
        }
        if named.1 == 0 && let Some((id, text)) = refused(named.0) {
            return told(id, text);
        }
        if modifier & 1 != 0 {
            return told(0x3CA, "dcl v# only supports the (optional) _pp modifier (partial precision hint), and/or the _centroid modifier (relevant to multisampling). No other modifiers supported.");
        }
        if modifier & 8 != 0 {
            return Step::Unmeasured;
        }
        if index > 9 {
            return Step::fault(Fault::new(0x12C, format!("Invalid register number: {index}. Max allowed for v# register is 9.")));
        }
        let held = self.inputs.mask(index);
        match (self.inputs.usages.contains(&named), held & mask) {
            (false, 0) => Step::fits(self.inputs.add(named, index, mask).is_some()),
            (true, 0) if named.0 == 5 => {
                self.doubtful = true;
                Step::fault(Fault::new(0x130, format!("dcl usage+index: texcoord,{} has already been specified for an input register.", named.1)))
            }
            (false, marked) => {
                self.doubtful = true;
                Step::fault(Fault::new(0x12D, format!("Declaration for register v{index} overlaps previous declaration for the following component(s) of the same register (*): {}", starred(NAMES, marked))))
            }
            (true, _) => Step::Unmeasured,
        }
    }

    fn declare_pixel_sampler(&mut self, usage: u32, index: u32, (mask, modifier): (u32, u32)) -> Step {
        // 2D・立方体・立体。
        if !matches!(usage, 0x9000_0000 | 0x9800_0000 | 0xA000_0000) || mask != 15 {
            return Step::Unmeasured;
        }
        if modifier != 0 {
            return told(0x3C9, "dcl for s register does not support any modifiers. ");
        }
        if index > 15 {
            return Step::fault(Fault::new(0x12C, format!("Invalid register number: {index}. Max allowed for s# register is 15.")));
        }
        if self.samplers.has(index) {
            return Step::fault(Fault::new(0x301, format!("Sampler s{index} already declared. ")));
        }
        self.samplers.declare(index, usage);
        Step::fits(true)
    }

    /// vPos (番号 0) と vFace (番号 1) の宣言。
    fn declare_misc(&mut self, index: u32, mask: u32) -> Step {
        match index {
            0 if mask & 0xC != 0 => told(0x277, "z or w components of vPos register are not available in this shader version, and cannot be dcl'd."),
            0 if self.vpos == 0 => {
                self.vpos = mask;
                Step::fits(true)
            }
            // 成分の一部だけの vFace の宣言は、何も宣言しない (vface_dcl_x)。
            1 if !self.vface => {
                self.vface = mask == 15;
                Step::fits(true)
            }
            _ => Step::Unmeasured,
        }
    }

    /// def の定数。
    ///
    /// # 契約
    /// - 拒む: 測っていない書き方なら `Unmeasured`
    /// - 後: 223 を超える番号と二度の定義はその誤り @test(sake::guests d3d9ps3::the_default_host_matches_windows)
    pub(super) fn define_pixel(&mut self, word: u32) -> Step {
        if self.body {
            self.doubtful = true;
            return told(0x2D9, "def or dcl instructions must appear before other instructions.");
        }
        let Some(Target { register, mask: 15, saturate: false }) = Target::from_word(word) else {
            return Step::Unmeasured;
        };
        if register.file != File::Constant {
            return Step::Unmeasured;
        }
        if register.index > 223 {
            return Step::fault(Fault::new(0x251, format!("Invalid const register num: {}. Max allowed is 223.", register.index)));
        }
        if self.constants.contains(&register.index) {
            return Step::fault(Fault::new(0x252, format!("c{} already def'd in the shader. ", register.index)));
        }
        self.constants.push(register.index);
        Step::fits(true)
    }
}
