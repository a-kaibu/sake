//! 引数を持つ命令の文。

use super::names;
use super::numbers::decimal;
use super::opcodes::{Opcode, Plain};
use super::operand::Operand;
use super::text::{LITERAL, OPCODE, Text};
use super::code::Code;
use super::{Look, Stop};

/// 読む値を選ぶ命令の番号。
mod number {
    /// 引数が真か偽なら抜ける。
    pub(super) const BREAK: u32 = 0x03;
    /// 引数が真か偽なら呼ぶ。
    pub(super) const CALL: u32 = 0x05;
    /// 引数が真か偽なら続ける。
    pub(super) const CONTINUE: u32 = 0x08;
    /// 引数が真か偽なら捨てる。
    pub(super) const DISCARD: u32 = 0x0D;
    /// 引数が真か偽なら。
    pub(super) const IF: u32 = 0x1F;
    /// 引数が真か偽なら返る。
    pub(super) const RETURN: u32 = 0x3F;
    /// 資源の大きさ。
    pub(super) const SIZE: u32 = 0x3D;
    /// 標本の数。
    pub(super) const SAMPLES: u32 = 0x6F;
    /// インターフェイスの呼び出し。
    pub(super) const INTERFACE: u32 = 0x78;
    /// 同期。
    pub(super) const SYNC: u32 = 0xBE;
}

/// 命令の頭の語の後ろに続く修飾の語の数の上限。
const EXTRAS: u32 = 3;

/// 命令の頭の語の後ろに続く、修飾の語の中身: 種類ごとの、数と最後の値。
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Extras {
    /// 読む位置のずれ。
    offsets: (usize, u32),
    /// 資源の次元。
    dimensions: (usize, u32),
    /// 資源の型。
    components: (usize, u32),
}

/// 4 ビットの符号の付いた数 `bits`。
///
/// # 契約
/// - 後: 下の 4 ビットの、-8 から 7 までの値 @test(sake::guests d3dasm::the_default_host_matches_windows) @kani(d3dcompiler_nibbles)
///
/// 篩型で絞らない: 語はどの値でも (下の 4 ビットだけを見る)
#[flux_rs::spec(fn(u32) -> i32)]
pub(super) const fn nibble(bits: u32) -> i32 {
    (bits << 28).cast_signed() >> 28
}

/// 同じ種類の修飾の、数と最後の値 `kept` に、次の値 `value` を重ねたもの。
///
/// # 契約
/// - 後: 数は 1 増え、値は `value` @test(sake::guests d3dasm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれでも
#[flux_rs::spec(fn((usize, u32), u32) -> (usize, u32))]
const fn again(kept: (usize, u32), value: u32) -> (usize, u32) {
    (kept.0.saturating_add(1), value)
}

impl Extras {
    /// 頭の語 `token` に続く修飾の語を [`EXTRAS`] 個まで読む。
    ///
    /// # 契約
    /// - 拒む: 語が足りなければ [`Stop::Strange`]
    /// - 後: 種類ごとの数と最後の値。知らない種類は無いのと同じ @test(sake::guests d3dasm::the_default_host_matches_windows)
    /// - 変える: words
    /// - 失敗: 変えうる words — 途中まで読む
    ///
    /// 篩型で絞らない: 語はどの値でも
    #[flux_rs::spec(fn(u32, &mut Code) -> Result<Self, Stop>)]
    pub(super) fn read(token: u32, words: &mut Code<'_>) -> Result<Self, Stop> {
        let mut extras = Self::default();
        let mut more = token;
        for _ in 0..EXTRAS {
            if more >> 31 == 0 {
                break;
            }
            more = words.next()?;
            let value = more >> 6;
            match more & 0x3F {
                1 => extras.offsets = again(extras.offsets, value),
                2 => extras.dimensions = again(extras.dimensions, value),
                3 => extras.components = again(extras.components, value),
                _ => {}
            }
        }
        Ok(extras)
    }

    /// 名前に付く、修飾の印。
    ///
    /// # 契約
    /// - 後: ずれがあれば `_aoffimmi`、次元か型があれば `_indexable` @test(sake::guests d3dasm::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 修飾はどの値でも
    #[flux_rs::spec(fn(Self) -> &str)]
    pub(super) const fn suffix(self) -> &'static str {
        match (self.offsets.0 != 0, self.dimensions.0 != 0 || self.components.0 != 0) {
            (true, true) => "_aoffimmi_indexable",
            (true, false) => "_aoffimmi",
            (false, true) => "_indexable",
            (false, false) => "",
        }
    }

    /// 名前の後ろに並べる、修飾の中身。
    ///
    /// # 契約
    /// - 後: ずれ・次元・型の順に、語の数だけ最後の値を繰り返す @test(sake::guests d3dasm::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 修飾はどの値でも
    #[flux_rs::spec(fn(Self) -> String)]
    pub(super) fn lists(self) -> String {
        let [u, v, w] = [3, 7, 11].map(|shift| nibble(self.offsets.1 >> shift));
        let dimension = names::dimension(self.dimensions.1 & 0x1F);
        let stride = self.dimensions.1 >> 5 & 0xFFF;
        let dimension = if stride == 0 { format!("({dimension})") } else { format!("({dimension}, stride={stride})") };
        [format!("({u},{v},{w})").repeat(self.offsets.0), dimension.repeat(self.dimensions.0), names::components(self.components.1).repeat(self.components.0)].concat()
    }
}

/// 番号 `opcode` の、頭の語 `token` の命令の、名前と修飾の後ろの字。
///
/// # 契約
/// - 後: 真か偽かを選ぶ命令は `_z ` か `_nz `、大きさは型、標本の数は型の後ろに空白、同期は空、他は空白だけ @test(sake::guests d3dasm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも
#[flux_rs::spec(fn(u32, u32) -> &str)]
const fn choice(opcode: u32, token: u32) -> &'static str {
    match (opcode, token >> 11 & 3) {
        (number::BREAK | number::CALL | number::CONTINUE | number::DISCARD | number::IF | number::RETURN, _) => if token >> 18 & 1 == 0 { "_z " } else { "_nz " },
        (number::SIZE, 1) => "_rcpfloat",
        (number::SIZE, 2) | (number::SAMPLES, 1) => "_uint",
        _ => "",
    }
}

/// 同期の命令の頭の語 `token` の、名前の後ろの字。
///
/// # 契約
/// - 後: UAV の範囲・組のメモリ・組のスレッドの順 @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも
#[flux_rs::spec(fn(u32) -> String)]
fn barrier(token: u32) -> String {
    let views = if token >> 14 & 1 != 0 { "_uglobal" } else if token >> 13 & 1 != 0 { "_ugroup" } else { "" };
    let shared = if token >> 12 & 1 != 0 { "_g" } else { "" };
    let threads = if token >> 11 & 1 != 0 { "_t" } else { "" };
    [views, shared, threads].concat()
}

/// 番号 `number`・頭の語 `token` の、引数を持つ命令 `opcode` を読んで文にする。
///
/// # 契約
/// - 拒む: 引数を読めなければその [`Stop`]
/// - 後: 名前・修飾・引数。引数の形は `plain` のとおり @test(sake::guests d3dasm::the_default_host_matches_windows)
/// - 変える: words, text
/// - 失敗: 変えうる words — 途中まで読む。変えうる text — 途中まで書く
///
/// 篩型で絞らない: 語はどの値でも
#[flux_rs::spec(fn(&mut Code, &mut Text, Look, (u32, u32), Opcode, Plain) -> Result<(), Stop>)]
pub(super) fn write(words: &mut Code<'_>, text: &mut Text, look: Look, (number, token): (u32, u32), opcode: Opcode, plain: Plain) -> Result<(), Stop> {
    let extras = Extras::read(token, words)?;
    let mut name = opcode.name.to_owned();
    name.push_str(extras.suffix());
    if token >> 13 & 1 != 0 {
        name.push_str("_sat");
    }
    text.mark(OPCODE, &name);
    if token >> 19 & 0xF != 0 {
        let exact = names::raised(token >> 19, &[(0, "x"), (1, "y"), (2, "z"), (3, "w")]).concat();
        text.push(" [");
        text.mark(OPCODE, "precise");
        if token >> 19 & 0xF != 0xF {
            text.push("(");
            text.mark(LITERAL, &exact);
            text.push(")");
        }
        text.push("]");
        text.mark(OPCODE, "");
    }
    text.push(&extras.lists());
    if number == number::SYNC {
        text.mark(OPCODE, &barrier(token));
        return Ok(());
    }
    let choice = choice(number, token);
    if matches!(number, number::SIZE | number::SAMPLES) { text.push(choice) } else if !choice.is_empty() { text.mark(OPCODE, choice) }
    if !choice.ends_with(' ') {
        text.push(" ");
    }
    if number == number::INTERFACE {
        return write_interface(words, text, look, plain);
    }
    let mut target = 0;
    for place in 0..plain.operands {
        let operand = Operand::read(words)?;
        if place == 0 {
            target = operand.precision;
        } else {
            text.push(", ");
        }
        operand.write(text, look, plain.numbers, if plain.converts >> place & 1 != 0 { Some(target) } else { None })?;
    }
    Ok(())
}

/// インターフェイスの呼び出しの引数を読んで文にする。
///
/// # 契約
/// - 拒む: 引数を読めなければ [`Stop::Strange`]
/// - 後: 呼ぶ関数の番号の付いたインターフェイスのレジスタ @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
/// - 変える: words, text
/// - 失敗: 変えうる words — 途中まで読む。変えうる text — 途中まで書く
///
/// 篩型で絞らない: 語はどの値でも
#[flux_rs::spec(fn(&mut Code, &mut Text, Look, Plain) -> Result<(), Stop>)]
fn write_interface(words: &mut Code<'_>, text: &mut Text, look: Look, plain: Plain) -> Result<(), Stop> {
    let function = words.next()?;
    let operand = Operand::read(words).map_err(|_| Stop::Strange)?;
    operand.write(text, look, plain.numbers, None)?;
    text.push(&format!("[{}]", decimal(function)));
    Ok(())
}
