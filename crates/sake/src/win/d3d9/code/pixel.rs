//! ピクセルシェーダー ps_2_0 の決まり (Windows 実機 guest/d3d9rule.golden・guest/d3d9perf.golden)。

use super::registers::{File, Source, Target, plural, starred};
use super::vertex::Edition;
use super::{CRS, DCL, DEF, Fault, LRP, MacroIds, NRM, POW, Place, Reads, Shape, Step, distinct, macro_faults, parts};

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
/// 使える算術の命令の枠。
const MOST_ARITHMETIC: u32 = 64;
/// 使える標本の命令。
const MOST_SAMPLES: u32 = 32;

/// 算術の命令 `opcode` の形。
///
/// # 契約
/// - 拒む: 規則を持たない命令なら `None`
/// - 後: 命令の形 @test(sake::guests d3d9rule::the_default_host_matches_windows)
///
/// 篩型で絞らない: 命令の番号はどの値でも (分けるだけ)
#[flux_rs::spec(fn(u32) -> Option<Shape>)]
const fn shape(opcode: u32) -> Option<Shape> {
    let (sources, reads, slots) = match opcode {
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
///
/// 篩型で絞らない: 位置はどの値でも (分けるだけ)
#[flux_rs::spec(fn(usize, usize) -> Option<&str>)]
const fn position(count: usize, at: usize) -> Option<&'static str> {
    match (count, at) {
        (1, 0) => Some("(Source param)"),
        (_, 0) => Some("(First source param)"),
        (_, 1) => Some("(Second source param)"),
        _ => None,
    }
}

/// 一時レジスタの様子。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Temp {
    /// 書いた成分。
    written: u32,
    /// 今までに入った値の、標本の重なりの深さ。書き直しても減らない (rewrite_ps20)。
    depth: u32,
}

/// 検査している ps_2_0 のシェーダー。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::win::d3d9) struct Pixel20 {
    /// 一時レジスタ。
    temps: [Temp; 12],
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
    /// 命令 `opcode` を検査して覚える。
    ///
    /// # 契約
    /// - 後: [`super::Program::instruction`] の答え @test(sake::guests d3d9rule::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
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
            (SUB | TEXLDL, _) => {
                (self.body, self.doubtful) = (true, true);
                Step::fault(Fault::new(0xBE, "Instruction not supported by version ps_2_0 pixel shader.".to_owned()))
            }
            (LIT, _) => Step::Stop(Fault::new(0x006, "Unrecognized instruction. Aborting pixel shader validation.".to_owned())),
            (TEXLD, _) => {
                self.body = true;
                self.sample(operands).unwrap_or(Step::Unmeasured)
            }
            _ => {
                self.body = true;
                self.compute(opcode, operands).unwrap_or(Step::Unmeasured)
            }
        }
    }

    /// 種類 `file` の宣言した成分の表。座標・色・標本化の他は空。
    ///
    /// # 契約
    /// - 後: 座標なら 8 個、色なら 2 個、標本化なら 16 個 @test(every_broken_rule_is_not_valid)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数を受け取らない (種類だけ)
    #[flux_rs::spec(fn(&mut Self, File) -> &mut [u32])]
    const fn declared(&mut self, file: File) -> &mut [u32] {
        match file {
            File::Address => &mut self.coordinates,
            File::Input => &mut self.colors,
            File::Sampler => &mut self.samplers,
            File::Temp | File::Constant | File::Raster | File::Color | File::Texcoord | File::Integer | File::Pixel | File::Depth => &mut [],
        }
    }

    /// 宣言 (dcl) を覚える。
    ///
    /// # 契約
    /// - 後: 座標 t・色 v・標本化 s の宣言を覚える。無い番号の t と、二度目の宣言はその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows) @test(every_broken_rule_is_not_valid)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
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

    /// 算術の命令。
    ///
    /// # 契約
    /// - 拒む: 規則を持たない命令か書き方なら `None`
    /// - 後: 使った枠と書いた成分と標本の深さを覚え、破った決まりの誤り @test(sake::guests d3d9rule::the_default_host_matches_windows) @test(every_broken_rule_is_not_valid)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中まで覚える (呼び出し元は止まる)
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32]) -> Option<Step>)]
    fn compute(&mut self, opcode: u32, operands: &[u32]) -> Option<Step> {
        let shape = shape(opcode)?;
        let (target, sources) = parts(operands, shape.sources, false)?;
        self.arithmetic = self.arithmetic.saturating_add(shape.slots);
        let [same, mask] = macro_faults(MACROS, opcode, target, &sources);
        let mut rules = vec![same, mask, ports(&sources), scalars(opcode, &sources)?];
        let mut reads = Vec::new();
        for (at, source) in sources.iter().enumerate() {
            if source.relative {
                return None;
            }
            reads.extend(self.reads(source, shape.reads, target.mask, position(sources.len(), at))?);
            rules.push(swizzle(source, position(sources.len(), at))?);
        }
        rules.push(reads);
        let depth = sources.iter().map(|source| self.depth(source)).max().unwrap_or(0);
        rules.push(if target.register.file == File::Pixel { self.write_color(opcode, target, &sources)? } else { self.write(target, depth)? });
        Some(Step::gather(rules))
    }

    /// 標本の命令 texld。
    ///
    /// # 契約
    /// - 拒む: 規則を持たない書き方なら `None`
    /// - 後: 標本の数と書いた成分と深さを覚え、破った決まりの誤り @test(sake::guests d3d9rule::the_default_host_matches_windows) @test(every_broken_rule_is_not_valid)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中まで覚える (呼び出し元は止まる)
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Option<Step>)]
    fn sample(&mut self, operands: &[u32]) -> Option<Step> {
        let (target, sources) = parts(operands, 2, false)?;
        let &[coordinate, sampler] = sources.as_slice() else {
            return None;
        };
        let plain = |source: &Source| source.straight() && !source.relative && !source.negated;
        let sampled = sampler.register.file == File::Sampler && plain(&sampler) && plain(&coordinate) && target.mask == 15 && !target.saturate;
        if !sampled || !matches!(coordinate.register.file, File::Temp | File::Address) || target.register.file != File::Temp {
            return None;
        }
        self.samples = self.samples.saturating_add(1);
        let components = *self.samplers.get(usize::try_from(sampler.register.index).ok()?)?;
        let undeclared = if components != 0 {
            Vec::new()
        } else if self.doubtful {
            return None;
        } else {
            vec![Fault::new(0xCB, format!("Sampler register s{} has not been declared.", sampler.register.index))]
        };
        // 宣言の無い標本化の座標の成分は見ない (undeclared_ps20)。
        let read = if components == 0 { Vec::new() } else { self.reads(&coordinate, Reads::Same, components, None)? };
        let depth = self.depth(&coordinate).max(self.depth_of(target.register.index)).saturating_add(1);
        let deep = if depth > DEEPEST {
            let text = "Shader uses texture addressing operations in a dependency chain that is too complex for the target shader model (ps_2_0) to handle.  ";
            vec![Fault::limit(Place::Instruction, 0x1AA, text.to_owned())]
        } else {
            Vec::new()
        };
        let write = self.write(target, depth)?;
        Some(Step::gather(vec![undeclared, read, deep, write]))
    }

    /// 一時レジスタ `index` の標本の深さ。
    ///
    /// # 契約
    /// - 後: 覚えた深さ。無い番号は 0 @test(sake::guests d3d9rule::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32) -> u32)]
    fn depth_of(&self, index: u32) -> u32 {
        usize::try_from(index).ok().and_then(|at| self.temps.get(at)).map_or(0, |temp| temp.depth)
    }

    /// 元 `source` の値の標本の深さ (読む成分によらず、レジスタごと)。
    ///
    /// # 契約
    /// - 後: 一時レジスタなら覚えた深さ、他は 0 @test(sake::guests d3d9rule::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 深さはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, &Source) -> u32)]
    fn depth(&self, source: &Source) -> u32 {
        if source.register.file == File::Temp { self.depth_of(source.register.index) } else { 0 }
    }

    /// 元 `source` を読む決まり。
    ///
    /// # 契約
    /// - 拒む: 規則を持たない種類か、報告の書き方を測っていなければ `None`
    /// - 後: 番号が範囲の外か、読めない成分か、読めない種類ならその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&Self, &Source, Reads, u32, Option<&str>) -> Option<Vec<Fault>>)]
    fn reads(&self, source: &Source, reads: Reads, mask: u32, position: Option<&'static str>) -> Option<Vec<Fault>> {
        let index = source.register.index;
        let at = usize::try_from(index).ok()?;
        let (held, most) = match source.register.file {
            File::Temp => (self.temps.get(at).map(|temp| temp.written), 11),
            File::Input => (self.colors.get(at).copied(), 1),
            File::Constant => ((index < 32).then_some(15), 31),
            File::Address => (Some(*self.coordinates.get(at)?), 7),
            File::Pixel => return Some(vec![Fault::new(0xC7, format!("{} Invalid source register type for instruction.", position?))]),
            File::Raster | File::Color | File::Texcoord | File::Integer | File::Depth | File::Sampler => return None,
        };
        let Some(held) = held else {
            return Some(vec![Fault::new(0xC8, format!("{} Invalid register number: {index}. Max allowed for this type is {most}.", position?))]);
        };
        let missing = source.components(reads.places(mask)) & !held;
        if missing == 0 {
            return Some(Vec::new());
        }
        if self.doubtful || matches!(reads, Reads::Within(_)) {
            return None;
        }
        let (plural, list) = (plural(missing), starred(NAMES, missing));
        Some(vec![match source.register.file {
            File::Address | File::Input => {
                let name = if source.register.file == File::Address { 't' } else { 'v' };
                Fault::new(0x222, format!("Component{plural} of register {name}{index} being read, but not declared. v# and t# registers must be declared using a dcl statement (down to the component level) in ps_2_0. Undeclared component{plural}(*) being read: {list}"))
            }
            File::Temp | File::Constant | File::Raster | File::Color | File::Texcoord | File::Integer | File::Pixel | File::Depth | File::Sampler => Fault::new(0xCC, format!("Read of uninitialized component{plural}(*) in r{index}: {list}")),
        }])
    }

    /// 一時レジスタへ書く決まり。
    ///
    /// # 契約
    /// - 拒む: 一時レジスタでなければ `None`
    /// - 後: 書いた成分と深さを覚え、番号が範囲の外ならその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&mut Self, Target, u32) -> Option<Vec<Fault>>)]
    fn write(&mut self, target: Target, depth: u32) -> Option<Vec<Fault>> {
        let index = target.register.index;
        if target.register.file != File::Temp {
            return None;
        }
        let Some(temp) = usize::try_from(index).ok().and_then(|at| self.temps.get_mut(at)) else {
            return Some(vec![Fault::new(0xCF, format!("Invalid destination register number: {index}. Max allowed for this register type is 11."))]);
        };
        *temp = Temp { written: temp.written | target.mask, depth: temp.depth.max(depth) };
        Some(Vec::new())
    }

    /// 色 (oC0) へ書く決まり。
    ///
    /// # 契約
    /// - 拒む: oC0 でないか、測っていない書き方なら `None`
    /// - 後: mov でなければ書いたことにしない誤り。一部の成分・飽和・入れ替えた元はその誤りで、書いたことになる @test(sake::guests d3d9rule::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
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
        self.output |= opcode == MOV;
        Some(faults)
    }

    /// 終わりの決まり。
    ///
    /// # 契約
    /// - 後: 色を書いていないか、枠の数の限りを超えればその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない (覚えたことを見るだけ)
    #[flux_rs::spec(fn(&Self) -> Step)]
    pub(super) fn finish(&self) -> Step {
        let (arithmetic, samples) = (self.arithmetic, self.samples);
        let rule = |broken: bool, fault: Fault| if broken { vec![fault] } else { Vec::new() };
        Step::gather(vec![
            rule(!self.output, Fault::shader(0x195, "Pixel shader must minimally write to oC0 (with a mov instruction).".to_owned())),
            rule(arithmetic > MOST_ARITHMETIC, Fault::limit(Place::Shader, 0x260, format!("Compiled shader code uses too many arithmetic instruction slots ({arithmetic}). Max. allowed by the target (ps_2_0) is {MOST_ARITHMETIC}."))),
            rule(samples > MOST_SAMPLES, Fault::limit(Place::Shader, 0xE9, format!("Compiled shader code has has many operations that use the texture unit ({samples}). Max. allowed by the target (ps_2_0) is {MOST_SAMPLES}."))),
        ])
    }
}

/// 一つの命令が読む定数と入力の数の決まり。
///
/// # 契約
/// - 後: 二つ以上の違う入力か、二つ以上の違う定数か、三つ以上の定数の元があればその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
#[flux_rs::spec(fn(&[Source]) -> Vec<Fault>)]
fn ports(sources: &[Source]) -> Vec<Fault> {
    let inputs = distinct(sources, |file| matches!(file, File::Address | File::Input));
    let constants = distinct(sources, |file| file == File::Constant);
    let reads = sources.iter().filter(|source| source.register.file == File::Constant).count();
    let mut faults = Vec::new();
    if inputs > 1 {
        faults.push(Fault::new(0xD4, format!("{inputs} different input (v#) or texture (t#) registers read by instruction.  Max. different input/texture registers readable per instruction is 1.")));
    }
    if constants > 1 {
        faults.push(Fault::new(0xD5, format!("{constants} different constant registers (c#) read by instruction.  Max. different constant registers readable per instruction is 1.(There is one exception: this rule does not apply to the SINCOS macro instruction.)")));
    }
    if reads > 2 {
        faults.push(Fault::new(0x40E, format!("{reads} constant registers (c#) read by instruction.  Max. constant registers readable per instruction (even if they are the same) is 2.  This is in addition to the read port limit of 1 for constants, which restricts how many *different* constants can be read. (There is one exception: none of this applies to the SINCOS macro instruction.)")));
    }
    faults
}

/// 一つの成分を読む命令の元の決まり。
///
/// # 契約
/// - 拒む: 報告の書き方を測っていなければ `None`
/// - 後: 一つの成分を並べたのでない元ごとの誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
#[flux_rs::spec(fn(u32, &[Source]) -> Option<Vec<Fault>>)]
fn scalars(opcode: u32, sources: &[Source]) -> Option<Vec<Fault>> {
    if opcode == 0x5A {
        // dp2add の三つ目の元も一つの成分を並べたもの。破ったときの報告は測っていない。
        return sources.get(2).is_some_and(Source::replicated).then(Vec::new);
    }
    let Some(name) = Edition::scalar_name(opcode) else {
        return Some(Vec::new());
    };
    let mut faults = Vec::new();
    for (at, source) in sources.iter().enumerate() {
        if !source.replicated() {
            faults.push(Fault::new(0x1A6, format!("{} {name} requires replicate swizzle for this parameter in order to select component. i.e. .x | .y | .z | .w (or rgba equivalent)", position(sources.len(), at)?)));
        }
    }
    Some(faults)
}

/// 入れ替えの決まり。
///
/// # 契約
/// - 拒む: 報告の書き方を測っていなければ `None`
/// - 後: ps_2_0 の持つ八つの入れ替えの外ならその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
#[flux_rs::spec(fn(&Source, Option<&str>) -> Option<Vec<Fault>>)]
fn swizzle(source: &Source, position: Option<&'static str>) -> Option<Vec<Fault>> {
    // .xyzw・一つの成分・.yzxw・.zxyw・.wzyx。
    if source.straight() || source.replicated() || matches!(source.swizzle, 0xC9 | 0xD2 | 0x1B) {
        return Some(Vec::new());
    }
    Some(vec![Fault::new(0xCA, format!("{} Invalid source selector: {}. The only available source swizzles in this shader version are: .rgba/xyzw (same as not specifying swizzle), .r/x, .g/y, .b/z, .a/w, .gbra/yzxw, .brga/zxyw and .abgr/wzyx. ", position?, source.swizzle_text()))])
}
