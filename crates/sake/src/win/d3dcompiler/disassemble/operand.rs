//! 命令の引数: 語の並びから読み、文にする。

use super::names::{self, Order};
use super::numbers::{decimal, double, number, single};
use super::opcodes::Numbers;
use super::text::{LITERAL, NOTE, Text};
use super::code::Code;
use super::{Look, Stop, Style};

/// レジスタの番号の一つ。
#[derive(Clone, Copy, Debug)]
enum Index {
    /// 32 ビットの番号。
    Fixed(u32),
    /// 64 ビットの番号 (Windows は何も書かない)。
    Wide,
    /// 番号に、レジスタの値を足す。
    Moved(Mover, u32),
}

/// 番号に足すレジスタ。
#[derive(Clone, Copy, Debug)]
struct Mover {
    /// 種類の名前。
    name: &'static str,
    /// 番号。
    register: u32,
    /// 二つ目の番号。
    second: Option<u32>,
    /// 読む要素の字。
    component: &'static str,
    /// 最小の精度。
    precision: u32,
}

/// 引数の値。
#[derive(Debug)]
enum Value {
    /// 32 ビットの即値。
    Literal(Vec<u32>),
    /// 64 ビットの即値。
    Wide(Vec<u32>),
    /// レジスタ。
    Register {
        /// 種類の名前。
        name: &'static str,
        /// 番号の並べ方。
        order: Order,
        /// 番号。
        indexes: Vec<Index>,
        /// 読むか書く要素の字 (`.` を含む)。
        components: String,
    },
}

/// 一つの引数。
#[derive(Debug)]
pub(super) struct Operand {
    /// 値。
    value: Value,
    /// 符号を変えるか。
    negative: bool,
    /// 絶対値にするか。
    absolute: bool,
    /// 最小の精度。
    pub(super) precision: u32,
    /// 番号が一つの仕事の中で揃わないか。
    nonuniform: bool,
}

/// 倍精度の即値の、括弧の中の字の長さの上限。
const WIDE: usize = 509;
/// 要素の字。
const COMPONENTS: [&str; 4] = ["x", "y", "z", "w"];

/// 要素 `number` (下の 2 ビット) の字。
///
/// # 契約
/// - 後: `x`・`y`・`z`・`w` のどれか @test(sake::guests d3dasm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (下の 2 ビットだけを見る)
#[flux_rs::spec(fn(u32) -> &str)]
const fn component(number: u32) -> &'static str {
    let [x, y, z, w] = COMPONENTS;
    match number & 3 {
        0 => x,
        1 => y,
        2 => z,
        _ => w,
    }
}

/// 引数の頭の語 `token` の要素の字。
///
/// # 契約
/// - 拒む: 無い選び方なら [`Stop::Strange`] (Windows は落ちる)
/// - 後: 要素が 0 個か 1 個なら空。4 個なら `.` と、書く要素・並べ替え・一つの要素。他は `.` だけ @test(sake::guests d3dasm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも
#[flux_rs::spec(fn(u32) -> Result<String, Stop>)]
fn components(token: u32) -> Result<String, Stop> {
    let mut out = String::from(".");
    match (token & 3, token >> 2 & 3) {
        (0 | 1, _) => out.clear(),
        (2, 0) => {
            for number in 0..4 {
                if token >> 4 >> number & 1 != 0 {
                    out.push_str(component(number));
                }
            }
        }
        (2, 1) => {
            for shift in [4, 6, 8, 10] {
                out.push_str(component(token >> shift));
            }
        }
        (2, 2) => out.push_str(component(token >> 4)),
        (2, _) => return Err(Stop::Strange),
        (..) => {}
    }
    Ok(out)
}

/// 引数の頭の語 `token` の後ろの、修飾の語。
///
/// # 契約
/// - 拒む: 語が足りなければ [`Stop::Strange`]
/// - 後: 後ろに語が無いか、修飾の語でなければ 0。二つ目からは修飾として読まない @test(sake::guests d3dasm::the_default_host_matches_windows)
/// - 変える: words
/// - 失敗: 変えうる words — 途中まで読む
///
/// 篩型で絞らない: 語はどの値でも
#[flux_rs::spec(fn(u32, &mut Code) -> Result<u32, Stop>)]
fn modifier(token: u32, words: &mut Code<'_>) -> Result<u32, Stop> {
    if token >> 31 == 0 {
        return Ok(0);
    }
    let extra = words.next()?;
    Ok(if extra & 0x3F == 1 { extra } else { 0 })
}

/// 番号に足すレジスタを読む。
///
/// # 契約
/// - 拒む: 語が足りないか、名前の無い種類なら [`Stop::Strange`]
/// - 後: 種類・番号・要素 (一つを選ぶ形でなければ `x`)・精度 @test(sake::guests d3dasm::the_default_host_matches_windows)
/// - 変える: words
/// - 失敗: 変えうる words — 途中まで読む
///
/// 篩型で絞らない: 語はどの値でも
#[flux_rs::spec(fn(&mut Code) -> Result<Mover, Stop>)]
fn mover(words: &mut Code<'_>) -> Result<Mover, Stop> {
    let token = words.next()?;
    let extra = modifier(token, words)?;
    let (name, _) = names::register(token >> 12 & 0xFF).ok_or(Stop::Strange)?;
    let (1 | 2, 0) = (token >> 20 & 3, token >> 22 & 0x3F) else { return Err(Stop::Strange) };
    let register = words.next()?;
    let second = if token >> 20 & 3 == 2 { Some(words.next()?) } else { None };
    let component = if token & 0xF == 0xA { component(token >> 4) } else { component(0) };
    Ok(Mover { name, register, second, component, precision: extra >> 14 & 7 })
}

/// 表し方 `form` の番号を読む。
///
/// # 契約
/// - 拒む: 語が足りないか、無い表し方なら [`Stop::Strange`]
/// - 後: 番号 @test(sake::guests d3dasm::the_default_host_matches_windows)
/// - 変える: words
/// - 失敗: 変えうる words — 途中まで読む
///
/// 篩型で絞らない: 表し方はどの値でも (無い表し方は拒む)
#[flux_rs::spec(fn(u32, &mut Code) -> Result<Index, Stop>)]
fn index(form: u32, words: &mut Code<'_>) -> Result<Index, Stop> {
    match form {
        0 => Ok(Index::Fixed(words.next()?)),
        1 => {
            words.next()?;
            words.next()?;
            Ok(Index::Wide)
        }
        2 => Ok(Index::Moved(mover(words)?, 0)),
        3 => {
            let offset = words.next()?;
            Ok(Index::Moved(mover(words)?, offset))
        }
        _ => Err(Stop::Strange),
    }
}

impl Operand {
    /// `words` の次の引数を読む。
    ///
    /// # 契約
    /// - 拒む: 名前の無い種類なら [`Stop::Fail`]、語が足りないか、Windows が落ちる形なら [`Stop::Strange`]
    /// - 後: 引数。要素の数が 1 でも 4 でもない即値は 4 つの 0 で、語を読まない。倍精度の即値は、要素が 1 個なら 1 語だけ @test(sake::guests d3dasm::the_default_host_matches_windows)
    /// - 変える: words
    /// - 失敗: 変えうる words — 途中まで読む
    ///
    /// 篩型で絞らない: 語はどの値でも
    #[flux_rs::spec(fn(&mut Code) -> Result<Self, Stop>)]
    pub(super) fn read(words: &mut Code<'_>) -> Result<Self, Stop> {
        let token = words.next()?;
        let extra = modifier(token, words)?;
        let kind = token >> 12 & 0xFF;
        let value = if matches!(kind, 4 | 5) {
            let literal = match token & 3 {
                1 => vec![words.next()?],
                2 => vec![words.next()?, words.next()?, words.next()?, words.next()?],
                _ => vec![0; 4],
            };
            if kind == 4 { Value::Literal(literal) } else { Value::Wide(literal) }
        } else {
            let components = components(token)?;
            let (name, order) = names::register(kind).ok_or(Stop::Fail)?;
            let forms = [22, 25, 28].map(|shift| token >> shift & 7);
            let mut indexes = Vec::new();
            for (form, _) in forms.into_iter().zip(0..token >> 20 & 3) {
                indexes.push(index(form, words)?);
            }
            Value::Register { name, order, indexes, components }
        };
        let change = extra >> 6 & 0xFF;
        Ok(Self { value, negative: matches!(change, 1 | 3), absolute: matches!(change, 2 | 3), precision: extra >> 14 & 7, nonuniform: extra >> 17 & 1 != 0 })
    }

    /// 番号が全部 32 ビットなら、その並び。
    ///
    /// # 契約
    /// - 拒む: 即値か、レジスタの値を足す番号か、64 ビットの番号があれば `None`
    /// - 後: 番号の並び @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数はどの値でも
    #[flux_rs::spec(fn(&Self) -> Option<Vec<u32>>)]
    pub(super) fn fixed(&self) -> Option<Vec<u32>> {
        let Value::Register { indexes, .. } = &self.value else { return None };
        indexes.iter().map(|index| if let Index::Fixed(number) = index { Some(*number) } else { None }).collect()
    }

    /// 引数を文にする。書き先の精度に直して読むなら `target` がその精度。
    ///
    /// # 契約
    /// - 拒む: 倍精度の即値の字が長すぎれば [`Stop::Strange`]
    /// - 変える: text
    /// - 失敗: 変えうる text — 途中まで書く
    /// - 後: 符号・絶対値・値・精度・揃わない印の順。精度は、直して読むなら元と先の違うときだけ両方、他は 0 でなければ自分のもの @test(sake::guests d3dasm::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数はどの値でも
    #[flux_rs::spec(fn(&Self, &mut Text, Look, Numbers, Option<u32>) -> Result<(), Stop>)]
    pub(super) fn write(&self, text: &mut Text, look: Look, numbers: Numbers, target: Option<u32>) -> Result<(), Stop> {
        if self.negative {
            text.push("-");
        }
        if self.absolute {
            text.push("|");
        }
        match &self.value {
            Value::Literal(values) => write_literal(text, look, numbers, values),
            Value::Wide(values) => write_wide(text, look, values)?,
            Value::Register { name, order, indexes, components } => {
                write_register(text, look, name, *order, indexes);
                text.push(components);
            }
        }
        match target {
            Some(target) if target != self.precision => text.mark(NOTE, &format!(" {{{} as {}}}", names::precision(self.precision), names::precision(target))),
            Some(_) | None if self.precision != 0 => text.mark(NOTE, &format!(" {{{}}}", names::precision(self.precision))),
            Some(_) | None => {}
        }
        if self.nonuniform {
            text.mark(NOTE, " { nonuniform }");
        }
        if self.absolute {
            text.push("|");
        }
        Ok(())
    }
}

/// 32 ビットの即値を文にする。
///
/// # 契約
/// - 変える: text
/// - 後: `l(` と `)` の間に、小数か整数なら `, `、形から選ぶなら `,` で区切った値 @test(sake::guests d3dasm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれでも
#[flux_rs::spec(fn(&mut Text, Look, Numbers, &[u32]))]
fn write_literal(text: &mut Text, look: Look, numbers: Numbers, values: &[u32]) {
    let shown: Vec<String> = values.iter().map(|&value| number(numbers, look.has(Style::Hex), value)).collect();
    text.push("l");
    let shown = format!("({})", shown.join(if numbers == Numbers::Guess { "," } else { ", " }));
    text.mark(LITERAL, &shown);
}

/// 64 ビットの即値を文にする。
///
/// # 契約
/// - 拒む: 字が [`WIDE`] を越えれば [`Stop::Strange`] (Windows は後ろの引数の番号も失う)
/// - 変える: text
/// - 後: `d(` と `)` の間に、4 語なら `l` の付いた 2 つの倍精度、1 語なら単精度として読んだ値。16 進なら語のまま @test(sake::guests d3dasm::the_default_host_matches_windows)
/// - 失敗: 変えうる text — 途中まで書く
///
/// 篩型で絞らない: 値はどれでも
#[flux_rs::spec(fn(&mut Text, Look, &[u32]) -> Result<(), Stop>)]
fn write_wide(text: &mut Text, look: Look, values: &[u32]) -> Result<(), Stop> {
    let shown = match values {
        _ if look.has(Style::Hex) => values.iter().map(|value| format!("0x{value:08x}")).collect::<Vec<_>>().join(", "),
        &[a, b, c, d] => {
            let [first, second] = [(a, b), (c, d)].map(|(low, high)| double(u64::from(low) | u64::from(high) << 32));
            format!("{first}l, {second}l")
        }
        _ => values.iter().map(|&value| single(value)).collect::<Vec<_>>().join(", "),
    };
    if shown.len() > WIDE {
        return Err(Stop::Strange);
    }
    text.push("d");
    text.mark(LITERAL, &format!("({shown})"));
    Ok(())
}

/// レジスタの名前と番号を文にする。
///
/// # 契約
/// - 変える: text
/// - 後: 名前と、並べ方のとおりの番号。5.1 の版の資源は大文字 @test(sake::guests d3dasm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも
#[flux_rs::spec(fn(&mut Text, Look, &str, Order, &[Index]))]
fn write_register(text: &mut Text, look: Look, name: &str, order: Order, indexes: &[Index]) {
    if look.ranged && matches!(name, "t" | "s" | "u" | "cb") { text.push(&name.to_ascii_uppercase()) } else { text.push(name) }
    for (place, index) in indexes.iter().enumerate() {
        let boxed = match order {
            Order::Joined => false,
            Order::Boxed => indexes.len() > 1,
            Order::Array => place > 0,
            Order::This => place > 0 || indexes.len() == 1,
        };
        match index {
            Index::Fixed(number) if boxed => text.push(&format!("[{}]", decimal(*number))),
            Index::Fixed(number) => text.push(&decimal(*number)),
            Index::Wide => {}
            Index::Moved(mover, offset) => {
                text.push("[");
                write_mover(text, *mover);
                text.push(&format!(" + {}]", decimal(*offset)));
            }
        }
    }
}

/// 番号に足すレジスタを文にする。
///
/// # 契約
/// - 変える: text
/// - 後: 名前・番号・要素・精度。二つ目の番号は `x` なら `[]` の中 @test(sake::guests d3dasm::the_default_host_matches_windows)
///
/// 篩型で絞らない: レジスタはどの値でも
#[flux_rs::spec(fn(&mut Text, Mover))]
fn write_mover(text: &mut Text, mover: Mover) {
    let Mover { name, register, second, component, precision } = mover;
    let register = decimal(register);
    text.push(&match second {
        None => format!("{name}{register}"),
        Some(second) if name == "x" => format!("{name}{register}[{}]", decimal(second)),
        Some(second) => format!("{name}_{}_{register}", decimal(second)),
    });
    text.push(".");
    text.push(component);
    if precision != 0 {
        text.mark(NOTE, &format!(" {{{}}}", names::precision(precision)));
    }
}
