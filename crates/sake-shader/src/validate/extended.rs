//! vs_2_x と ps_2_x の決まり (Windows 実機 guest/d3d9sm2x.golden)。
//!
//! 宣言と計算の決まりは 2.0 の検査が持ち、流れの命令、述語、2.x の命令をここで見る。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::blocks::Blocks;
use super::defines::Defines;
use super::pixel::Pixel20;
use super::registers::{File, Target};
use super::vertex::{Edition, Vertex};
use super::{COMMENT, DCL, DEF, DEFI, Dialect, Fault, Stage, Step};

mod control;
mod predicate;
mod quirks;

/// 定数を決める命令 defb。
const DEFB: u32 = 0x2F;
/// 述語の付いた命令の語の印。
const PREDICATED: u32 = 0x1000_0000;
/// ラベルの命令。
const LABEL: u32 = 0x1E;
/// 述語を書く setp。
const SETP: u32 = 0x5E;
/// 写す mov。
const MOV: u32 = 0x01;

/// 段ごとの 2.0 の検査。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Base {
    /// 頂点。
    Vertex(Vertex),
    /// ピクセル。
    Pixel(Pixel20),
}

/// 検査している vs_2_x か ps_2_x のシェーダー。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Shader2x {
    /// 2.0 の決まり。
    base: Base,
    /// 繰り返し、分岐、呼び出し。
    blocks: Blocks,
    /// defi と defb の決めた定数。
    defines: Defines,
    /// setp の書いた p0 の成分。
    predicate: u32,
    /// 分岐の命令より前の静的な分岐の一番深い所。
    deepest: usize,
    /// 枠の数を測っていない流れの命令と述語の命令の数。
    unpriced: u32,
    /// 宣言と定義でない命令があったか。
    body: bool,
}

impl Shader2x {
    /// 段 `stage` の、まだ命令の無いシェーダー。
    ///
    /// # 契約
    /// - 後: 何も書いても宣言してもいない @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    pub fn new(stage: Stage) -> Shader2x {
        let (base, dialect) = match stage {
            Stage::Vertex => (Base::Vertex(Vertex::new(Edition::Extended)), Dialect::Vertex2x),
            Stage::Pixel => (Base::Pixel(Pixel20::extended()), Dialect::Pixel2x),
        };
        Shader2x { base, blocks: Blocks::new(dialect), defines: Defines::default(), predicate: 0, deepest: 0, unpriced: 0, body: false }
    }

    /// 段。
    ///
    /// # 契約
    /// - 後: 作ったときの段 @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    pub(super) const fn stage(&self) -> Stage {
        match self.base {
            Base::Vertex(_) => Stage::Vertex,
            Base::Pixel(_) => Stage::Pixel,
        }
    }

    /// 装置の持たない定数を読んだか。
    ///
    /// # 契約
    /// - 後: 頂点の c255 を超える定数を読めば真 @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    pub(super) const fn beyond_device(&self) -> bool {
        match &self.base {
            Base::Vertex(vertex) => vertex.beyond,
            Base::Pixel(_) => false,
        }
    }

    /// 命令 `head` を検査して覚える。
    ///
    /// # 契約
    /// - 後: [`super::Program::instruction`] の答え @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32]) -> Step)]
    pub(super) fn instruction(&mut self, head: u32, operands: &[u32]) -> Step {
        let opcode = head & 0xFFFF;
        if self.blocks.returned() && opcode != LABEL {
            let id = self.blocks.dialect.pick([0x373, 0x371, 0x372, 0x1F3]);
            return Step::Stop(Fault::new(id, "A 'ret' instruction must be followed by either (1) the end of the shader or (2) a 'label' instruction. Aborting shader validation.".to_owned()));
        }
        match (opcode, operands) {
            (DEFI, &[register, _, _, _, _]) if !self.body => self.defines.define_integer(register),
            (DEFB, &[register, value]) if !self.body => self.defines.define_boolean(register, value),
            (DEFI | DEFB, _) if self.stage() == Stage::Vertex => self.declaration(opcode, operands),
            (DEFI | DEFB | COMMENT, _) => Step::Unmeasured,
            (DCL | DEF, _) => self.declaration(opcode, operands),
            _ => self.code(head, operands),
        }
    }

    /// 宣言と定数の定義。
    fn declaration(&mut self, opcode: u32, operands: &[u32]) -> Step {
        let late = self.body && opcode == DCL;
        let named = operands.get(1).and_then(|&word| Target::from_word(word)).map(|target| target.register.file);
        let step = match &mut self.base {
            Base::Vertex(vertex) => vertex.instruction(opcode, operands),
            Base::Pixel(pixel) => pixel.instruction(opcode, operands),
        };
        // 命令の後の、入力でない宣言は二つの誤りになる (texldl・vpos)。
        let Step::Go(mut faults) = step else {
            return step;
        };
        match (late, named, self.stage()) {
            (true, Some(File::Sampler), Stage::Vertex) => faults.push(Fault::new(0x272, "Invalid register type for dcl.  Must be input register (v#).".to_owned())),
            (true, Some(File::Misc), Stage::Pixel) => faults.push(Fault::new(0xD9, "Invalid register type for dcl.  Must be t#, v# or s#.".to_owned())),
            _ => {}
        }
        Step::Go(faults)
    }

    /// 宣言と定義でない命令。
    fn code(&mut self, head: u32, operands: &[u32]) -> Step {
        self.body = true;
        match &mut self.base {
            Base::Vertex(vertex) => vertex.begin(),
            Base::Pixel(pixel) => pixel.begin(),
        }
        if let Some(step) = self.refused(head & 0xFFFF) {
            return step;
        }
        match head & 0xFFFF {
            0x19..=0x1E | 0x26..=0x2D | 0x60 => self.control(head, operands),
            SETP => self.compare(operands),
            _ if head & PREDICATED != 0 => self.predicated(head, operands),
            _ => self.operate(head, operands, false),
        }
    }

    /// 述語の付かない形にした命令。`predicated` なら述語が付いていた。
    fn operate(&mut self, head: u32, operands: &[u32], predicated: bool) -> Step {
        let opcode = head & 0xFFFF;
        if let Some(step) = self.quirk(opcode, operands) {
            return step;
        }
        let looped = self.blocks.counting();
        let (step, sampled) = match &mut self.base {
            Base::Vertex(vertex) => {
                vertex.looped = looped;
                (vertex.instruction(opcode, operands), false)
            }
            Base::Pixel(pixel) if matches!(opcode, 0x41 | 0x42 | 0x5B..=0x5D) => {
                let step = pixel.texture(head, operands).absent(Absent::Declined, Step::Unmeasured);
                (step, dependent(opcode, operands))
            }
            Base::Pixel(pixel) => (pixel.instruction(opcode, operands), false),
        };
        if !sampled || !self.blocks.gradient(predicated) {
            return step;
        }
        // 他の誤りと重なる順は測っていない。
        if step != Step::Go(Vec::new()) {
            return Step::Unmeasured;
        }
        Step::fault(Fault::new(0x436, "texld/texldb/texldp/dsx/dsy instructions with r# as source cannot be used inside dynamic conditional 'if' blocks, dynamic conditional subroutine calls, or rep with break*. ".to_owned()))
    }

    /// 終わりの決まり。
    ///
    /// # 契約
    /// - 後: 2.0 の終わりの誤りと、閉じていない流れ、呼び出し、静的な分岐の深さの誤り @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    pub(super) fn finish(&self) -> Step {
        let (held, slots, most) = match &self.base {
            Base::Vertex(vertex) => (vertex.finish(), vertex.slots(), 256),
            Base::Pixel(pixel) => (pixel.finish(), pixel.slots(), 512),
        };
        // 枠の数を測っていない命令があれば、限りの近くは判定しない。
        if self.unpriced > 0 && slots.saturating_add(self.unpriced.saturating_mul(8)) > most {
            return Step::Unmeasured;
        }
        let (Step::Go(held), Some(flow)) = (held, self.blocks.unclosed()) else {
            return Step::Unmeasured;
        };
        let deep = if self.stage() == Stage::Vertex && self.deepest > 16 {
            vec![Fault::limit(super::Place::Shader, 0x265, "Shader has too much flow control complexity for the target (vs_2_x). ".to_owned())]
        } else {
            Vec::new()
        };
        let mut rules = vec![held, deep];
        rules.extend(flow);
        Step::gather(rules)
    }
}

/// 勾配を使う命令 `opcode` が r# を元にするか (texld・texldp・texldb・dsx・dsy)。
const fn dependent(opcode: u32, operands: &[u32]) -> bool {
    matches!(opcode, 0x42 | 0x5B | 0x5C) && matches!(operands, [_, source, ..] if *source & 0x7000_1800 == 0)
}
