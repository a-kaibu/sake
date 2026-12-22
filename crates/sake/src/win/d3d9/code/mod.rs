//! シェーダーの語の列の規則: 命令一つずつが版の決まりに合うか、合わなければ何と報告するか。
//!
//! 誤りの番号と文は Windows 実機 (guest/d3d9perf.golden・guest/d3d9rule.golden) で測ったもの。測っていない誤りと、
//! 一つの命令が二つ以上の決まりを破ったとき (報告の順を測っていない) は [`Step::Unmeasured`]。

mod pixel;
mod pixel11;
mod registers;
mod vertex;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use self::registers::{File, Register, Source, Target};

/// シェーダーの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    /// 頂点。
    Vertex,
    /// ピクセル。
    Pixel,
}

impl Stage {
    /// 版の語 `word` の段。
    ///
    /// # 契約
    /// - 拒む: シェーダーの版の語でなければ `None`
    /// - 後: 上の 16 ビットが 0xFFFE なら頂点、0xFFFF ならピクセル @kani(d3d9_shader_versions)
    ///
    /// 篩型で絞らない: 語はどの値でも (分けるだけ)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    pub(super) const fn from_word(word: u32) -> Option<Stage> {
        match word >> 16 {
            0xFFFE => Some(Stage::Vertex),
            0xFFFF => Some(Stage::Pixel),
            _ => None,
        }
    }
}

/// 規則を持つシェーダーの版。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Model {
    /// vs_1_1。
    Vertex11,
    /// vs_2_0。
    Vertex20,
    /// ps_1_1。
    Pixel11,
    /// ps_2_0。
    Pixel20,
}

/// 版の語の分け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Version {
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
///
/// 篩型で絞らない: 語はどの値でも (分けるだけ)
#[flux_rs::spec(fn(u32) -> Option<Version>)]
pub(super) const fn version(word: u32) -> Option<Version> {
    match word {
        0xFFFE_0101 => Some(Version::Known(Model::Vertex11)),
        0xFFFE_0200 => Some(Version::Known(Model::Vertex20)),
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
/// - 後: コメントなら語に書いた長さ。版 2.0 は語に書いた数、版 1.1 は命令ごとに決まった数 @test(the_operand_counts_follow_the_version) @kani(d3d9_operand_counts)
///
/// 篩型で絞らない: 語はどの値でも (分けるだけ)
#[flux_rs::spec(fn(Model, u32) -> Option<u32>)]
pub(super) const fn operands(model: Model, head: u32) -> Option<u32> {
    if head & 0x8000_FFFF == COMMENT {
        return Some(head >> 16);
    }
    match model {
        Model::Vertex20 | Model::Pixel20 if head & 0xF0FF_0000 == 0 => Some(head >> 24),
        Model::Vertex20 | Model::Pixel20 => None,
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
pub(super) enum Place {
    /// 命令。
    Instruction,
    /// 命令の語の中 (命令のファイルの名前と行は渡らない)。
    Word,
    /// シェーダー全体。
    Shader,
}

/// 一つの誤りの報告。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Fault {
    /// 場所。
    pub(super) place: Place,
    /// 版の限りを超えた誤りか。
    pub(super) limit: bool,
    /// 誤りの番号。
    pub(super) id: u32,
    /// 文。
    pub(super) text: String,
}

impl Fault {
    /// 命令の誤り。
    ///
    /// # 契約
    /// - 後: 場所が命令で、限りでない誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(u32, String) -> Self)]
    const fn new(id: u32, text: String) -> Fault {
        Fault { place: Place::Instruction, limit: false, id, text }
    }

    /// 版の限りを超えた、場所 `place` の誤り。
    ///
    /// # 契約
    /// - 後: 限りの誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(Place, u32, String) -> Self)]
    const fn limit(place: Place, id: u32, text: String) -> Fault {
        Fault { place, limit: true, id, text }
    }

    /// シェーダー全体の誤り。
    ///
    /// # 契約
    /// - 後: 場所がシェーダー全体で、限りでない誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(u32, String) -> Self)]
    const fn shader(id: u32, text: String) -> Fault {
        Fault { place: Place::Shader, limit: false, id, text }
    }
}

/// 一つの命令か終わりの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Step {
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
    ///
    /// 篩型で絞らない: 整数を受け取らない (真偽だけ)
    #[flux_rs::spec(fn(bool) -> Self)]
    const fn fits(fits: bool) -> Step {
        if fits { Step::Go(Vec::new()) } else { Step::Unmeasured }
    }

    /// 一つの誤りを報告して続ける。
    ///
    /// # 契約
    /// - 後: `fault` だけの `Go`
    fn fault(fault: Fault) -> Step {
        Step::Go(vec![fault])
    }

    /// 決まりごとの誤り `rules` をまとめる。
    ///
    /// # 契約
    /// - 後: 破った決まりが二つ以上なら (報告の順を測っていないので) `Unmeasured`、他は破った決まりの誤りの全て @test(one_instruction_reports_one_rule)
    ///
    /// 篩型で絞らない: 整数を受け取らない (誤りの列だけ)
    #[flux_rs::spec(fn(Vec<Vec<Fault>>) -> Self)]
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
    ///
    /// 篩型で絞らない: 集まりはどの値でも (分けるだけ)
    #[flux_rs::spec(fn(Self, u32) -> u32)]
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
///
/// 篩型で絞らない: ゲストの語はどの値でも (分けるだけ)
#[flux_rs::spec(fn(&[u32], usize, bool) -> Option<(Target, Vec<Source>)>)]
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
            if !address_component(by) {
                return None;
            }
        }
        sources.push(source);
    }
    rest.is_empty().then_some((Target::from_word(target)?, sources))
}

/// 相対の番地の語 a0.x。
const ADDRESS_X: u32 = 0xB000_0000;

/// 相対の番地の語 `word` は a0 の一つの成分を並べたものか。
///
/// # 契約
/// - 後: a0.x・a0.y・a0.z・a0.w の語なら真 @test(the_address_word_names_one_component) @kani(d3d9_address_component)
///
/// 篩型で絞らない: 語はどの値でも (分けるだけ)
#[flux_rs::spec(fn(u32) -> bool)]
const fn address_component(word: u32) -> bool {
    matches!(word ^ ADDRESS_X, 0 | 0x0055_0000 | 0x00AA_0000 | 0x00FF_0000)
}

/// lrp。
const LRP: u32 = 0x12;
/// pow。
const POW: u32 = 0x20;
/// crs。
const CRS: u32 = 0x21;
/// nrm。
const NRM: u32 = 0x24;

/// 段ごとに違う、幾つかの枠を使う命令の誤りの番号。
#[derive(Clone, Copy, Debug)]
struct MacroIds {
    /// lrp の書く先が一つ目か三つ目の元。
    lrp: u32,
    /// pow の書く先が二つ目の元。
    pow: u32,
    /// nrm の書く先が元。
    nrm: u32,
    /// nrm の書く成分。
    nrm_mask: u32,
    /// crs の書く先が元。
    crs: u32,
    /// crs の書く成分。
    crs_mask: u32,
}

/// 幾つかの枠を使う命令 `opcode` の、書く先 `target` と元 `sources` の誤り (決まりごと)。
///
/// # 契約
/// - 後: 書く先が読む元と同じ一時レジスタの誤りと、書く成分の誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
///
/// 篩型で絞らない: 命令の番号はどの値でも (分けるだけ)
#[flux_rs::spec(fn(MacroIds, u32, Target, &[Source]) -> [Vec<Fault>; 2])]
fn macro_faults(ids: MacroIds, opcode: u32, target: Target, sources: &[Source]) -> [Vec<Fault>; 2] {
    let same = |at: usize| target.register.file == File::Temp && sources.get(at).is_some_and(|source| source.register == target.register);
    let fault = |broken: bool, id: u32, text: &str| if broken { vec![Fault::new(id, text.to_owned())] } else { Vec::new() };
    match opcode {
        LRP => [fault(same(0) || same(2), ids.lrp, "Dest register for LRP cannot be the same as first or third source register."), Vec::new()],
        POW => [fault(same(1), ids.pow, "Dest register for POW cannot be the same as second source register."), Vec::new()],
        NRM => [
            fault(same(0), ids.nrm, "Src and dest registers for NRM cannot be the same."),
            fault(!matches!(target.mask, 7 | 15), ids.nrm_mask, "Dest writemask for NRM must be .xyzw (default) or .xyz (or equivalent rgba notation)"),
        ],
        CRS => [
            fault(same(0) || same(1), ids.crs, "Dest register for CRS cannot be the same as a source register."),
            fault(target.mask & 8 != 0, ids.crs_mask, "Write mask for CRS must be one of: .x | .y | .z | .xy | .xz | .yz | .xyz (or rgba equivalent)"),
        ],
        _ => [Vec::new(), Vec::new()],
    }
}

/// 元の列 `sources` のうち、種類が `picked` に合う違うレジスタの数。
///
/// # 契約
/// - 後: 重なりを除いた数 @test(sake::guests d3d9rule::the_default_host_matches_windows)
///
/// 篩型で絞らない: 元はいくつでも (数えるだけ)
#[flux_rs::spec(fn(&[Source], F) -> usize)]
fn distinct<F: Fn(File) -> bool>(sources: &[Source], picked: F) -> usize {
    let mut seen: Vec<Register> = Vec::new();
    for source in sources {
        if picked(source.register.file) && !seen.contains(&source.register) {
            seen.push(source.register);
        }
    }
    seen.len()
}

/// 検査している一つのシェーダー。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Program {
    /// 頂点シェーダー。
    Vertex(vertex::Vertex),
    /// ps_1_1。
    Pixel11(pixel11::Pixel11),
    /// ps_2_0。
    Pixel20(pixel::Pixel20),
}

impl Program {
    /// 版 `model` の、まだ命令の無いシェーダー。
    ///
    /// # 契約
    /// - 後: 何も書いても宣言してもいない @test(sake::guests d3d9perf::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない (版だけ)
    #[flux_rs::spec(fn(Model) -> Self)]
    pub(super) fn new(model: Model) -> Program {
        match model {
            Model::Vertex11 => Program::Vertex(vertex::Vertex::new(vertex::Edition::One)),
            Model::Vertex20 => Program::Vertex(vertex::Vertex::new(vertex::Edition::Two)),
            Model::Pixel11 => Program::Pixel11(pixel11::Pixel11::default()),
            Model::Pixel20 => Program::Pixel20(pixel::Pixel20::default()),
        }
    }

    /// 版。
    ///
    /// # 契約
    /// - 後: [`Program::new`] に渡した版 @test(the_operand_counts_follow_the_version)
    #[flux_rs::spec(fn(&Self) -> Model)]
    const fn model(&self) -> Model {
        match self {
            Program::Vertex(vertex) => match vertex.edition {
                vertex::Edition::One => Model::Vertex11,
                vertex::Edition::Two => Model::Vertex20,
            },
            Program::Pixel11(_) => Model::Pixel11,
            Program::Pixel20(_) => Model::Pixel20,
        }
    }

    /// 版の語と終わりの語でない一つの命令 `words` を検査して覚える。
    ///
    /// # 契約
    /// - 後: 決まりに合えば空の `Go`、測った誤りなら報告、どちらでもなければ `Unmeasured` @test(sake::guests d3d9rule::the_default_host_matches_windows) @test(every_broken_rule_is_not_valid)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Step)]
    pub(super) fn instruction(&mut self, words: &[u32]) -> Step {
        let Some((&head, given)) = words.split_first() else {
            return Step::Unmeasured;
        };
        if operands(self.model(), head).map(usize::try_from) != Some(Ok(given.len())) {
            return Step::Unmeasured;
        }
        if head & 0xFFFF == COMMENT {
            return Step::fits(true);
        }
        let opcode = head & 0xFFFF;
        match self {
            Program::Vertex(vertex) => vertex.instruction(opcode, given),
            Program::Pixel11(pixel) => pixel.instruction(opcode, given),
            Program::Pixel20(pixel) => pixel.instruction(opcode, given),
        }
    }

    /// 検査は何も報告しないのに、装置が作らないシェーダーか。
    ///
    /// # 契約
    /// - 後: c255 を超える定数を、相対の番地でなく読む頂点シェーダーなら真 @test(sake::guests d3d9make::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(super) const fn beyond_device(&self) -> bool {
        match self {
            Program::Vertex(vertex) => vertex.beyond,
            Program::Pixel11(_) | Program::Pixel20(_) => false,
        }
    }

    /// 終わりの語を受けたシェーダーの答え。
    ///
    /// # 契約
    /// - 後: 出力と命令の枠の決まりに合えば空の `Go`、測った誤りなら報告、他は `Unmeasured` @test(sake::guests d3d9rule::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない (覚えたことを見るだけ)
    #[flux_rs::spec(fn(&Self) -> Step)]
    pub(super) fn finish(&self) -> Step {
        match self {
            Program::Vertex(vertex) => vertex.finish(),
            Program::Pixel11(pixel) => pixel.finish(),
            Program::Pixel20(pixel) => pixel.finish(),
        }
    }
}
