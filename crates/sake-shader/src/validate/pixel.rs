//! ピクセルシェーダー ps_2_0 の決まり (Windows 実機 guest/d3d9rule.golden・guest/d3d9perf.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use super::registers::{File, Source, Target, plural, starred};
use super::vertex::Edition;
use super::{CRS, DCL, DEF, CALL, ENDIF, ENDLOOP, IF, LABEL, LOOP, RET, Fault, LRP, MacroIds, NRM, POW, Place, Reads, Shape, Step, distinct, macro_faults, parts};
mod compute;
mod texture;

/// 写す mov。
const MOV: u32 = 0x01;
/// 引く sub。
const SUB: u32 = 0x03;
/// 照らす lit。
const LIT: u32 = 0x10;
/// 標本する texld。
const TEXLD: u32 = 0x42;
/// 詳しさを決めて標本する texldl。
const TEXLDL: u32 = 0x5F;

/// 誤りの文の成分の名前。
const NAMES: [&str; 4] = ["r/x/0", "g/y/1", "b/z/2", "a/w/3"];
/// 幾つかの枠を使う命令の誤りの番号。
const MACROS: MacroIds = MacroIds { lrp: 0x2FD, pow: 0x1A5, nrm: 0xE1, nrm_mask: 0xC2, crs: 0x1A2, crs_mask: 0x1A4 };
/// 標本した値を座標にして標本できる深さ。
const DEEPEST: u32 = 4;
/// 使える標本の命令。
const MOST_SAMPLES: u32 = 32;

/// ps の版 `profile` の算術の命令 `opcode` の形。
///
/// # 契約
/// - 拒む: 規則を持たない命令なら `None`
/// - 後: 命令の形 @test(sake::guests d3d9rule::the_default_host_matches_windows)
const fn shape(profile: Profile, opcode: u32) -> Option<Shape> {
    let (sources, reads, slots) = match opcode {
        0x14 if matches!(profile, Profile::Extended) => (2, Reads::Four, 4),
        0x17 if matches!(profile, Profile::Extended) => (2, Reads::Three, 3),
        MOV | 0x13 | 0x23 => (1, Reads::Same, 1),
        0x02 | 0x05 | 0x0A | 0x0B => (2, Reads::Same, 1),
        0x04 | 0x58 => (3, Reads::Same, 1),
        0x06 | 0x07 | 0x0E | 0x0F => (1, Reads::Scalar, 1),
        0x08 => (2, Reads::Three, 1),
        0x09 => (2, Reads::Four, 1),
        LRP => (3, Reads::Same, 2),
        POW => (2, Reads::Scalar, 3),
        CRS => (2, Reads::Within(7), 2),
        NRM => (1, Reads::Three, 3),
        0x5A => (3, Reads::Within(15), 2),
        _ => return None,
    };
    Some(Shape { sources, reads, slots })
}

/// `count` 個の元のうち `at` 番目を指す、誤りの文の初め。
///
/// # 契約
/// - 拒む: 測っていない位置なら `None`
/// - 後: 元が一つなら "(Source param)"、二つ以上なら一つ目と二つ目の書き方 @test(sake::guests d3d9rule::the_default_host_matches_windows)
const fn position(count: usize, at: usize) -> Option<&'static str> {
    match (count, at) {
        (1, 0) => Some("(Source param)"),
        (_, 0) => Some("(First source param)"),
        (_, 1) => Some("(Second source param)"),
        _ => None,
    }
}

/// 一時レジスタの様子。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
struct Temp {
    /// 書いた成分。
    written: u32,
    /// 今までに入った値の、標本の重なりの深さ。書き直しても減らない (rewrite_ps20)。
    depth: u32,
}

/// ピクセルシェーダーの版。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Profile {
    /// ps_2_0。
    #[default]
    Two,
    /// ps_2_x (流れの命令と述語と標本は `extended` が見る)。
    Extended,
}

impl Profile {
    /// 一時レジスタの最後の番号。
    ///
    /// # 契約
    /// - 後: ps_2_x は 31、ps_2_0 は 11 @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    const fn last_temp(self) -> u32 {
        match self {
            Profile::Two => 11,
            Profile::Extended => 31,
        }
    }

    /// 誤りの文に出る版の名前。
    ///
    /// # 契約
    /// - 後: 版の名前 @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    const fn target(self) -> &'static str {
        match self {
            Profile::Two => "ps_2_0",
            Profile::Extended => "ps_2_x",
        }
    }

    /// 使える算術の命令の枠。
    ///
    /// # 契約
    /// - 後: ps_2_x は 512、ps_2_0 は 64 @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    const fn most_arithmetic(self) -> u32 {
        match self {
            Profile::Two => 64,
            Profile::Extended => 512,
        }
    }
}

/// 深さ (oDepth) へ書く決まり。
///
/// # 契約
/// - 拒む: 一つの成分を並べた元の mov で全ての成分を書く形でなければ `None`
/// - 後: 誤りは無い @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
fn write_depth(opcode: u32, target: Target, sources: &[Source]) -> Option<Vec<Fault>> {
    let scalar = opcode == MOV && target.register.index == 0 && target.mask == 15 && !target.saturate;
    (scalar && sources.iter().all(Source::replicated)).then(Vec::new)
}

/// 検査している ps_2_0 と ps_2_x のシェーダー。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Pixel20 {
    /// 版。
    pub profile: Profile,
    /// 一時レジスタ。
    temps: [Temp; 32],
    /// 宣言した座標 t の成分。
    coordinates: [u32; 8],
    /// 宣言した色 v の成分。
    colors: [u32; 2],
    /// 標本化ごとの、座標の成分 (宣言していなければ 0)。
    samplers: [u32; 16],
    /// def の決めた定数の集まり。
    constants: u32,
    /// 色 (oC0) を書いたか。
    output: bool,
    /// 使った算術の命令の枠。
    arithmetic: u32,
    /// 標本の命令の数。
    samples: u32,
    /// 宣言と定義でない命令があったか。
    body: bool,
    /// 誤った命令の書く先か宣言を、書いたか宣言したことにするか測っていないか。
    doubtful: bool,
}

impl Pixel20 {
    /// まだ命令の無い ps_2_x のシェーダー。
    ///
    /// # 契約
    /// - 後: 版が ps_2_x で、何も書いても宣言してもいない @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    pub(super) fn extended() -> Pixel20 {
        Pixel20 { profile: Profile::Extended, ..Pixel20::default() }
    }

    /// 命令 `opcode` を検査して覚える。
    ///
    /// # 契約
    /// - 後: [`super::Program::instruction`] の答え @test(sake::guests d3d9rule::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32]) -> Step)]
    pub(super) fn instruction(&mut self, opcode: u32, operands: &[u32]) -> Step {
        match (opcode, operands) {
            (DCL | DEF, _) if self.body => {
                self.doubtful = true;
                let (id, text) = if opcode == DEF {
                    (0x17A, "def or dcl instructions must appear before other instructions.")
                } else {
                    (0xD7, "def and dcl instructions must appear before other instructions.")
                };
                Step::fault(Fault::new(id, text.to_owned()))
            }
            (DCL, [usage, register]) => self.declare(*usage, *register),
            (DEF, [register, _, _, _, _]) => self.define(*register),
            (SUB | TEXLDL | IF | ENDIF | CALL | LOOP | RET | ENDLOOP | LABEL, _) => {
                (self.body, self.doubtful) = (true, true);
                Step::fault(Fault::new(0xBE, "Instruction not supported by version ps_2_0 pixel shader.".to_owned()))
            }
            (LIT, _) => Step::Stop(Fault::new(0x006, "Unrecognized instruction. Aborting pixel shader validation.".to_owned())),
            (TEXLD, _) => {
                self.body = true;
                self.sample(operands).absent(Absent::Declined, Step::Unmeasured)
            }
            _ => {
                self.body = true;
                self.compute(opcode, operands).absent(Absent::Declined, Step::Unmeasured)
            }
        }
    }

    /// 種類 `file` の宣言した成分の表。座標・色・標本化の他は空。
    ///
    /// # 契約
    /// - 後: 座標なら 8 個、色なら 2 個、標本化なら 16 個 @test(every_broken_rule_is_not_valid)
    #[flux_rs::spec(fn(&mut Self, File) -> &mut [u32])]
    const fn declared(&mut self, file: File) -> &mut [u32] {
        match file {
            File::Address => &mut self.coordinates,
            File::Input => &mut self.colors,
            File::Sampler => &mut self.samplers,
            File::Temp | File::Constant | File::Raster | File::Color | File::Texcoord | File::Integer | File::Pixel | File::Depth | File::Boolean | File::Misc => &mut [],
        }
    }

    /// 宣言 (dcl) を覚える。
    ///
    /// # 契約
    /// - 後: 座標 t・色 v・標本化 s の宣言を覚える。無い番号の t と、二度目の宣言はその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows) @test(every_broken_rule_is_not_valid)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Step)]
    fn declare(&mut self, usage: u32, word: u32) -> Step {
        let Some(Target { register, mask, saturate: false }) = Target::from_word(word) else {
            return Step::Unmeasured;
        };
        let Ok(at) = usize::try_from(register.index) else {
            return Step::Unmeasured;
        };
        let (name, components) = match (register.file, usage) {
            (File::Address, 0x8000_0000) => ("t", mask),
            (File::Input, 0x8000_0000) => ("v", mask),
            (File::Sampler, 0x9000_0000) if mask == 15 => ("s", 3),
            (File::Sampler, 0x9800_0000 | 0xA000_0000) if mask == 15 => ("s", 7),
            _ => return Step::Unmeasured,
        };
        let Some(slot) = self.declared(register.file).get_mut(at) else {
            let text = format!("Invalid register number: {at}. Max allowed for t# register is 7.");
            return if register.file == File::Address { Step::fault(Fault::new(0xDA, text)) } else { Step::Unmeasured };
        };
        let before = *slot;
        if before == 0 {
            *slot = components;
            return Step::fits(true);
        }
        if before != components {
            return Step::Unmeasured;
        }
        Step::fault(Fault::new(0xDB, format!("Register {name}{at} has already been declared.")))
    }

    /// 定数の定義 (def) を覚える。
    ///
    /// # 契約
    /// - 後: 二度目の番号ならその誤り、c0 から c31 の外は `Unmeasured` @test(sake::guests d3d9rule::the_default_host_matches_windows) @test(every_broken_rule_is_not_valid)
    #[flux_rs::spec(fn(&mut Self, u32) -> Step)]
    fn define(&mut self, word: u32) -> Step {
        let index = word & 0x1F;
        if word & 0xFFFF_FFE0 != 0xA00F_0000 {
            return Step::Unmeasured;
        }
        if self.constants >> index & 1 != 0 {
            return Step::fault(Fault::new(0x24E, format!("c{index} already def'd in the shader. ")));
        }
        self.constants |= 1 << index;
        Step::fits(true)
    }

    /// 元 `source` を読む決まり。
    ///
    /// # 契約
    /// - 拒む: 規則を持たない種類か、報告の書き方を測っていなければ `None`
    /// - 後: 番号が範囲の外か、読めない成分か、読めない種類ならその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    fn reads(&self, source: &Source, reads: Reads, mask: u32, position: Option<&'static str>) -> Option<Vec<Fault>> {
        let index = source.register.index;
        let at = usize::try_from(index).ok()?;
        let (held, most) = match source.register.file {
            File::Temp => (self.temps.get(at).map(|temp| temp.written).filter(|_| index <= self.profile.last_temp()), self.profile.last_temp()),
            File::Input => (self.colors.get(at).copied(), 1),
            File::Constant => ((index < 32).then_some(15), 31),
            File::Address => (Some(*self.coordinates.get(at)?), 7),
            File::Pixel => return Some(vec![Fault::new(0xC7, format!("{} Invalid source register type for instruction.", position?))]),
            File::Raster | File::Color | File::Texcoord | File::Integer | File::Depth | File::Sampler | File::Boolean | File::Misc => return None,
        };
        let Some(held) = held else {
            return Some(vec![Fault::new(0xC8, format!("{} Invalid register number: {index}. Max allowed for this type is {most}.", position?))]);
        };
        // ps_2_x は書いていない一時レジスタを報告しない (single_ps20)。
        let unchecked = self.profile == Profile::Extended && source.register.file == File::Temp;
        let missing = source.components(reads.places(mask)) & !held;
        if missing == 0 || unchecked {
            return Some(Vec::new());
        }
        if self.doubtful || matches!(reads, Reads::Within(_)) {
            return None;
        }
        let (plural, list) = (plural(missing), starred(NAMES, missing));
        Some(vec![match source.register.file {
            File::Address | File::Input => {
                let name = if source.register.file == File::Address { 't' } else { 'v' };
                Fault::new(0x222, format!("Component{plural} of register {name}{index} being read, but not declared. v# and t# registers must be declared using a dcl statement (down to the component level) in {}. Undeclared component{plural}(*) being read: {list}", self.profile.target()))
            }
            File::Temp | File::Constant | File::Raster | File::Color | File::Texcoord | File::Integer | File::Pixel | File::Depth | File::Sampler | File::Boolean | File::Misc => Fault::new(0xCC, format!("Read of uninitialized component{plural}(*) in r{index}: {list}")),
        }])
    }

    /// 一時レジスタへ書く決まり。
    ///
    /// # 契約
    /// - 拒む: 一時レジスタでなければ `None`
    /// - 後: 書いた成分と深さを覚え、番号が範囲の外ならその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Target, u32) -> Option<Vec<Fault>>)]
    pub(super) fn write(&mut self, target: Target, depth: u32) -> Option<Vec<Fault>> {
        let index = target.register.index;
        if target.register.file != File::Temp {
            return None;
        }
        let last = self.profile.last_temp();
        let Some(temp) = usize::try_from(index).ok().filter(|_| index <= last).and_then(|at| self.temps.get_mut(at)) else {
            return Some(vec![Fault::new(0xCF, format!("Invalid destination register number: {index}. Max allowed for this register type is {last}."))]);
        };
        *temp = Temp { written: temp.written | target.mask, depth: temp.depth.max(depth) };
        Some(Vec::new())
    }

    /// 色 (oC0) へ書く決まり。
    ///
    /// # 契約
    /// - 拒む: oC0 でないか、測っていない書き方なら `None`
    /// - 後: mov でなければ書いたことにしない誤り。一部の成分・飽和・入れ替えた元はその誤りで、書いたことになる @test(sake::guests d3d9rule::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, Target, &[Source]) -> Option<Vec<Fault>>)]
    fn write_color(&mut self, opcode: u32, target: Target, sources: &[Source]) -> Option<Vec<Fault>> {
        if target.register.index != 0 || sources.iter().any(|source| source.negated) {
            return None;
        }
        let wrong = [
            (opcode != MOV, 0x196, "oCn registers may only be written using the mov instruction."),
            (target.mask != 15, 0x19A, "Write to oCn register must use full writemask (equivalent to not specifying writemask at all)."),
            (target.saturate, 0x200, "Write to oCn register cannot use _sat instruction modifier."),
            (opcode == MOV && !sources.iter().all(Source::straight), 0x198, "Source parameter for instruction writing to oCn cannot use swizzles."),
        ];
        let mut faults = Vec::new();
        for (broken, id, text) in wrong {
            if broken {
                faults.push(Fault::new(id, text.to_owned()));
            }
        }
        if faults.len() > 1 {
            return None;
        }
        // ps_2_x は mov でない書き込みも書いたことにする (output_ps20)。
        self.output |= opcode == MOV || self.profile == Profile::Extended;
        Some(faults)
    }

    /// 終わりの決まり。
    ///
    /// # 契約
    /// - 後: 色を書いていないか、枠の数の限りを超えればその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    pub(super) fn finish(&self) -> Step {
        let (arithmetic, samples, target) = (self.arithmetic, self.samples, self.profile.target());
        let most = self.profile.most_arithmetic();
        let rule = |broken: bool, fault: Fault| if broken { vec![fault] } else { Vec::new() };
        let output = rule(!self.output, Fault::shader(0x195, "Pixel shader must minimally write to oC0 (with a mov instruction).".to_owned()));
        let long = rule(arithmetic > most, Fault::limit(Place::Shader, 0x260, format!("Compiled shader code uses too many arithmetic instruction slots ({arithmetic}). Max. allowed by the target ({target}) is {most}.")));
        if self.profile == Profile::Two {
            let sampled = rule(samples > MOST_SAMPLES, Fault::limit(Place::Shader, 0xE9, format!("Compiled shader code has has many operations that use the texture unit ({samples}). Max. allowed by the target ({target}) is {MOST_SAMPLES}.")));
            return Step::gather(vec![output, long, sampled]);
        }
        let all = arithmetic.saturating_add(samples);
        // ps_2_x の標本だけの限りは測っていない。
        if samples > MOST_SAMPLES || (all > most && arithmetic <= most) {
            return Step::Unmeasured;
        }
        let mut long = long;
        long.extend(rule(all > most, Fault::limit(Place::Shader, 0x261, format!("Compiled shader code uses too many instruction slots ({all}). Max. allowed by the target ({target}) is {most}."))));
        Step::gather(vec![output, long])
    }
}
