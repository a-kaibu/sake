//! シェーダーの語の列の規則: 命令一つずつが、版の決まりに合うか。
//!
//! 合うと言うのは DirectX 9 SDK のシェーダーの命令の規則を全て満たす命令だけ。誤りの番号と文は Windows 実機
//! (guest/d3d9perf.golden) で測った誤りにだけ付け、どちらでもない命令は [`Verdict::Unmeasured`]。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// シェーダーの版。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Model {
    /// vs_1_1。
    Vertex11,
    /// vs_2_0。
    Vertex20,
    /// ps_2_0。
    Pixel20,
}

impl Model {
    /// 頂点シェーダーが oFog・oPts に一部の成分だけを書いた誤りの番号。
    ///
    /// # 契約
    /// - 後: vs_1_1 は 0x1E1、vs_2_0 は 0x1E3 (Windows 実機 guest/d3d9perf.golden の wide_vs11・wide_vs20)。ps_2_0 は頂点の出力を書かないので使わない @test(sake::guests d3d9perf::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> u32{v: v == 0x1E1 || v == 0x1E3})]
    const fn partial_scalar(self) -> u32 {
        match self {
            Model::Vertex11 => 0x1E1,
            Model::Vertex20 | Model::Pixel20 => 0x1E3,
        }
    }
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

/// 一つの命令の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    /// 決まりに合う。
    Valid,
    /// 誤り。
    Wrong {
        /// 誤りの番号。
        id: u32,
        /// 誤りの文。
        text: String,
    },
    /// 規則を測っていない。
    Unmeasured,
}

/// 決まりに合うなら [`Verdict::Valid`]、合わなければ [`Verdict::Unmeasured`]。
///
/// # 契約
/// - 後: `fits` なら `Valid`、違えば `Unmeasured` @test(every_broken_rule_is_not_valid)
///
/// 篩型で絞らない: 整数を受け取らない (真偽だけ)
#[flux_rs::spec(fn(bool) -> Verdict)]
const fn valid(fits: bool) -> Verdict {
    if fits { Verdict::Valid } else { Verdict::Unmeasured }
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
}

/// 一つの命令の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Operation {
    /// 元の数。
    sources: usize,
    /// 元の成分。
    reads: Reads,
    /// vs_1_1 で使う命令の枠。
    slots11: u32,
    /// vs_2_0 で使う命令の枠。vs_1_1 だけの命令は 0。
    slots20: u32,
}

/// 頂点シェーダーの算術の命令 `opcode` の形。
///
/// # 契約
/// - 拒む: 規則を持たない命令なら `None`
/// - 後: 命令の形 @test(the_table_of_operations_matches_the_measured_shaders)
///
/// 篩型で絞らない: 命令の番号はどの値でも (分けるだけ)
#[flux_rs::spec(fn(u32) -> Option<Operation>)]
const fn operation(opcode: u32) -> Option<Operation> {
    let (sources, reads, slots11, slots20) = match opcode {
        0x01 => (1, Reads::Same, 1, 1),
        0x02 | 0x05 | 0x0A | 0x0B | 0x0C => (2, Reads::Same, 1, 1),
        0x04 => (3, Reads::Same, 1, 1),
        0x06 | 0x07 | 0x0E | 0x0F => (1, Reads::Scalar, if opcode < 0x0E { 1 } else { 10 }, 1),
        0x08 => (2, Reads::Three, 1, 1),
        0x09 => (2, Reads::Four, 1, 1),
        0x20 => (2, Reads::Scalar, 0, 3),
        0x24 => (1, Reads::Three, 0, 3),
        0x2E => (1, Reads::Same, 0, 1),
        _ => return None,
    };
    Some(Operation { sources, reads, slots11, slots20 })
}

/// レジスタの語の、レジスタの種類。
///
/// # 契約
/// - 後: 語のビット 28 から 30 と、11 と 12 を上の 2 ビットにした値 @test(the_register_word_is_split)
///
/// 篩型で絞らない: 語はどの値でも (ビットを読むだけ)
#[flux_rs::spec(fn(u32) -> u32)]
const fn register_type(word: u32) -> u32 {
    word >> 28 & 7 | word >> 8 & 0x18
}

/// レジスタの語の番号。
///
/// # 契約
/// - 後: 語の下の 11 ビット @test(the_register_word_is_split)
///
/// 篩型で絞らない: 語はどの値でも (ビットを読むだけ)
#[flux_rs::spec(fn(u32) -> u32)]
const fn register_index(word: u32) -> u32 {
    word & 0x7FF
}

/// 元の語 `word` が、書く成分 `mask` の命令で読む成分。
///
/// # 契約
/// - 後: 命令の見る位置の入れ替えの指す成分の集まり @test(the_swizzle_picks_the_read_components)
///
/// 篩型で絞らない: 語はどの値でも (ビットを読むだけ)
#[flux_rs::spec(fn(u32, Reads, u32) -> u32)]
fn components(word: u32, reads: Reads, mask: u32) -> u32 {
    let positions = match reads {
        Reads::Same => mask,
        Reads::Scalar => 8,
        Reads::Three => 7,
        Reads::Four => 15,
    };
    // 入れ替えは成分ごとに二ビットで、ビット 16 から並ぶ。
    let mut found = 0;
    for (place, at) in [(1, 16), (2, 18), (4, 20), (8, 22)] {
        if positions & place != 0 {
            found |= 1 << (word >> at & 3);
        }
    }
    found
}

/// 種類の番号: 一時レジスタ r。
const TEMP: u32 = 0;
/// 種類の番号: 入力 v。
const INPUT: u32 = 1;
/// 種類の番号: 定数 c。
const CONSTANT: u32 = 2;
/// 種類の番号: 頂点シェーダーではアドレス a0、ピクセルシェーダーではテクスチャの座標 t。
const ADDRESS: u32 = 3;
/// 種類の番号: 位置・霧・点の大きさ (oPos・oFog・oPts)。
const RASTER: u32 = 4;
/// 種類の番号: 頂点の色の出力 oD。
const COLOR: u32 = 5;
/// 種類の番号: テクスチャの座標の出力 oT。
const TEXCOORD: u32 = 6;
/// 種類の番号: ピクセルの色の出力 oC。
const PIXEL: u32 = 8;
/// 種類の番号: 標本化 s。
const SAMPLER: u32 = 10;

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

/// 誤り: 番号の範囲の外のレジスタ。
const BAD_INDEX: u32 = 0xC8;
/// 誤り: 書いていない成分の読み取り。
const UNWRITTEN: u32 = 0xCC;
/// 誤り: 版に無い命令。
const BAD_OPCODE: u32 = 0xBE;

/// 誤り: vs_1_1 の oFog・oPts に、一つの成分を並べたのでない元を mov で書いた (guest/d3d9perf.golden の last_constant_vs)。
const MIXED_SCALAR: u32 = 0x1AE;
const MIXED_SCALAR_TEXT: &str = "When writing to scalar output register, mov instruction must use replicate swizzle on source parameter(s), in order to select single component. i.e. .x | .y | .z | .w (or rgba equivalent)";

/// 検査している一つのシェーダー。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Program {
    model: Model,
    /// 一時レジスタごとの、書いた成分。
    temps: [u32; 12],
    /// 宣言した入力 (v か t) ごとの成分。
    inputs: [u32; 16],
    /// 入力の使い道 (使い道、番号)。
    usages: Vec<(u32, u32)>,
    /// 宣言した標本化の番号の集まり。
    samplers: u32,
    /// a0 のどれかの成分を書いたか。
    address: bool,
    /// 位置 (oPos) かピクセルの色 (oC0) を書いたか。
    output: bool,
    /// 使った命令の枠。
    slots: u32,
    /// 宣言と定義でない命令があったか。
    pub(super) body: bool,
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
        0xFFFF_0200 => Some(Version::Known(Model::Pixel20)),
        _ if word >> 16 == 0xFFFF && word >> 8 & 0xFF > 3 => Some(Version::AbsentPixel { major: word >> 8 & 0xFF, minor: word & 0xFF }),
        _ => None,
    }
}

impl Program {
    /// 版 `model` の、まだ命令の無いシェーダー。
    ///
    /// # 契約
    /// - 後: 何も書いても宣言してもいない @test(sake::guests d3d9perf::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない (版だけ)
    #[flux_rs::spec(fn(Model) -> Self)]
    pub(super) const fn new(model: Model) -> Program {
        Program { model, temps: [0; 12], inputs: [0; 16], usages: Vec::new(), samplers: 0, address: false, output: false, slots: 0, body: false }
    }

    /// 版の語と終わりの語でない一つの命令 `words` を検査して覚える。
    ///
    /// # 契約
    /// - 後: 決まりに合うなら `Valid`、測った誤りなら `Wrong`、どちらでもなければ `Unmeasured` @test(sake::guests d3d9perf::the_default_host_matches_windows) @test(every_broken_rule_is_not_valid)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Verdict)]
    pub(super) fn instruction(&mut self, words: &[u32]) -> Verdict {
        let Some((&head, operands)) = words.split_first() else {
            return Verdict::Unmeasured;
        };
        let opcode = head & 0xFFFF;
        if opcode == 0xFFFE {
            return valid(usize::try_from(head >> 16) == Ok(operands.len()));
        }
        let length = match self.model {
            Model::Vertex11 => Ok(0),
            Model::Vertex20 | Model::Pixel20 => u32::try_from(operands.len()),
        };
        if length != Ok(head >> 24) || head >> 16 & 0xFF != 0 {
            return Verdict::Unmeasured;
        }
        match (opcode, operands) {
            (0x1F, [usage, register]) => valid(!self.body && self.declare(*usage, *register)),
            (0x51, [register, _, _, _, _]) => valid(!self.body && register & 0xFFFF_FF00 == 0xA00F_0000 && (*register & 0xFF < 32 || self.model != Model::Pixel20)),
            _ => {
                self.body = true;
                match self.model {
                    Model::Vertex11 | Model::Vertex20 => self.vertex(opcode, operands).unwrap_or(Verdict::Unmeasured),
                    Model::Pixel20 => self.pixel(opcode, operands),
                }
            }
        }
    }

    /// 宣言 (dcl) を覚える。
    ///
    /// # 契約
    /// - 後: 版の受ける、二度目でない宣言なら覚えて真 @test(every_broken_rule_is_not_valid)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> bool)]
    fn declare(&mut self, usage: u32, register: u32) -> bool {
        let (kind, index, mask) = (register_type(register), register_index(register), register >> 16 & 0xF);
        if register & 0x8000_0000 == 0 || register & 0x0FF0_E000 != 0 || usage & 0x8000_0000 == 0 {
            return false;
        }
        if (self.model, kind) == (Model::Pixel20, SAMPLER) {
            let fresh = index < 16 && self.samplers >> index & 1 == 0 && mask == 15 && usage == 0x9000_0000;
            self.samplers |= if fresh { 1 << index } else { 0 };
            return fresh;
        }
        let (count, usage_taken) = match (self.model, kind) {
            (Model::Vertex11 | Model::Vertex20, INPUT) => {
                let named = (usage & 0x1F, usage >> 16 & 0xF);
                let fresh = usage & 0x7FF0_FFE0 == 0 && named.0 < 14 && !self.usages.contains(&named);
                self.usages.push(named);
                (16, fresh)
            }
            (Model::Pixel20, ADDRESS) => (8, usage == 0x8000_0000),
            _ => return false,
        };
        let fresh = index < count && mask != 0 && usage_taken;
        let slot = usize::try_from(index).ok().and_then(|index| self.inputs.get_mut(index)).filter(|slot| fresh && **slot == 0);
        slot.map(|slot| *slot = mask).is_some()
    }

    /// 頂点シェーダーの算術の命令。決まりに合わなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 決まりに合わないか、規則を持たない命令なら `None`
    /// - 後: 書いた成分と使った枠を覚え、oFog・oPts に全ての成分を書かなければその誤り、vs_1_1 の mov で一つの成分を並べたのでない元を書けばその誤り、他は合う @test(sake::guests d3d9perf::the_default_host_matches_windows) @test(every_broken_rule_is_not_valid)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中まで覚える (呼び出し元は検査をやめる)
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32]) -> Option<Verdict>)]
    fn vertex(&mut self, opcode: u32, operands: &[u32]) -> Option<Verdict> {
        let operation = operation(opcode)?;
        let (slots, most) = match self.model {
            Model::Vertex11 => (operation.slots11, 128),
            Model::Vertex20 | Model::Pixel20 => (operation.slots20, 256),
        };
        self.slots = self.slots.saturating_add(slots);
        let (&target, mut rest) = operands.split_first()?;
        let mask = target >> 16 & 0xF;
        if slots == 0 || self.slots > most || target & 0x8FF0_E000 != 0x8000_0000 || mask == 0 {
            return None;
        }
        let (kind, index) = (register_type(target), register_index(target));
        let mut inputs = None;
        let mut constants = None;
        for at in 0..operation.sources {
            let (&source, left) = rest.split_first()?;
            rest = left;
            let read = components(source, operation.reads, mask);
            let (from, number) = (register_type(source), register_index(source));
            let scalar = read.is_power_of_two() && matches!(source >> 16 & 0xFF, 0x00 | 0x55 | 0xAA | 0xFF);
            if source & 0x8000_C000 != 0x8000_0000 || source >> 24 & 0xF > 1 || (operation.reads == Reads::Scalar && !scalar) {
                return None;
            }
            let relative = source & 0x2000 != 0;
            match from {
                TEMP if !relative => {
                    let written = self.temps.get(usize::try_from(number).ok()?)?;
                    let clobbers = kind == TEMP && index == number;
                    let macro_reads_target = opcode == 0x24 || (opcode == 0x20 && at == 1);
                    if read & !written != 0 || (clobbers && macro_reads_target) {
                        return None;
                    }
                }
                INPUT if !relative && inputs.is_none_or(|used| used == number) => {
                    let declared = self.inputs.get(usize::try_from(number).ok()?)?;
                    if read & !declared != 0 {
                        return None;
                    }
                    inputs = Some(number);
                }
                CONSTANT if number < 256 && constants.is_none_or(|used| used == (number, relative)) => constants = Some((number, relative)),
                _ => return None,
            }
            if relative {
                let by = match self.model {
                    Model::Vertex11 => ADDRESS_X,
                    Model::Vertex20 | Model::Pixel20 => {
                        let (&by, left) = rest.split_first()?;
                        rest = left;
                        by
                    }
                };
                // 書いた成分と違う成分を使っても誤りにならない (guest/d3d9perf.golden の unwritten_a0_vs20)。
                if !address_component(by) || !self.address {
                    return None;
                }
            }
        }
        let place = match kind {
            TEMP => {
                *self.temps.get_mut(usize::try_from(index).ok()?)? |= mask;
                opcode != 0x2E
            }
            ADDRESS => {
                self.address = true;
                index == 0 && if self.model == Model::Vertex11 { opcode == 0x01 && mask == 1 } else { opcode == 0x2E }
            }
            RASTER => {
                self.output |= index == 0;
                opcode != 0x2E && index < 3
            }
            COLOR => opcode != 0x2E && index < 2,
            TEXCOORD => opcode != 0x2E && index < 8,
            _ => false,
        };
        let macro_place = opcode != 0x24 || (kind == TEMP && matches!(mask, 7 | 15));
        if !rest.is_empty() || !place || !macro_place {
            return None;
        }
        if kind != RASTER || index == 0 {
            return Some(Verdict::Valid);
        }
        if mask != 15 {
            return Some(Verdict::Wrong { id: self.model.partial_scalar(), text: "Scalar output registers (oFog, oPts) must have full write mask.".to_owned() });
        }
        // 一つの成分だけの出力へ書く命令の元は、一つの成分を並べたもの。
        match (opcode, self.model, operands) {
            (0x01, _, [_, source]) if matches!(source >> 16 & 0xFF, 0x00 | 0x55 | 0xAA | 0xFF) => Some(Verdict::Valid),
            (0x01, Model::Vertex11, _) => Some(Verdict::Wrong { id: MIXED_SCALAR, text: MIXED_SCALAR_TEXT.to_owned() }),
            _ => None,
        }
    }

    /// ps_2_0 の、宣言と定義でない命令。
    ///
    /// # 契約
    /// - 後: 決まりに合う mov と 2D のテクスチャの texld なら `Valid`、測った誤りなら `Wrong`、他は `Unmeasured` @test(sake::guests d3d9perf::the_default_host_matches_windows) @test(every_broken_rule_is_not_valid)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32]) -> Verdict)]
    fn pixel(&mut self, opcode: u32, operands: &[u32]) -> Verdict {
        let (&target, &source, sampler) = match (opcode, operands) {
            (0x01, [target, source]) => (target, source, None),
            (0x42, [target, source, sampler]) => (target, source, Some(*sampler)),
            (0x5F, _) => return Verdict::Wrong { id: BAD_OPCODE, text: "Instruction not supported by version ps_2_0 pixel shader.".to_owned() },
            _ => return Verdict::Unmeasured,
        };
        let mask = target >> 16 & 0xF;
        let sampled = match sampler {
            None => mask != 0,
            Some(word) => word & !0xF == 0xA0E4_0800 && self.samplers >> (word & 0xF) & 1 != 0 && mask == 15,
        };
        if target & 0x8FF0_E000 != 0x8000_0000 || source & 0x8F00_E000 != 0x8000_0000 || source >> 16 & 0xFF != 0xE4 || !sampled {
            return Verdict::Unmeasured;
        }
        let read = if sampler.is_none() { mask } else { 3 };
        let number = register_index(source);
        let Ok(at) = usize::try_from(number) else {
            return Verdict::Unmeasured;
        };
        let verdict = match register_type(source) {
            CONSTANT if sampler.is_none() && number > 31 => Verdict::Wrong { id: BAD_INDEX, text: format!("(Source param) Invalid register number: {number}. Max allowed for this type is 31.") },
            CONSTANT if sampler.is_none() => Verdict::Valid,
            ADDRESS => valid(self.inputs.get(at).is_some_and(|declared| read & !declared == 0)),
            TEMP if sampler.is_none() => match self.temps.get(at) {
                Some(written) if read & !written == 0 => Verdict::Valid,
                Some(0) if read == 15 => Verdict::Wrong { id: UNWRITTEN, text: format!("Read of uninitialized components(*) in r{number}: *r/x/0 *g/y/1 *b/z/2 *a/w/3") },
                Some(_) | None => Verdict::Unmeasured,
            },
            _ => Verdict::Unmeasured,
        };
        match (register_type(target), usize::try_from(register_index(target)).ok().and_then(|index| self.temps.get_mut(index))) {
            (TEMP, Some(slot)) => *slot |= mask,
            (PIXEL, _) if register_index(target) == 0 && sampler.is_none() && mask == 15 => self.output = true,
            _ => return Verdict::Unmeasured,
        }
        verdict
    }

    /// 終わりの語を受けたシェーダーが、出さなければならない出力を書いているか。
    ///
    /// # 契約
    /// - 後: oC0 を書いていないピクセルシェーダーは誤り、oPos を書いていない頂点シェーダーは測っていない @test(sake::guests d3d9perf::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない (覚えたことを見るだけ)
    #[flux_rs::spec(fn(&Self) -> Verdict)]
    pub(super) fn finish(&self) -> Verdict {
        match (self.output, self.model) {
            (true, _) => Verdict::Valid,
            (false, Model::Pixel20) => Verdict::Wrong { id: 0x195, text: "Pixel shader must minimally write to oC0 (with a mov instruction).".to_owned() },
            (false, Model::Vertex11 | Model::Vertex20) => Verdict::Unmeasured,
        }
    }
}
