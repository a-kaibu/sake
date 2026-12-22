//! ピクセルシェーダー (IDirect3DPixelShader9) を作ることと、ps_1_1 の語の列の決まり。
//!
//! 作れると答えるのは DirectX 9 SDK の ps_1_1 の決まりを全て満たす列だけ (Windows 実機 guest/d3d9shade.golden で三つを作った)。
//! 決まりに合わない列の答えは測っていないので止める。

use super::image::get_words;
use super::object::{Kind, give_child};
use super::D3d9;
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;

/// 版の語 ps_1_1。
const PIXEL_1_1: u32 = 0xFFFF_0101;
/// 終わりの語。
const END: u32 = 0xFFFF;
/// 一つのシェーダーの命令の数の限り (定数 8・標本 4・算術 8)。
const MOST: usize = 20;

/// 青・緑・赤の成分。
const COLORS: u32 = 7;
/// 四つの成分全て。
const WHOLE: u32 = 15;

/// ps_1_1 の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Instruction {
    /// 定数を決める def。
    Define,
    /// テクスチャを標本する tex。
    Sample,
    /// 写す mov。
    Move,
    /// 足す add・引く sub・掛ける mul。
    Pair,
    /// 三つの成分の内積 dp3。
    Dot,
}

impl Instruction {
    /// 命令の語 `head` の命令。
    ///
    /// # 契約
    /// - 拒む: 決まりを持たない命令か、組にした命令 (ビット 30) か、語の数を書いた命令なら `None`
    /// - 後: 語の下の 16 ビットの番号の命令 @test(only_sound_shaders_are_taken)
    ///
    /// 篩型で絞らない: 語はどの値でも (分けるだけ)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    const fn from_word(head: u32) -> Option<Self> {
        match head {
            0x51 => Some(Instruction::Define),
            0x42 => Some(Instruction::Sample),
            0x01 => Some(Instruction::Move),
            0x02 | 0x03 | 0x05 => Some(Instruction::Pair),
            0x08 => Some(Instruction::Dot),
            _ => None,
        }
    }

    /// 命令の語の後に続く語の数。
    ///
    /// # 契約
    /// - 後: 書く先と元の数。def は書く先と四つの値 @test(only_sound_shaders_are_taken)
    #[flux_rs::spec(fn(Self) -> u32{v: v <= 5})]
    const fn operands(self) -> u32 {
        match self {
            Instruction::Define => 5,
            Instruction::Sample => 1,
            Instruction::Move => 2,
            Instruction::Pair | Instruction::Dot => 3,
        }
    }
}

/// 語 `word` の下の 8 ビットの番号。他のビットが `rest` でなければ `None`。
///
/// # 契約
/// - 拒む: 番号の外のビットが `rest` と違うか、番号が `count` 以上なら `None`
/// - 後: `count` より小さい番号 @kani(d3d9_shader_registers)
#[flux_rs::spec(fn(u32, u32, count: u32) -> Option<u32{v: v < count}>)]
const fn numbered(word: u32, rest: u32, count: u32) -> Option<u32> {
    let number = word & 0xFF;
    if word & !0xFF == rest && number < count { Some(number) } else { None }
}

/// 決まりを確かめている ps_1_1 の途中。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Pixel11 {
    /// r0 と r1 の書いた成分 (r0 が下の 4 ビット)。
    temps: u32,
    /// 標本した t0 から t3 の集まり。
    sampled: u32,
    /// 使った算術の命令の数。
    arithmetic: u32,
}

impl Pixel11 {
    /// 元の語 `word` を、命令の読む成分 `mask` で読めるか。
    ///
    /// # 契約
    /// - 後: 並べ替えも修飾も無い (またはアルファだけを並べた) r・v・c・t で、番号が範囲の中、r は読む成分を全て書いてあり、t は標本してあれば真 @kani(d3d9_shader_registers) @test(only_sound_shaders_are_taken)
    ///
    /// 篩型で絞らない: 語はどの値でも (分けるだけ)
    #[flux_rs::spec(fn(Self, u32, u32) -> bool)]
    fn reads(self, word: u32, mask: u32) -> bool {
        let (base, mask) = match word & 0x00FF_0000 {
            0x00E4_0000 => (word & !0x00FF_0000, mask),
            0x00FF_0000 => (word & !0x00FF_0000, 8),
            _ => return false,
        };
        let temp = numbered(base, 0x8000_0000, 2).is_some_and(|number| mask & !(self.temps >> number.saturating_mul(4)) == 0);
        let texture = numbered(base, 0xB000_0000, 4).is_some_and(|number| self.sampled >> number & 1 == 1);
        temp || texture || numbered(base, 0x9000_0000, 2).is_some() || numbered(base, 0xA000_0000, 8).is_some()
    }

    /// 算術の命令が書く先 `word` に書くことを覚え、読む成分を返す。
    ///
    /// # 契約
    /// - 拒む: 修飾の無い r0 か r1 の、色・アルファ・全てのどれかの成分でないか、九つ目の算術の命令なら `None`
    /// - 後: 書く成分 @test(only_sound_shaders_are_taken)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 語はどの値でも (分けるだけ)
    #[flux_rs::spec(fn(Self, u32) -> Option<(Self, u32)>)]
    fn writes(self, word: u32) -> Option<(Self, u32)> {
        let mask = word >> 16 & WHOLE;
        let number = numbered(word & !0x000F_0000, 0x8000_0000, 2)?;
        if !matches!(mask, COLORS | 8 | WHOLE) || self.arithmetic >= 8 {
            return None;
        }
        Some((Pixel11 { temps: self.temps | mask << number.saturating_mul(4), arithmetic: self.arithmetic.saturating_add(1), ..self }, mask))
    }

    /// 命令 `instruction` と続く語 `operands` (使わない語は 0) の後の様子。
    ///
    /// # 契約
    /// - 拒む: ps_1_1 の決まりに合わないか、決まりを持たない書き方なら `None`
    /// - 後: 書いた成分と標本したテクスチャを覚えた様子 @test(only_sound_shaders_are_taken) @test(sake::guests d3d9shade::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (確かめるだけ)
    #[flux_rs::spec(fn(Self, Instruction, [u32; _]) -> Option<Self>)]
    fn after(self, instruction: Instruction, [target, first, second, _, _]: [u32; 5]) -> Option<Self> {
        match instruction {
            Instruction::Define => {
                numbered(target, 0xA00F_0000, 8)?;
                (self == Pixel11::default()).then_some(self)
            }
            Instruction::Sample => {
                let number = numbered(target, 0xB00F_0000, 4)?;
                // 標本は算術より前に、小さい番号から順に置く。
                (self.arithmetic == 0 && self.sampled >> number == 0).then(|| Pixel11 { sampled: self.sampled | 1 << number, ..self })
            }
            Instruction::Move => {
                let (after, mask) = self.writes(target)?;
                self.reads(first, mask).then_some(after)
            }
            Instruction::Pair => {
                let (after, mask) = self.writes(target)?;
                (self.reads(first, mask) && self.reads(second, mask)).then_some(after)
            }
            Instruction::Dot => {
                // 内積は色の三つを読み、アルファだけには書けない。
                let (after, mask) = self.writes(target)?;
                (mask & COLORS == COLORS && self.reads(first, COLORS) && self.reads(second, COLORS)).then_some(after)
            }
        }
    }

    /// ここで終われるか。
    ///
    /// # 契約
    /// - 後: 答えの r0 の四つの成分を書いてあれば真 @test(only_sound_shaders_are_taken)
    #[flux_rs::spec(fn(Self) -> bool)]
    const fn done(self) -> bool {
        self.temps & WHOLE == WHOLE
    }
}

/// 番地 `from` の ps_1_1 の語の列を確かめる。
///
/// # 契約
/// - 拒む: 読めないか、[`Pixel11`] の決まりに合わなければ `api` の `End`
/// - 後: 版の語から終わりの語まで決まりに合う @test(sake::guests d3d9shade::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ止まる)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32) -> Result<(), End>)]
fn check(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, from: u32) -> Result<(), End> {
    let mut at = from;
    let mut next = |ctx: &mut Ctx<'_, '_, D3d9>| {
        let [word] = get_words(ctx, api, at)?;
        at = at.checked_add(4).ok_or(unsupported(api, D3d9Case::UnreadableArgs))?;
        Ok::<u32, End>(word)
    };
    let broken = || unsupported(api, D3d9Case::PixelShaderCode);
    if next(ctx)? != PIXEL_1_1 {
        return Err(broken());
    }
    let mut shader = Pixel11::default();
    for _ in 0..=MOST {
        let head = next(ctx)?;
        if head == END {
            return if shader.done() { Ok(()) } else { Err(broken()) };
        }
        let instruction = Instruction::from_word(head).ok_or_else(broken)?;
        let mut operands = [0; 5];
        for (operand, _) in operands.iter_mut().zip(0..instruction.operands()) {
            *operand = next(ctx)?;
        }
        shader = shader.after(instruction, operands).ok_or_else(broken)?;
    }
    Err(broken())
}

/// IDirect3DDevice9::CreatePixelShader。
///
/// # 契約
/// - 拒む: 装置でない、読めないか [`check`] の拒む語の列、書けない出力先、尽きた資源なら `End`
/// - 後: 参照 1 の新しい IDirect3DPixelShader9 で、装置の参照を一つ持つ @test(sake::guests d3d9shade::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_pixel_shader(ctx: &mut Ctx<'_, '_, D3d9>, (this, function, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::CreatePixelShader";
    ctx.dll().device(API, this)?;
    check(ctx, API, function)?;
    give_child(ctx, API, this, Kind::PixelShader { device: this }, out)
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
