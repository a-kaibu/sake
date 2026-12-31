//! 頂点シェーダー vs_3_0 の、流れの命令の無い列の決まり (Windows 実機 guest/d3d9sm3.golden)。
//!
//! 2.0 と違い、出力は宣言した o# に書き、誤りの番号と文も違う。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use super::registers::{File, Register, starred};
use super::{COMMENT, DCL, DEF, DEFI, Fault, Step};

mod arithmetic;
mod declare;
mod operand;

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

/// 検査している vs_3_0。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Vertex3 {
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
}

impl Vertex3 {
    /// まだ命令の無いシェーダー。
    ///
    /// # 契約
    /// - 後: 何も書いても宣言してもいない @test(sake::guests d3d9sm3::the_default_host_matches_windows)
    pub const fn new() -> Vertex3 {
        Vertex3 { inputs: Declared::new(), outputs: Declared::new(), sizes: 0, samplers: 0, constants: Vec::new(), integers: 0, booleans: 0, body: false, doubtful: false, moves: 0, others: 0, wide: false }
    }

    /// 命令 `opcode` を検査して覚える。
    ///
    /// # 契約
    /// - 後: [`super::Program::instruction`] の答え @test(sake::guests d3d9sm3::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32]) -> Step)]
    pub(super) fn instruction(&mut self, opcode: u32, operands: &[u32]) -> Step {
        match (opcode, operands) {
            (DCL, [usage, register]) => self.declare(*usage, *register),
            (DEF, [register, _, _, _, _]) if !self.body => self.define(*register),
            (DEFI, [register, _, _, _, _]) if !self.body => self.define_integer(*register),
            (DEFB, [register, value]) if !self.body => self.define_boolean(*register, *value),
            (DCL | DEF | DEFI | DEFB | COMMENT, _) => Step::Unmeasured,
            (SUB | TEX, _) => Step::Stop(Fault::new(0x128, "Unrecognized instruction. Aborting vertex shader validation.".to_owned())),
            _ => {
                self.body = true;
                if opcode == MOV {
                    self.moves = self.moves.saturating_add(1);
                } else {
                    self.others = self.others.saturating_add(1);
                }
                let rules = self.arithmetic(opcode, operands).map(Step::gather);
                rules.absent(Absent::Declined, Step::Unmeasured)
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
    pub(super) const fn finish(&self) -> Step {
        let bound = self.others.saturating_mul(MOST_COST).saturating_add(self.moves);
        if self.others > 0 && bound > MOST_SLOTS {
            return Step::Unmeasured;
        }
        Step::Go(Vec::new())
    }
}
