//! 頂点シェーダー vs_1_1 と vs_2_0 の決まり (Windows 実機 guest/d3d9rule.golden・guest/d3d9perf.golden)。

use super::registers::{File, Source, Target, plural, starred};
use super::{CRS, DCL, DEF, DEFI, Fault, LRP, MacroIds, NRM, POW, Place, Reads, Shape, Step, distinct, macro_faults, parts};

/// 頂点シェーダーの版。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::d3d9) enum Edition {
    /// vs_1_1。
    One,
    /// vs_2_0。
    Two,
}

/// 書く先を a0 にする mova。
const MOVA: u32 = 0x2E;
/// 引く sub。
const SUB: u32 = 0x03;
/// 繰り返しの始まり rep。
const REP: u32 = 0x26;
/// 繰り返しの終わり endrep。
const ENDREP: u32 = 0x27;
/// 写す mov。
const MOV: u32 = 0x01;

/// 誤りの文の成分の名前。
const NAMES: [&str; 4] = ["x/0", "y/1", "z/2", "w/3"];

/// 幾つかの枠を使う命令の誤りの番号。
const MACROS: MacroIds = MacroIds { lrp: 0x1C8, pow: 0x1C7, nrm: 0x1C1, nrm_mask: 0x1C2, crs: 0x1C4, crs_mask: 0x1C6 };

/// vs_1_1 の mov が oFog・oPts に、一つの成分を並べたのでない元を書いた誤りの文。
const MIXED_SCALAR: &str = "When writing to scalar output register, mov instruction must use replicate swizzle on source parameter(s), in order to select single component. i.e. .x | .y | .z | .w (or rgba equivalent)";

impl Edition {
    /// 算術の命令 `opcode` の形。
    ///
    /// # 契約
    /// - 拒む: 規則を持たない命令なら `None`
    /// - 後: 命令の形 @test(sake::guests d3d9rule::the_default_host_matches_windows) @test(the_table_of_operations_matches_the_measured_shaders)
    ///
    /// 篩型で絞らない: 命令の番号はどの値でも (分けるだけ)
    #[flux_rs::spec(fn(Self, u32) -> Option<Shape>)]
    pub(super) const fn shape(self, opcode: u32) -> Option<Shape> {
        let (sources, reads, slots) = match (opcode, self) {
            (MOV, _) => (1, Reads::Same, 1),
            (0x02 | 0x05 | 0x0A..=0x0D, _) => (2, Reads::Same, 1),
            (0x04, _) => (3, Reads::Same, 1),
            (0x06 | 0x07, _) | (0x0E | 0x0F, Edition::Two) => (1, Reads::Scalar, 1),
            (0x0E | 0x0F, Edition::One) => (1, Reads::Scalar, 10),
            (0x08, _) => (2, Reads::Three, 1),
            (0x09, _) => (2, Reads::Four, 1),
            (0x10, Edition::Two) => (1, Reads::Within(15), 3),
            (0x11, Edition::Two) => (2, Reads::Within(15), 1),
            (LRP, Edition::Two) => (3, Reads::Same, 2),
            (0x13 | 0x23 | MOVA, Edition::Two) => (1, Reads::Same, 1),
            (POW, Edition::Two) => (2, Reads::Scalar, 3),
            (CRS, Edition::Two) => (2, Reads::Within(7), 2),
            (NRM, Edition::Two) => (1, Reads::Three, 3),
            _ => return None,
        };
        Some(Shape { sources, reads, slots })
    }

    /// スカラー形の命令の名前。
    ///
    /// # 契約
    /// - 拒む: スカラー形の命令でなければ `None`
    /// - 後: 誤りの文に出る名前 @test(sake::guests d3d9rule::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 命令の番号はどの値でも (分けるだけ)
    #[flux_rs::spec(fn(u32) -> Option<&str>)]
    pub(super) const fn scalar_name(opcode: u32) -> Option<&'static str> {
        match opcode {
            0x06 => Some("rcp"),
            0x07 => Some("rsq"),
            0x0E => Some("exp"),
            0x0F => Some("log"),
            POW => Some("pow"),
            _ => None,
        }
    }
}

/// 一つ目の元の番号 `index` が、種類の最も大きい番号 `most` を超えた誤り。
///
/// # 契約
/// - 後: 同じ文の二つの誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (文に書くだけ)
#[flux_rs::spec(fn(u32, u32) -> Vec<Fault>)]
fn out_of_range(index: u32, most: u32) -> Vec<Fault> {
    let text = format!("Invalid reg num: {index} for first source param. Max allowed for this type is {most}.");
    vec![Fault::new(0x2AA, text.clone()), Fault::new(0x169, text)]
}

/// 検査している頂点シェーダー。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::win::d3d9) struct Vertex {
    /// 版。
    pub(super) edition: Edition,
    /// 一時レジスタごとの、書いた成分 (vs_1_1 だけが読むときに見る)。
    temps: [u32; 12],
    /// 宣言した入力の集まり。
    declared: u32,
    /// 入力ごとの、読める成分。
    inputs: [u32; 16],
    /// 入力の使い道 (使い道、番号)。
    usages: Vec<(u32, u32)>,
    /// defi の決めた整数の定数の集まり。
    integers: u32,
    /// a0 のどれかの成分を書いたか。
    address: bool,
    /// 位置 (oPos) を書いたか。
    output: bool,
    /// 装置の持つ 256 個の外の定数を、相対の番地でなく読んだか。
    pub(super) beyond: bool,
    /// 繰り返しの中か。
    looping: bool,
    /// 使った命令の枠。
    slots: u32,
    /// 宣言と定義でない命令があったか。
    body: bool,
    /// 誤った宣言の入力を、宣言したことにするか測っていないか。
    doubtful: bool,
}

impl Vertex {
    /// まだ命令の無いシェーダー。
    ///
    /// # 契約
    /// - 後: 何も書いても宣言してもいない @test(sake::guests d3d9perf::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない (版だけ)
    #[flux_rs::spec(fn(Edition) -> Self)]
    pub(super) const fn new(edition: Edition) -> Vertex {
        Vertex {
            edition,
            temps: [0; 12],
            declared: 0,
            inputs: [0; 16],
            usages: Vec::new(),
            integers: 0,
            address: false,
            output: false,
            beyond: false,
            looping: false,
            slots: 0,
            body: false,
            doubtful: false,
        }
    }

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
            (DEFI, _) if self.edition == Edition::One => Step::fault(Fault::new(0x13A, "Instruction not supported by version vs_1_1 shader.".to_owned())),
            (DCL | DEF | DEFI, _) if self.body => match self.edition {
                Edition::One => Step::Unmeasured,
                Edition::Two if opcode == DCL => {
                    self.doubtful = true;
                    Step::fault(Fault::new(0x3FC, "def and dcl instructions must appear before other instructions.".to_owned()))
                }
                Edition::Two => Step::fault(Fault::new(0x2DA, "def or dcl instructions must appear before other instructions.".to_owned())),
            },
            (DCL, [usage, register]) => self.declare(*usage, *register),
            // 二度目の番号も報告しない (late_vs20)。
            (DEF, [register, _, _, _, _]) => Step::fits(*register & 0xFFFF_FF00 == 0xA00F_0000),
            (DEFI, [register, _, _, _, _]) => self.define_integer(*register),
            (REP | ENDREP, _) if self.edition == Edition::Two => {
                self.body = true;
                if opcode == REP { self.open(operands) } else { self.close(operands) }
            }
            (SUB, _) if self.edition == Edition::Two => Step::Stop(Fault::new(0x128, "Unrecognized instruction. Aborting vertex shader validation.".to_owned())),
            _ => {
                self.body = true;
                self.arithmetic(opcode, operands).unwrap_or(Step::Unmeasured)
            }
        }
    }

    /// 宣言 (dcl) を覚える。
    ///
    /// # 契約
    /// - 後: 番号が範囲の外か、一部の成分だけの宣言か、二度目の宣言か、位置の使い道が二度目ならその誤り。他の二度目の使い道は `Unmeasured` @test(sake::guests d3d9rule::the_default_host_matches_windows) @test(every_broken_rule_is_not_valid)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Step)]
    fn declare(&mut self, usage: u32, word: u32) -> Step {
        let named = (usage & 0x1F, usage >> 16 & 0xF);
        let Some(Target { register, mask, saturate: false }) = Target::from_word(word) else {
            return Step::Unmeasured;
        };
        if register.file != File::Input || usage & 0xFFF0_FFE0 != 0x8000_0000 || named.0 >= 14 {
            return Step::Unmeasured;
        }
        let Some(slot) = usize::try_from(register.index).ok().and_then(|index| self.inputs.get_mut(index)) else {
            return Step::fault(Fault::new(0x274, format!("Invalid register number: {}. Max allowed for v# register is 15.", register.index)));
        };
        let again = match (self.declared >> register.index & 1 != 0, self.usages.contains(&named)) {
            (false, false) => None,
            (true, false) => Some((0x278, format!("Register v{} has already been declared.", register.index))),
            (false, true) if named.0 == 0 => Some((0x27D, format!("dcl usage: position{} has already been specified.", named.1))),
            (_, true) => return Step::Unmeasured,
        };
        if let Some((id, text)) = again {
            self.doubtful = true;
            return if mask == 15 { Step::fault(Fault::new(id, text)) } else { Step::Unmeasured };
        }
        self.usages.push(named);
        self.declared |= 1 << register.index;
        if mask == 15 {
            *slot = 15;
            return Step::fits(true);
        }
        // vs_1_1 では、一部だけの宣言は無かったことになる (unread_vs11)。
        *slot = if self.edition == Edition::Two { mask } else { 0 };
        Step::fault(Fault::new(0x320, "dcl must specify full writemask in this shader version (same as not specifying mask) for v# registers.".to_owned()))
    }

    /// 整数の定数の定義 (defi) を覚える。
    ///
    /// # 契約
    /// - 後: 番号が範囲の外か二度目ならその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Step)]
    fn define_integer(&mut self, word: u32) -> Step {
        let Some(Target { register, mask: 15, saturate: false }) = Target::from_word(word) else {
            return Step::Unmeasured;
        };
        if register.file != File::Integer {
            return Step::Unmeasured;
        }
        if register.index > 15 {
            return Step::fault(Fault::new(0x3DC, format!("Invalid constant integer (i#) register num: {}. Max allowed is 15.", register.index)));
        }
        if self.integers >> register.index & 1 != 0 {
            return Step::fault(Fault::new(0x257, format!("i{} already def'd in the shader. ", register.index)));
        }
        self.integers |= 1 << register.index;
        Step::fits(true)
    }

    /// 繰り返しの始まり (rep)。
    ///
    /// # 契約
    /// - 後: 繰り返しの中ならやめ、番号が範囲の外なら二つの誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Step)]
    fn open(&mut self, operands: &[u32]) -> Step {
        let &[word] = operands else {
            return Step::Unmeasured;
        };
        let Some(source) = Source::from_word(word).filter(|source| source.register.file == File::Integer && source.straight() && !source.relative && !source.negated) else {
            return Step::Unmeasured;
        };
        if self.looping {
            let text = "Compiled code results in loop nesting depth that exceeds limit of 1 for target (vs_2_0). ".to_owned();
            return Step::Stop(Fault::limit(Place::Instruction, 0x35E, text));
        }
        self.looping = true;
        // rep と endrep で五つの枠を使う (cost_rep_vs20)。endrep の無いシェーダーはどのみち誤り。
        self.slots = self.slots.saturating_add(5);
        let index = source.register.index;
        if index <= 15 {
            return Step::fits(true);
        }
        Step::Go(out_of_range(index, 15))
    }

    /// 繰り返しの終わり (endrep)。
    ///
    /// # 契約
    /// - 後: 繰り返しの中でなければやめる @test(sake::guests d3d9rule::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Step)]
    fn close(&mut self, operands: &[u32]) -> Step {
        if !operands.is_empty() {
            return Step::Unmeasured;
        }
        if !self.looping {
            return Step::Stop(Fault::new(0x346, "'endrep' instruction does not match up to a 'rep'. Aborting shader validation. ".to_owned()));
        }
        self.looping = false;
        Step::fits(true)
    }

    /// 算術の命令。
    ///
    /// # 契約
    /// - 拒む: 規則を持たない命令か書き方なら `None`
    /// - 後: 使った枠と書いた成分を覚え、破った決まりの誤り @test(sake::guests d3d9rule::the_default_host_matches_windows) @test(sake::guests d3d9perf::the_default_host_matches_windows) @test(every_broken_rule_is_not_valid)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中まで覚える (呼び出し元は止まる)
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32]) -> Option<Step>)]
    fn arithmetic(&mut self, opcode: u32, operands: &[u32]) -> Option<Step> {
        let shape = self.edition.shape(opcode)?;
        let (target, sources) = parts(operands, shape.sources, self.edition == Edition::Two)?;
        self.slots = self.slots.saturating_add(shape.slots);
        self.beyond |= sources.iter().any(|source| source.register.file == File::Constant && !source.relative && source.register.index > 255);
        if target.saturate {
            let text = "Reserved bit(s) set in destination parameter token!  Aborting validation.".to_owned();
            let stop = Step::Stop(Fault { place: Place::Word, limit: false, id: 0x133, text });
            return (self.edition == Edition::Two).then_some(stop);
        }
        let [same, mask] = macro_faults(MACROS, opcode, target, &sources);
        let mut rules = vec![same, mask, self.ports(&sources)?, self.scalars(opcode, &sources)?];
        let mut reads = Vec::new();
        for (at, source) in sources.iter().enumerate() {
            reads.extend(self.reads(source, at, shape.reads, target.mask)?);
        }
        rules.push(reads);
        rules.push(self.write(opcode, target, &sources)?);
        Some(Step::gather(rules))
    }

    /// 一つの命令が読む定数と入力の数の決まり。
    ///
    /// # 契約
    /// - 拒む: vs_1_1 で二つ以上の違うものを読むか、相対の番地と別の定数を一緒に読めば `None`
    /// - 後: 二つ以上の違う定数か入力を読めばその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&Self, &[Source]) -> Option<Vec<Fault>>)]
    fn ports(&self, sources: &[Source]) -> Option<Vec<Fault>> {
        let (constants, inputs) = (distinct(sources, |file| file == File::Constant), distinct(sources, |file| file == File::Input));
        let relative = sources.iter().filter(|source| source.relative).count();
        let direct = sources.iter().filter(|source| source.register.file == File::Constant && !source.relative).count();
        if relative > 0 && (direct > 0 || constants > 1) {
            return None;
        }
        match (constants > 1, inputs > 1, self.edition) {
            (false, false, _) => Some(Vec::new()),
            (true, false, Edition::Two) => Some(vec![Fault::new(0x189, format!("{constants} different constant registers (c#) read by instruction.  Max. different constant registers readable per instruction is 1. (There is one exception: this rule does not apply to the SINCOS instruction.)"))]),
            (false, true, Edition::Two) => Some(vec![Fault::new(0x188, format!("{inputs} different input registers (v#) read by instruction.  Max. different input registers readable per instruction is 1. "))]),
            (true, true, _) | (_, _, Edition::One) => None,
        }
    }

    /// 一つの成分を読む命令の元の決まり。
    ///
    /// # 契約
    /// - 拒む: vs_1_1 で破れば `None`、二つの元が破っても (測っていないので) `None`
    /// - 後: 一つの成分を並べたのでない元があればその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&Self, u32, &[Source]) -> Option<Vec<Fault>>)]
    fn scalars(&self, opcode: u32, sources: &[Source]) -> Option<Vec<Fault>> {
        let mixed = sources.iter().filter(|source| !source.replicated()).count();
        match (Edition::scalar_name(opcode), mixed, self.edition) {
            (None, _, _) | (Some(_), 0, _) => Some(Vec::new()),
            (Some(name), 1, Edition::Two) => Some(vec![Fault::new(0x31A, format!("{name} requires replicate swizzle for source parameter(s) in order to select component. i.e. .x | .y | .z | .w (or rgba equivalent)"))]),
            (Some(_), _, _) => None,
        }
    }

    /// `at` 番目の元 `source` を読む決まり。
    ///
    /// # 契約
    /// - 拒む: 規則を持たない種類か番号か、vs_1_1 で書いていない a0 の相対の番地なら `None`
    /// - 後: vs_2_0 で番号が範囲の外の一時レジスタか入力なら二つの誤り。宣言していない入力の成分か、vs_1_1 で書いていない一時レジスタの成分を読めばその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&Self, &Source, usize, Reads, u32) -> Option<Vec<Fault>>)]
    fn reads(&self, source: &Source, at: usize, reads: Reads, mask: u32) -> Option<Vec<Fault>> {
        let index = source.register.index;
        // vs_2_0 は、相対の番地の a0 を書いたかを見ない (relative_vs20)。
        if source.relative && (source.register.file != File::Constant || (self.edition == Edition::One && !self.address)) {
            return None;
        }
        let most = if source.register.file == File::Input { 15 } else { 11 };
        if matches!(source.register.file, File::Input | File::Temp) && index > most {
            return (self.edition == Edition::Two && at == 0).then(|| out_of_range(index, most));
        }
        let place = usize::try_from(index).ok()?;
        let (name, held) = match source.register.file {
            // vs_2_0 は範囲の外の定数と、書いていない一時レジスタを報告しない (texcoord_vs20・unwritten_vs20)。
            File::Constant if self.edition == Edition::Two || index < 256 => return Some(Vec::new()),
            File::Temp if self.edition == Edition::Two => return Some(Vec::new()),
            File::Temp => ("r", *self.temps.get(place)?),
            File::Input => ("v", *self.inputs.get(place)?),
            File::Constant | File::Address | File::Raster | File::Color | File::Texcoord | File::Integer | File::Pixel | File::Depth | File::Sampler => return None,
        };
        let missing = source.components(reads.places(mask)) & !held;
        if missing == 0 {
            return Some(Vec::new());
        }
        if matches!(reads, Reads::Within(_)) || (self.doubtful && source.register.file == File::Input) {
            return None;
        }
        let (plural, list) = (plural(missing), starred(NAMES, missing));
        Some(vec![match self.edition {
            Edition::One => Fault::new(0x146, format!("Read of uninitialized component{plural}(*) in {name}{index}: {list}")),
            Edition::Two => Fault::new(0x2BE, format!("Input register {name}{index} was not declared with a dcl statement.  Attempt to read component{plural}(*): {list}")),
        }])
    }

    /// 書く先の決まり。
    ///
    /// # 契約
    /// - 拒む: 規則を持たない書く先なら `None`
    /// - 後: 書いた成分を覚え、番号が範囲の外か、oFog・oPts の書き方が違えばその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows) @test(sake::guests d3d9perf::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&mut Self, u32, Target, &[Source]) -> Option<Vec<Fault>>)]
    fn write(&mut self, opcode: u32, target: Target, sources: &[Source]) -> Option<Vec<Fault>> {
        let index = target.register.index;
        if (target.register.file == File::Address) != (opcode == MOVA) && !(self.edition == Edition::One && opcode == MOV && target.mask == 1) {
            return None;
        }
        let (most, reported) = match target.register.file {
            File::Temp => (11, true),
            File::Color => (1, true),
            File::Texcoord => (7, true),
            File::Raster if matches!(index, 1 | 2) => return self.write_scalar(opcode, target.mask, sources),
            File::Address | File::Raster => (0, false),
            File::Input | File::Constant | File::Integer | File::Pixel | File::Depth | File::Sampler => return None,
        };
        if index > most {
            let text = format!("Invalid dest reg num: {index}. Max allowed for this reg type is {most}.");
            return (reported && self.edition == Edition::Two).then(|| vec![Fault::new(0x176, text)]);
        }
        self.address |= target.register.file == File::Address;
        self.output |= target.register.file == File::Raster;
        if target.register.file == File::Temp && let Some(slot) = usize::try_from(index).ok().and_then(|at| self.temps.get_mut(at)) {
            *slot |= target.mask;
        }
        Some(Vec::new())
    }

    /// 一つの成分だけの出力 (oFog・oPts) へ書く決まり。
    ///
    /// # 契約
    /// - 拒む: 測っていない書き方なら `None`
    /// - 後: 全ての成分を書かなければその誤り、vs_1_1 の mov で一つの成分を並べたのでない元を書けばその誤り @test(sake::guests d3d9perf::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&Self, u32, u32, &[Source]) -> Option<Vec<Fault>>)]
    fn write_scalar(&self, opcode: u32, mask: u32, sources: &[Source]) -> Option<Vec<Fault>> {
        if mask != 15 {
            let id = if self.edition == Edition::One { 0x1E1 } else { 0x1E3 };
            return Some(vec![Fault::new(id, "Scalar output registers (oFog, oPts) must have full write mask.".to_owned())]);
        }
        match (opcode, sources, self.edition) {
            (MOV, [source], _) if source.replicated() => Some(Vec::new()),
            (MOV, [_], Edition::One) => Some(vec![Fault::new(0x1AE, MIXED_SCALAR.to_owned())]),
            _ => None,
        }
    }

    /// 終わりの決まり。
    ///
    /// # 契約
    /// - 後: 閉じていない繰り返しか、枠の数の限りを超えればその誤り。位置を書かない vs_1_1 は `Unmeasured` @test(sake::guests d3d9rule::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない (覚えたことを見るだけ)
    #[flux_rs::spec(fn(&Self) -> Step)]
    pub(super) fn finish(&self) -> Step {
        let (id, target, most) = match self.edition {
            Edition::One => (0x264, "vs_1_1", 128),
            Edition::Two => (0x267, "vs_2_0", 256),
        };
        if self.edition == Edition::One && !self.output {
            return Step::Unmeasured;
        }
        let open = if self.looping {
            vec![Fault::shader(0x38B, "End of shader reached and 'rep' construct was not completed with a 'endrep'. ".to_owned())]
        } else {
            Vec::new()
        };
        let long = if self.slots > most {
            vec![Fault::limit(Place::Shader, id, format!("Compiled shader code uses too many instruction slots ({}). Max. allowed by the target ({target}) is {most}.", self.slots))]
        } else {
            Vec::new()
        };
        Step::gather(vec![open, long])
    }
}
