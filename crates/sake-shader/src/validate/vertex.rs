//! 頂点シェーダー vs_1_1 と vs_2_0 の決まり (Windows 実機 guest/d3d9rule.golden・guest/d3d9perf.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use super::registers::{File, Source, Target, plural, starred};
use super::{CRS, DCL, DEF, DEFI, Fault, LRP, MacroIds, NRM, POW, Place, Reads, Shape, Step, distinct, macro_faults, parts};
mod flow;
pub use flow::Flow;
mod registers;

/// 頂点シェーダーの版。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Edition {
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
/// 分岐の始まり if。
const IF: u32 = 0x28;
/// 分岐のもう一方 else。
const ELSE: u32 = 0x2A;
/// 分岐の終わり endif。
const ENDIF: u32 = 0x2B;
/// 真偽の定数を決める defb。
const DEFB: u32 = 0x2F;
/// vs_2_0 の分岐の入れ子の限り。
const MOST_IFS: usize = 16;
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
fn out_of_range(index: u32, most: u32) -> Vec<Fault> {
    let text = format!("Invalid reg num: {index} for first source param. Max allowed for this type is {most}.");
    vec![Fault::new(0x2AA, text.clone()), Fault::new(0x169, text)]
}

/// 検査している頂点シェーダー。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Vertex {
    /// 版。
    pub edition: Edition,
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
    pub beyond: bool,
    /// 閉じていない繰り返しと分岐 (内側が後)。
    open: Vec<Flow>,
    /// 分岐の入れ子の一番深い所。
    deepest: usize,
    /// defb の決めた真偽の定数の集まり。
    booleans: u32,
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
    pub const fn new(edition: Edition) -> Vertex {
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
            open: Vec::new(),
            deepest: 0,
            booleans: 0,
            slots: 0,
            body: false,
            doubtful: false,
        }
    }

    /// 命令 `opcode` を検査して覚える。
    ///
    /// # 契約
    /// - 後: [`super::Program::instruction`] の答え @test(sake::guests d3d9rule::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32]) -> Step)]
    pub(super) fn instruction(&mut self, opcode: u32, operands: &[u32]) -> Step {
        match (opcode, operands) {
            (DEFI, _) if self.edition == Edition::One => Step::fault(Fault::new(0x13A, "Instruction not supported by version vs_1_1 shader.".to_owned())),
            (DCL | DEF | DEFI | DEFB, _) if self.body => match self.edition {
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
            (DEFB, [register, value]) if self.edition == Edition::Two => self.define_boolean(*register, *value),
            (IF | ELSE | ENDIF, _) if self.edition == Edition::Two => {
                self.body = true;
                match opcode {
                    IF => self.branch(operands),
                    ELSE => self.otherwise(operands),
                    _ => self.join(operands),
                }
            }
            (REP | ENDREP, _) if self.edition == Edition::Two => {
                self.body = true;
                if opcode == REP { self.open(operands) } else { self.close(operands) }
            }
            (SUB, _) if self.edition == Edition::Two => Step::Stop(Fault::new(0x128, "Unrecognized instruction. Aborting vertex shader validation.".to_owned())),
            _ => {
                self.body = true;
                self.arithmetic(opcode, operands).absent(Absent::Declined, Step::Unmeasured)
            }
        }
    }

    /// 宣言 (dcl) を覚える。
    ///
    /// # 契約
    /// - 後: 番号が範囲の外か、一部の成分だけの宣言か、二度目の宣言か、位置の使い道が二度目ならその誤り。他の二度目の使い道は `Unmeasured` @test(sake::guests d3d9rule::the_default_host_matches_windows) @test(every_broken_rule_is_not_valid)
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

    /// 終わりの決まり。
    ///
    /// # 契約
    /// - 後: 閉じていない繰り返しか、枠の数の限りを超えればその誤り。位置を書かない vs_1_1 は `Unmeasured` @test(sake::guests d3d9rule::the_default_host_matches_windows)
    pub(super) fn finish(&self) -> Step {
        let (id, target, most) = match self.edition {
            Edition::One => (0x264, "vs_1_1", 128),
            Edition::Two => (0x267, "vs_2_0", 256),
        };
        if self.edition == Edition::One && !self.output {
            return Step::Unmeasured;
        }
        let repeating = self.open.contains(&Flow::Repeat);
        let repeat = if repeating {
            vec![Fault::shader(0x38B, "End of shader reached and 'rep' construct was not completed with a 'endrep'. ".to_owned())]
        } else {
            Vec::new()
        };
        let branch = if self.open.iter().any(|flow| *flow != Flow::Repeat) {
            vec![Fault::shader(0x38C, "End of shader reached and 'if' construct was not completed with 'else'/'endif'. ".to_owned())]
        } else {
            Vec::new()
        };
        let deep = if self.deepest > MOST_IFS {
            vec![Fault::limit(Place::Shader, 0x265, "Shader has too much flow control complexity for the target (vs_2_0). ".to_owned())]
        } else {
            Vec::new()
        };
        let long = if self.slots > most {
            vec![Fault::limit(Place::Shader, id, format!("Compiled shader code uses too many instruction slots ({}). Max. allowed by the target ({target}) is {most}.", self.slots))]
        } else {
            Vec::new()
        };
        Step::gather(vec![repeat, branch, deep, long])
    }
}
