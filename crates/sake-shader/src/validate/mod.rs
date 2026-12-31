//! シェーダーの語の列の規則: 命令一つずつが版の決まりに合うか、合わなければ何と報告するか。
//!
//! 誤りの番号と文は Windows 実機 (guest/d3d9perf.golden・guest/d3d9rule.golden) で測ったもの。測っていない誤りと、
//! 一つの命令が二つ以上の決まりを破ったとき (報告の順を測っていない) は [`Step::Unmeasured`]。

mod pixel;
mod pixel11;
mod registers;
mod vertex;
mod sm3;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_save::Save;
use self::registers::{File, Register, Source, Target};
mod macros;
mod flow_words;
use flow_words::{CALL, ENDIF, ENDLOOP, IF, LABEL, LOOP, LOOP_COUNTER, RET};
use macros::{address_component, LRP, POW, CRS, NRM, MacroIds, macro_faults, distinct};
mod program;
pub use program::Program;

/// シェーダーの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 頂点。
    Vertex,
    /// ピクセル。
    Pixel,
}

impl Stage {
    /// 元の番号 `index` が `most` を超えた誤り。頂点は二つ、ピクセルは一つの番号で報告する。
    ///
    /// # 契約
    /// - 後: 段ごとの誤り @test(sake::guests d3d9ps3::the_default_host_matches_windows)
    fn out_of_range(self, index: u32, place: &str, most: u32) -> Vec<Fault> {
        let text = format!("Invalid reg num: {index} for {place} source param. Max allowed for this type is {most}.");
        match self {
            Stage::Vertex => vec![Fault::new(0x2AB, text.clone()), Fault::new(0x2AF, text)],
            Stage::Pixel => vec![Fault::new(0x167, text)],
        }
    }

    /// 段ごとの値。頂点なら `vertex`、ピクセルなら `pixel`。
    ///
    /// # 契約
    /// - 後: 段に合う方 @test(sake::guests d3d9ps3::the_default_host_matches_windows)
    #[must_use]
    pub const fn pick<T: Copy>(self, vertex: T, pixel: T) -> T {
        match self {
            Stage::Vertex => vertex,
            Stage::Pixel => pixel,
        }
    }

    /// 版の語 `word` の段。
    ///
    /// # 契約
    /// - 拒む: シェーダーの版の語でなければ `None`
    /// - 後: 上の 16 ビットが 0xFFFE なら頂点、0xFFFF ならピクセル @kani(d3d9_shader_versions)
    #[must_use]
    pub const fn from_word(word: u32) -> Option<Stage> {
        match word >> 16 {
            0xFFFE => Some(Stage::Vertex),
            0xFFFF => Some(Stage::Pixel),
            _ => None,
        }
    }
}

/// 規則を持つシェーダーの版。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// vs_1_1。
    Vertex11,
    /// vs_2_0。
    Vertex20,
    /// vs_3_0。
    Vertex30,
    /// ps_3_0。
    Pixel30,
    /// ps_1_1。
    Pixel11,
    /// ps_2_0。
    Pixel20,
}

/// 版の語の分け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Version {
    /// 規則を持つ版。
    Known(Model),
    /// Direct3D 9 に無いピクセルシェーダーの版。
    AbsentPixel {
        /// 大きいほうの番号。
        major: u32,
        /// 小さいほうの番号。
        minor: u32,
    },
}

/// 版の語 `word` を分ける。
///
/// # 契約
/// - 拒む: 規則も誤りも測っていない版なら `None`
/// - 後: 規則を持つ版か、Direct3D 9 に無い (大きいほうの番号が 3 を超える) ピクセルシェーダーの版 @test(sake::guests d3d9perf::the_default_host_matches_windows) @kani(d3d9_shader_versions)
#[must_use]
pub const fn version(word: u32) -> Option<Version> {
    match word {
        0xFFFE_0101 => Some(Version::Known(Model::Vertex11)),
        0xFFFE_0200 => Some(Version::Known(Model::Vertex20)),
        0xFFFE_0300 => Some(Version::Known(Model::Vertex30)),
        0xFFFF_0300 => Some(Version::Known(Model::Pixel30)),
        0xFFFF_0101 => Some(Version::Known(Model::Pixel11)),
        0xFFFF_0200 => Some(Version::Known(Model::Pixel20)),
        _ if word >> 16 == 0xFFFF && word >> 8 & 0xFF > 3 => Some(Version::AbsentPixel { major: word >> 8 & 0xFF, minor: word & 0xFF }),
        _ => None,
    }
}

/// 命令の語 `head` の後に続く語の数。
///
/// # 契約
/// - 拒む: 規則を持たない命令か、測っていない印のある語なら `None`
/// - 後: コメントなら語に書いた長さ。版 2.0 と 3.0 は語に書いた数、版 1.1 は命令ごとに決まった数 @test(the_operand_counts_follow_the_version) @kani(d3d9_operand_counts)
#[must_use]
pub const fn operands(model: Model, head: u32) -> Option<u32> {
    if head & 0x8000_FFFF == COMMENT {
        return Some(head >> 16);
    }
    match model {
        Model::Vertex20 | Model::Pixel20 if head & 0xF0FF_0000 == 0 => Some(head >> 24),
        Model::Vertex30 if head & reserved(Stage::Vertex, head & 0xFFFF) == 0 => Some(head >> 24 & 0xF),
        Model::Pixel30 if head & reserved(Stage::Pixel, head & 0xFFFF) == 0 => Some(head >> 24 & 0xF),
        Model::Vertex20 | Model::Vertex30 | Model::Pixel20 | Model::Pixel30 => None,
        Model::Vertex11 => match head {
            DEF | DEFI => Some(5),
            DCL | 0x01 | 0x06 | 0x07 | 0x0E | 0x0F => Some(2),
            0x02 | 0x05 | 0x08..=0x0D => Some(3),
            0x04 => Some(4),
            _ => None,
        },
        Model::Pixel11 => match head {
            DEF => Some(5),
            pixel11::TEX => Some(1),
            0x01 => Some(2),
            0x02 | 0x03 | 0x05 | 0x08 => Some(3),
            _ => None,
        },
    }
}

/// 3.0 の命令 `opcode` の語で 0 のビット。比較の命令は比較の種類を持ち、算術の命令は述語の印を持てる。
const fn reserved(stage: Stage, opcode: u32) -> u32 {
    match opcode {
        // ピクセルの texld は投影と偏りを持てる。
        0x42 if matches!(stage, Stage::Pixel) => 0xE0FC_0000,
        0x29 | 0x2D | 0x5E => 0xF0F8_0000,
        0x19..=0x1F | 0x26..=0x28 | 0x2A..=0x2C | 0x2F | 0x30 | 0x51 | 0x60 => 0xF0FF_0000,
        _ => 0xE0FF_0000,
    }
}
/// コメントの命令。
const COMMENT: u32 = 0xFFFE;
/// 宣言の命令 dcl。
const DCL: u32 = 0x1F;
/// 整数の定数を決める命令 defi。
const DEFI: u32 = 0x30;
/// 定数を決める命令 def。
const DEF: u32 = 0x51;

/// 報告の指す場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// 命令。
    Instruction,
    /// 命令の語の中 (命令のファイルの名前と行は渡らない)。
    Word,
    /// シェーダー全体。
    Shader,
}

/// 一つの誤りの報告。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    /// 場所。
    pub place: Place,
    /// 版の限りを超えた誤りか。
    pub limit: bool,
    /// 誤りの番号。
    pub id: u32,
    /// 文。
    pub text: String,
}

impl Fault {
    /// 命令の誤り。
    ///
    /// # 契約
    /// - 後: 場所が命令で、限りでない誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    const fn new(id: u32, text: String) -> Fault {
        Fault { place: Place::Instruction, limit: false, id, text }
    }

    /// 版の限りを超えた、場所 `place` の誤り。
    ///
    /// # 契約
    /// - 後: 限りの誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    const fn limit(place: Place, id: u32, text: String) -> Fault {
        Fault { place, limit: true, id, text }
    }

    /// シェーダー全体の誤り。
    ///
    /// # 契約
    /// - 後: 場所がシェーダー全体で、限りでない誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    const fn shader(id: u32, text: String) -> Fault {
        Fault { place: Place::Shader, limit: false, id, text }
    }
}

/// 一つの命令か終わりの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// 検査を続ける。誤りがあれば報告する (順に)。
    Go(Vec<Fault>),
    /// 誤りを報告して検査をやめる。
    Stop(Fault),
    /// 規則を測っていない。
    Unmeasured,
}

impl Step {
    /// 決まりに合うなら誤り無し、合わなければ測っていない。
    ///
    /// # 契約
    /// - 後: `fits` なら空の `Go`、違えば `Unmeasured` @test(every_broken_rule_is_not_valid)
    const fn fits(fits: bool) -> Step {
        if fits { Step::Go(Vec::new()) } else { Step::Unmeasured }
    }

    /// 一つの誤りを報告して続ける。
    fn fault(fault: Fault) -> Step {
        Step::Go(vec![fault])
    }

    /// 決まりごとの誤り `rules` をまとめる。
    ///
    /// # 契約
    /// - 後: 破った決まりが二つ以上なら (報告の順を測っていないので) `Unmeasured`、他は破った決まりの誤りの全て @test(one_instruction_reports_one_rule)
    fn gather(rules: Vec<Vec<Fault>>) -> Step {
        let mut broken = rules.into_iter().filter(|faults| !faults.is_empty());
        match (broken.next(), broken.next()) {
            (None, _) => Step::Go(Vec::new()),
            (Some(faults), None) => Step::Go(faults),
            (Some(_), Some(_)) => Step::Unmeasured,
        }
    }
}

/// 命令の読む元の成分の決まり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reads {
    /// 書く成分と同じ位置。
    Same,
    /// 四つを同じ成分にした一つ。
    Scalar,
    /// 初めの三つ。
    Three,
    /// 四つ全て。
    Four,
    /// この集まりの中の、書く成分ごとに違う位置。全てを読めれば誤りにならず、読めない成分があるときの報告は測っていない。
    Within(u32),
}

impl Reads {
    /// 書く成分が `mask` の命令の、元の読む位置の集まり。
    ///
    /// # 契約
    /// - 後: 下の 4 ビットの集まり @test(the_swizzle_picks_the_read_components)
    const fn places(self, mask: u32) -> u32 {
        match self {
            Reads::Same => mask,
            Reads::Scalar => 8,
            Reads::Three => 7,
            Reads::Four => 15,
            Reads::Within(places) => places,
        }
    }
}

/// 一つの算術の命令の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shape {
    /// 元の数。
    sources: usize,
    /// 元の成分。
    reads: Reads,
    /// 使う命令の枠。
    slots: u32,
}

/// 算術の命令の語 `operands` を、書く先と元に分ける。
///
/// # 契約
/// - 拒む: 元が `count` 個でないか、規則を持たない書き方なら `None`。`addressed` なら相対の番地の元の後に a0 の一つの成分の語が要る
/// - 後: 書く先と `count` 個の元 @test(every_broken_rule_is_not_valid)
fn parts(operands: &[u32], count: usize, addressed: bool) -> Option<(Target, Vec<Source>)> {
    let (&target, mut rest) = operands.split_first()?;
    let mut sources = Vec::with_capacity(count);
    for _ in 0..count {
        let (&word, left) = rest.split_first()?;
        rest = left;
        let source = Source::from_word(word)?;
        if source.relative && addressed {
            let (&by, left) = rest.split_first()?;
            rest = left;
            if !address_component(by) && by != LOOP_COUNTER {
                return None;
            }
        }
        sources.push(source);
    }
    rest.is_empty().then_some((Target::from_word(target)?, sources))
}

