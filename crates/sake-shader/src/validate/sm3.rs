//! vs_3_0 と ps_3_0 の決まり (Windows 実機 guest/d3d9sm3.golden・guest/d3d9sm3flow.golden・guest/d3d9ps3.golden)。
//!
//! 2.0 と違い、誤りの番号と文は段ごとに違う。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use super::registers::{File, Register, starred};
use super::{COMMENT, DCL, DEF, DEFI, Fault, Stage, Step};

mod arithmetic;
mod blocks;
mod flow;
mod labels;
mod predicate;
mod compute;
mod dynamic;
mod pixel;
mod vertex;
mod declare;
mod operand;

/// 述語を持つ命令の印。
const PREDICATED: u32 = 0x1000_0000;
/// label。
const LABEL: u32 = 0x1E;
/// 述語を書く setp。
const SETP: u32 = 0x5E;
/// 写す mov。
const MOV: u32 = 0x01;
/// 引く sub (vs_3_0 の語には無い)。
const SUB: u32 = 0x03;
/// 頂点の texld (vs_3_0 の語には無い)。
const TEX: u32 = 0x42;
/// 真偽の定数を決める defb。
const DEFB: u32 = 0x2F;
/// 装置の持つ命令の枠 (MaxVertexShader30InstructionSlots)。
const MOST_SLOTS: u32 = 32768;
/// 一つの命令の使う枠の上限 (sincos の 8)。
const MOST_COST: u32 = 8;

/// 誤りの文の成分の名前。
const NAMES: [&str; 4] = ["x/0", "y/1", "z/2", "w/3"];
/// ピクセルの誤りの文の成分の名前。
const NAMES_COLOR: [&str; 4] = ["r/x/0", "g/y/1", "b/z/2", "a/w/3"];

/// 宣言したレジスタと、その使い道。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Declared {
    /// レジスタごとの宣言した成分。
    masks: [u32; 16],
    /// 使い道と番号。
    usages: Vec<(u32, u32)>,
}

impl Declared {
    /// まだ何も宣言していない。
    const fn new() -> Declared {
        Declared { masks: [0; 16], usages: Vec::new() }
    }

    /// レジスタ `index` の宣言した成分。
    fn mask(&self, index: u32) -> u32 {
        usize::try_from(index).ok().and_then(|at| self.masks.get(at)).copied().absent(Absent::OutOfRange, 0)
    }
}

/// 検査している 3.0 のシェーダー。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Shader3 {
    /// 段。
    stage: Stage,
    /// 入力の宣言。
    inputs: Declared,
    /// 出力の宣言。
    outputs: Declared,
    /// 点の大きさ (psize) の出力のレジスタの集まり。
    sizes: u32,
    /// 宣言した標本の集まり。
    samplers: u32,
    /// def で決めた定数。
    constants: Vec<u32>,
    /// defi の集まり。
    integers: u32,
    /// defb の集まり。
    booleans: u32,
    /// 宣言と定義でない命令があったか。
    body: bool,
    /// 誤った宣言の後か (宣言したことになるか測っていない)。
    doubtful: bool,
    /// 一つの枠の mov の数。
    moves: u32,
    /// mov でない命令の数。
    others: u32,
    /// 装置の持つ定数の外を、相対の番地でなく読んだか。
    wide: bool,
    /// 繰り返しと分岐と呼び出し。
    blocks: blocks::Blocks,
    /// 宣言した vPos の成分。
    vpos: u32,
    /// vFace を宣言したか。
    vface: bool,
}

impl Shader3 {
    /// まだ命令の無いシェーダー。
    ///
    /// # 契約
    /// - 後: 何も書いても宣言してもいない @test(sake::guests d3d9sm3::the_default_host_matches_windows)
    pub const fn new(stage: Stage) -> Shader3 {
        Shader3 { stage, inputs: Declared::new(), outputs: Declared::new(), sizes: 0, samplers: 0, constants: Vec::new(), integers: 0, booleans: 0, body: false, doubtful: false, moves: 0, others: 0, wide: false, blocks: blocks::Blocks::new(stage), vpos: 0, vface: false }
    }

    /// 段。
    ///
    /// # 契約
    /// - 後: [`Shader3::new`] に渡した段 @test(sake::guests d3d9ps3::the_default_host_matches_windows)
    pub(super) const fn stage(&self) -> Stage {
        self.stage
    }

    /// 命令 `opcode` を検査して覚える。
    ///
    /// # 契約
    /// - 後: [`super::Program::instruction`] の答え @test(sake::guests d3d9sm3::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32]) -> Step)]
    pub(super) fn instruction(&mut self, head: u32, operands: &[u32]) -> Step {
        let opcode = head & 0xFFFF;
        if self.blocks.returned() && opcode != LABEL {
            return Step::Stop(Fault::new(self.stage.pick(0x373, 0x371), "A 'ret' instruction must be followed by either (1) the end of the shader or (2) a 'label' instruction. Aborting shader validation.".to_owned()));
        }
        if self.stage == Stage::Pixel {
            return self.pixel_instruction(head, operands);
        }
        match (opcode, operands) {
            (DCL, [usage, register]) => self.declare(*usage, *register),
            (DEF, [register, _, _, _, _]) if !self.body => self.define(*register),
            (DEFI, [register, _, _, _, _]) if !self.body => self.define_integer(*register),
            (DEFB, [register, value]) if !self.body => self.define_boolean(*register, *value),
            (DCL | DEF | DEFI | DEFB | COMMENT, _) => Step::Unmeasured,
            (SUB | TEX, _) => Step::Stop(Fault::new(0x128, "Unrecognized instruction. Aborting vertex shader validation.".to_owned())),
            (0x19..=0x1E | 0x26..=0x2D | 0x60, _) => {
                self.body = true;
                self.others = self.others.saturating_add(1);
                self.control(opcode, head >> 16 & 0xFF, operands)
            }
            _ => {
                self.body = true;
                if opcode == MOV && head & PREDICATED == 0 {
                    self.moves = self.moves.saturating_add(1);
                } else {
                    self.others = self.others.saturating_add(1);
                }
                let rules = self.arithmetic(head, operands).map(Step::gather);
                rules.absent(Absent::Declined, Step::Unmeasured)
            }
        }
    }

    fn pixel_instruction(&mut self, head: u32, operands: &[u32]) -> Step {
        let opcode = head & 0xFFFF;
        match (opcode, operands) {
            (DCL, [usage, register]) => self.declare_pixel(*usage, *register),
            (DEF, [register, _, _, _, _]) => self.define_pixel(*register),
            (DEFI, [register, _, _, _, _]) if !self.body => self.define_integer(*register),
            (DEFB, [register, value]) if !self.body => self.define_boolean(*register, *value),
            (DCL | DEF | DEFI | DEFB | COMMENT, _) => Step::Unmeasured,
            // slt・sge・lit・dst・sgn・mova・expp・logp は ps_3_0 に無い語。
            (0x0C | 0x0D | 0x10 | 0x11 | 0x22 | 0x2E | 0x4E | 0x4F, _) => Step::Stop(Fault::new(0x006, "Unrecognized instruction. Aborting pixel shader validation.".to_owned())),
            (SUB | 0x50, _) => {
                (self.body, self.doubtful) = (true, true);
                Step::fault(Fault::new(0x206, "Instruction not supported by version ps_3_0 shader.".to_owned()))
            }
            (0x19..=0x1E | 0x26..=0x2D | 0x60, _) => {
                self.body = true;
                self.others = self.others.saturating_add(1);
                self.control(opcode, head >> 16 & 0xFF, operands)
            }
            _ => {
                self.body = true;
                if opcode == MOV && head & PREDICATED == 0 {
                    self.moves = self.moves.saturating_add(1);
                } else {
                    self.others = self.others.saturating_add(1);
                }
                self.compute(head, operands)
            }
        }
    }

    /// 装置が作らないシェーダーか。
    ///
    /// # 契約
    /// - 後: c255 を超える定数を相対の番地でなく読むか、mov だけで装置の命令の枠を超えれば真 @test(sake::guests d3d9sm3::the_default_host_matches_windows)
    pub(super) const fn beyond_device(&self) -> bool {
        self.wide || (self.others == 0 && self.moves > MOST_SLOTS)
    }

    /// 終わりの決まり。
    ///
    /// # 契約
    /// - 後: mov の外の命令を含み、命令の枠を超えうる長さなら (各命令の枠を測っていないので) `Unmeasured` @test(sake::guests d3d9sm3::the_default_host_matches_windows)
    pub(super) fn finish(&self) -> Step {
        let bound = self.others.saturating_mul(MOST_COST).saturating_add(self.moves);
        if self.others > 0 && bound > MOST_SLOTS {
            return Step::Unmeasured;
        }
        let rules = self.blocks.unclosed().map(Step::gather);
        rules.absent(Absent::Declined, Step::Unmeasured)
    }
}
