//! シェーダーの命令の語 (SHDR・SHEX の区画、版 4) を、実行する形の命令に読む。
//!
//! 語の並びは d3d11TokenizedProgramFormat.hpp (Windows SDK) のもの。受けるのは、実機と答えを比べた命令だけで、他は読まない。

use super::super::d3d11::dxbc::Stage;

/// 一つのレジスタの要素の数。
pub(super) const PARTS: usize = 4;
/// 命令と引数の入れ子や数の上限を決める、命令の数の上限。
const MOST_STEPS: usize = 65_536;

/// レジスタの置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    /// 一時のレジスタ。
    Temp(usize),
    /// 入力。
    Input(usize),
    /// 出力。
    Output(usize),
    /// 定数のバッファの口と、その中の番号。
    Constant(usize, usize),
    /// 番号で引く一時の並びと、その中の番号。
    Array(usize, usize),
    /// シェーダーの持つ定数の並びの中の番号。
    Table(usize),
    /// 画素の深さ。
    Depth,
}

/// 番号に足す一時のレジスタの要素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Moved {
    /// 番号を持つ一時のレジスタ。
    pub(super) temp: usize,
    /// その要素。
    pub(super) part: usize,
}

/// 読む値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Value {
    /// 即値の四つの要素。
    Literal([u32; PARTS]),
    /// レジスタの、並べ替えた四つの要素。
    Register {
        /// 置き場所。
        place: Place,
        /// 番号に足す値。
        moved: Option<Moved>,
        /// 要素の番号。
        parts: [usize; PARTS],
    },
}

/// 読む引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Read {
    /// 値。
    pub(super) value: Value,
    /// 絶対値にするか。
    pub(super) absolute: bool,
    /// 符号を変えるか (絶対値の後)。
    pub(super) negative: bool,
}

/// 書く引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Write {
    /// 置き場所。`None` は捨てる (null)。
    pub(super) place: Option<Place>,
    /// 番号に足す値。
    pub(super) moved: Option<Moved>,
    /// 書く要素。
    pub(super) mask: [bool; PARTS],
    /// 0 から 1 に収めるか。
    pub(super) saturate: bool,
}

/// 引数一つの命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unary {
    /// 写す。
    Move,
    /// 2 の冪。
    Exp,
    /// 小数の部分。
    Fraction,
    /// 小数を捨てた、符号のある整数。
    ToInt,
    /// 小数を捨てた、符号の無い整数。
    ToUint,
    /// 符号のある整数から。
    FromInt,
    /// 符号の無い整数から。
    FromUint,
    /// 2 を底とする対数。
    Log,
    /// 最も近い整数 (半分は偶数)。
    Nearest,
    /// 床。
    Floor,
    /// 天井。
    Ceil,
    /// 0 へ向けて捨てる。
    Trunc,
    /// 平方根の逆数。
    InverseRoot,
    /// 平方根。
    Root,
    /// 全てのビットの逆。
    Not,
    /// 整数の符号を変える。
    Negate,
}

/// 引数二つの命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Binary {
    /// 和。
    Add,
    /// 積。
    Mul,
    /// 商。
    Div,
    /// 小さい方。
    Min,
    /// 大きい方。
    Max,
    /// 等しい。
    Equal,
    /// 等しくない。
    Unequal,
    /// 小さい。
    Less,
    /// 小さくない。
    AtLeast,
    /// ビットの積。
    And,
    /// ビットの和。
    Or,
    /// ビットの排他的な和。
    Xor,
    /// 整数の和。
    AddInt,
    /// 整数の差 (符号の印のある和)。
    SubtractInt,
    /// 整数が等しい。
    EqualInt,
    /// 整数が等しくない。
    UnequalInt,
    /// 符号のある整数が小さい。
    LessInt,
    /// 符号のある整数が小さくない。
    AtLeastInt,
    /// 符号のある整数の小さい方。
    MinInt,
    /// 符号のある整数の大きい方。
    MaxInt,
    /// 符号の無い整数が小さい。
    LessUint,
    /// 符号の無い整数が小さくない。
    AtLeastUint,
    /// 左へずらす。
    Left,
    /// 符号を保って右へずらす。
    Right,
    /// 0 を入れて右へずらす。
    RightUint,
}

impl Binary {
    /// 整数の命令か。
    ///
    /// # 契約
    /// - 後: 引数を単精度でない語として読む命令なら真 @test(the_used_shaders_are_read)
    #[flux_rs::spec(fn(Self) -> bool)]
    const fn whole(self) -> bool {
        !matches!(self, Binary::Add | Binary::Mul | Binary::Div | Binary::Min | Binary::Max | Binary::Equal | Binary::Unequal | Binary::Less | Binary::AtLeast)
    }
}

/// 標本する段の決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lod {
    /// 隣の画素との座標の差から。
    Slopes,
    /// 渡した段。
    Given(Read),
}

/// 標本する命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sample {
    /// 書く先。
    pub(super) to: Write,
    /// 座標。
    pub(super) at: Read,
    /// 資源の口。
    pub(super) view: usize,
    /// 標本の並べ替え。
    pub(super) parts: [usize; PARTS],
    /// 取り方の口。
    pub(super) sampler: usize,
    /// 段の決め方。
    pub(super) lod: Lod,
}

/// 命令。飛び先は命令の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// 引数一つ。
    One(Unary, Write, Read),
    /// 引数二つ。
    Two(Binary, Write, Read, Read),
    /// 積に足す。
    Mad(Write, Read, Read, Read),
    /// 一つ目が 0 でなければ二つ目、0 なら三つ目。
    Choose(Write, Read, Read, Read),
    /// 初めの幾つかの要素の内積。
    Dot(usize, Write, Read, Read),
    /// 標本。
    Sample(Sample),
    /// 条件の真偽が合わない画素を捨てる印 (0 でないと捨てるなら真)。
    Discard(bool, Read),
    /// 条件が合う画素だけ続ける。合う画素が無ければ飛ぶ。
    If(bool, Read, usize),
    /// 残りの画素に替わる。無ければ飛ぶ。
    Else(usize),
    /// 条件の終わり。
    EndIf,
    /// 繰り返しの初め。
    Loop,
    /// 条件が合う画素は繰り返しから出る。
    Leave(bool, Read),
    /// 続ける画素があれば初めへ飛ぶ。
    EndLoop(usize),
    /// 終わり。
    Return,
}

/// システムの作る入力の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum System {
    /// 画素の位置 (SV_Position)。
    Position,
}

/// 読んだシェーダー。
#[derive(Debug, PartialEq, Eq)]
pub(in crate::win) struct Code {
    /// 段。
    pub(super) stage: Stage,
    /// 命令。
    pub(super) steps: Vec<Step>,
    /// 一時のレジスタの数。
    pub(super) temps: usize,
    /// 番号で引く並びの長さ。
    pub(super) arrays: Vec<usize>,
    /// 入力のレジスタの数。
    pub(super) inputs: usize,
    /// 出力のレジスタの数。
    pub(super) outputs: usize,
    /// 画素シェーダーの読む、頂点から来る入力のレジスタと要素。
    pub(super) reads: Vec<(usize, usize)>,
    /// システムの作る入力のレジスタ。
    pub(super) systems: Vec<(usize, System)>,
    /// 位置の出力のレジスタ (頂点)。
    pub(super) position: Option<usize>,
    /// シェーダーの持つ定数の並び。
    pub(super) table: Vec<[u32; PARTS]>,
    /// 定数のバッファの口と、読む数。
    pub(super) buffers: Vec<(u32, u32)>,
    /// 取り方の口。
    pub(super) pickers: Vec<u32>,
    /// 2D の資源の口。
    pub(super) views: Vec<u32>,
    /// 深さを書くか。
    pub(super) depth: bool,
    /// 画素を捨てるか。
    pub(super) discards: bool,
}

impl Code {
    /// 読む定数のバッファの口と、読む数。
    ///
    /// # 契約
    /// - 後: 宣言の順 @test(the_used_shaders_are_read)
    #[flux_rs::spec(fn(&Self) -> Vec<(u32, u32)>)]
    pub(in crate::win) fn constants(&self) -> Vec<(u32, u32)> {
        self.buffers.clone()
    }

    /// 標本する 2D の資源の口。
    ///
    /// # 契約
    /// - 後: 宣言の順 @test(the_used_shaders_are_read)
    #[flux_rs::spec(fn(&Self) -> impl Iterator<Item = u32>)]
    pub(in crate::win) fn views(&self) -> impl Iterator<Item = u32> {
        self.views.iter().copied()
    }

    /// 使う取り方の口。
    ///
    /// # 契約
    /// - 後: 宣言の順 @test(the_used_shaders_are_read)
    #[flux_rs::spec(fn(&Self) -> impl Iterator<Item = u32>)]
    pub(in crate::win) fn samplers(&self) -> impl Iterator<Item = u32> {
        self.pickers.iter().copied()
    }

    /// 頂点バッファから来る入力があるか。
    ///
    /// # 契約
    /// - 後: 入力のレジスタを読めば真 @test(the_used_shaders_are_read)
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(in crate::win) const fn fed(&self) -> bool {
        self.inputs != 0
    }
}

/// 語を前から読む。
#[derive(Clone, Copy, Debug)]
struct Words<'a>(&'a [u32]);

impl<'a> Words<'a> {
    /// 次の語。
    ///
    /// # 契約
    /// - 拒む: 語が無ければ `None`
    /// - 後: 次の語
    /// - 変える: self
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(&mut Self) -> Option<u32>)]
    fn next(&mut self) -> Option<u32> {
        let (&word, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(word)
    }

    /// 次の `count` 語。
    ///
    /// # 契約
    /// - 拒む: 語が足りなければ `None`
    /// - 後: その並び
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 数はどの値でも (足りないのを拒む)
    #[flux_rs::spec(fn(&mut Self, usize) -> Option<Words>)]
    fn take(&mut self, count: usize) -> Option<Words<'a>> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(Words(taken))
    }

    /// 次の語を番号として読む。
    ///
    /// # 契約
    /// - 拒む: 語が無ければ `None`
    /// - 後: 次の語の値
    /// - 変える: self
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(&mut Self) -> Option<usize>)]
    fn number(&mut self) -> Option<usize> {
        usize::try_from(self.next()?).ok()
    }
}

/// 語 `word` の `at` ビット目から `width` ビットの番号。
///
/// # 契約
/// - 後: 0 から 2^`width` - 1
///
/// 篩型で絞らない: 語はどの値でも (ビットを切り出すだけ)
#[flux_rs::spec(fn(u32, u32, u32) -> usize)]
fn bits(word: u32, at: u32, width: u32) -> usize {
    crate::guest::host_len(word.checked_shr(at).unwrap_or(0) & 1u32.checked_shl(width).unwrap_or(0).wrapping_sub(1))
}

/// 引数の頭の語の、種類と要素の選び方と番号。
#[derive(Debug)]
struct Operand {
    /// 頭の語。
    token: u32,
    /// 符号と絶対値の印。
    change: usize,
    /// 番号。
    indexes: Vec<(usize, Option<Moved>)>,
    /// 即値。
    literal: [u32; PARTS],
}

/// 即値の種類。
const LITERAL: usize = 4;

impl Operand {
    /// 次の引数。
    ///
    /// # 契約
    /// - 拒む: 語が足りないか、受けない番号の表し方なら `None`
    /// - 後: 引数の頭と番号と即値 @test(the_used_shaders_are_read)
    /// - 変える: words
    /// - 失敗: 変えうる words — 途中まで読む
    #[flux_rs::spec(fn(&mut Words) -> Option<Self>)]
    fn read(words: &mut Words<'_>) -> Option<Self> {
        let token = words.next()?;
        let change = match token >> 31 {
            0 => 0,
            _ => bits(words.next().filter(|extra| extra & 0x3F == 1)?, 6, 8),
        };
        let mut literal = [0; PARTS];
        let mut indexes = Vec::new();
        if bits(token, 12, 8) == LITERAL {
            match token & 3 {
                1 => literal = [words.next()?; PARTS],
                2 => {
                    for part in &mut literal {
                        *part = words.next()?;
                    }
                }
                _ => return None,
            }
        } else {
            for shift in [22, 25, 28].into_iter().take(bits(token, 20, 2)) {
                indexes.push(match bits(token, shift, 3) {
                    0 => (words.number()?, None),
                    2 => (0, Some(Self::moved(words)?)),
                    3 => {
                        let base = words.number()?;
                        (base, Some(Self::moved(words)?))
                    }
                    _ => return None,
                });
            }
        }
        Some(Operand { token, change, indexes, literal })
    }

    /// 番号に足すレジスタ。
    ///
    /// # 契約
    /// - 拒む: 一時のレジスタの一つの要素でなければ `None`
    /// - 後: レジスタと要素 @test(the_used_shaders_are_read)
    /// - 変える: words
    /// - 失敗: 変えうる words — 途中まで読む
    #[flux_rs::spec(fn(&mut Words) -> Option<Moved>)]
    fn moved(words: &mut Words<'_>) -> Option<Moved> {
        let inner = Operand::read(words)?;
        match (inner.place()?, inner.indexes.as_slice(), inner.token & 0xF, inner.change) {
            (Place::Temp(temp), [(_, None)], 0xA, 0) => Some(Moved { temp, part: bits(inner.token, 4, 2) }),
            _ => None,
        }
    }

    /// 番号の指す置き場所。
    ///
    /// # 契約
    /// - 拒む: 値を持つレジスタでなければ `None`
    /// - 後: 種類と番号の置き場所 @test(the_used_shaders_are_read)
    #[flux_rs::spec(fn(&Self) -> Option<Place>)]
    fn place(&self) -> Option<Place> {
        Some(match (bits(self.token, 12, 8), self.indexes.as_slice()) {
            (0, [(at, None)]) => Place::Temp(*at),
            (1, [(at, None)]) => Place::Input(*at),
            (2, [(at, None)]) => Place::Output(*at),
            (3, [(array, None), (at, _)]) => Place::Array(*array, *at),
            (8, [(slot, None), (at, _)]) => Place::Constant(*slot, *at),
            (9, [(at, _)]) => Place::Table(*at),
            (12, []) => Place::Depth,
            _ => return None,
        })
    }

    /// 並べ替えの四つの要素。
    ///
    /// # 契約
    /// - 拒む: 書く要素の覆いなら `None`
    /// - 後: 並べ替えか、一つの要素の四つの写し @test(the_used_shaders_are_read)
    #[flux_rs::spec(fn(&Self) -> Option<[usize; _]>)]
    fn parts(&self) -> Option<[usize; PARTS]> {
        match self.token & 0xF {
            0x6 => Some([4, 6, 8, 10].map(|at| bits(self.token, at, 2))),
            0xA => Some([bits(self.token, 4, 2); PARTS]),
            0x1 | 0x5 | 0x9 => Some([0; PARTS]),
            _ => None,
        }
    }

    /// 番号の最後の一つに足すレジスタ。
    ///
    /// # 契約
    /// - 後: 無ければ `None`
    #[flux_rs::spec(fn(&Self) -> Option<Moved>)]
    fn shift(&self) -> Option<Moved> {
        self.indexes.last().and_then(|(_, moved)| *moved)
    }
}

/// 次の読む引数。
///
/// # 契約
/// - 拒む: 読める値でなければ `None`
/// - 後: 値と、符号と絶対値の印 @test(the_used_shaders_are_read)
/// - 変える: words
/// - 失敗: 変えうる words — 途中まで読む
#[flux_rs::spec(fn(&mut Words) -> Option<Read>)]
fn read(words: &mut Words<'_>) -> Option<Read> {
    let operand = Operand::read(words)?;
    let value = if bits(operand.token, 12, 8) == LITERAL {
        Value::Literal(operand.literal)
    } else {
        Value::Register { place: operand.place()?, moved: operand.shift(), parts: operand.parts()? }
    };
    let (negative, absolute) = match operand.change {
        0 => (false, false),
        1 => (true, false),
        2 => (false, true),
        3 => (true, true),
        _ => return None,
    };
    Some(Read { value, absolute, negative })
}

/// 次の書く引数。
///
/// # 契約
/// - 拒む: 書ける場所でなければ `None`
/// - 後: 場所と覆い @test(the_used_shaders_are_read)
/// - 変える: words
/// - 失敗: 変えうる words — 途中まで読む
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Words, bool) -> Option<Write>)]
fn write(words: &mut Words<'_>, saturate: bool) -> Option<Write> {
    let operand = Operand::read(words)?;
    let place = match (bits(operand.token, 12, 8), operand.place()) {
        (13, _) => None,
        (_, Some(place @ (Place::Temp(_) | Place::Output(_) | Place::Array(..) | Place::Depth))) => Some(place),
        _ => return None,
    };
    let mask = match operand.token & 0xF {
        0x2 => [4, 5, 6, 7].map(|at| bits(operand.token, at, 1) == 1),
        // 要素が一つの場所 (深さ) か、捨てる先。
        0x0 | 0x1 => [true, false, false, false],
        _ => return None,
    };
    Some(Write { place, moved: operand.shift(), mask, saturate })
}

/// 引数一つの命令の番号。
///
/// # 契約
/// - 拒む: 他の命令なら `None`
/// - 後: 番号の命令 @test(the_used_shaders_are_read)
///
/// 篩型で絞らない: 番号はどの値でも (他は拒む)
#[flux_rs::spec(fn(u32) -> Option<Unary>)]
const fn unary(opcode: u32) -> Option<Unary> {
    Some(match opcode {
        25 => Unary::Exp,
        26 => Unary::Fraction,
        27 => Unary::ToInt,
        28 => Unary::ToUint,
        40 => Unary::Negate,
        43 => Unary::FromInt,
        47 => Unary::Log,
        54 => Unary::Move,
        59 => Unary::Not,
        64 => Unary::Nearest,
        65 => Unary::Floor,
        66 => Unary::Ceil,
        67 => Unary::Trunc,
        68 => Unary::InverseRoot,
        75 => Unary::Root,
        86 => Unary::FromUint,
        _ => return None,
    })
}

/// 引数二つの命令の番号。
///
/// # 契約
/// - 拒む: 他の命令なら `None`
/// - 後: 番号の命令 @test(the_used_shaders_are_read)
///
/// 篩型で絞らない: 番号はどの値でも (他は拒む)
#[flux_rs::spec(fn(u32) -> Option<Binary>)]
const fn binary(opcode: u32) -> Option<Binary> {
    Some(match opcode {
        0 => Binary::Add,
        1 => Binary::And,
        14 => Binary::Div,
        24 => Binary::Equal,
        29 => Binary::AtLeast,
        30 => Binary::AddInt,
        32 => Binary::EqualInt,
        33 => Binary::AtLeastInt,
        34 => Binary::LessInt,
        36 => Binary::MaxInt,
        37 => Binary::MinInt,
        39 => Binary::UnequalInt,
        41 => Binary::Left,
        42 => Binary::Right,
        49 => Binary::Less,
        51 => Binary::Min,
        52 => Binary::Max,
        56 => Binary::Mul,
        57 => Binary::Unequal,
        60 => Binary::Or,
        79 => Binary::LessUint,
        80 => Binary::AtLeastUint,
        85 => Binary::RightUint,
        87 => Binary::Xor,
        _ => return None,
    })
}

/// 読みかけのシェーダー。
#[derive(Debug)]
struct Reader {
    /// ここまでの答え。
    code: Code,
    /// 閉じていない条件と繰り返しの命令の番号。
    open: Vec<usize>,
}

impl Reader {
    /// 番号 `opcode` の宣言を読む。
    ///
    /// # 契約
    /// - 拒む: 宣言でないか、受けない宣言なら `None`
    /// - 後: 宣言をシェーダーに書いた @test(the_used_shaders_are_read)
    /// - 変える: self, words
    /// - 失敗: 変えうる self, words — 途中まで読む
    ///
    /// 篩型で絞らない: 語はどの値でも (受けないものは拒む)
    #[flux_rs::spec(fn(&mut Self, u32, &mut Words) -> Option<()>)]
    fn declare(&mut self, token: u32, words: &mut Words<'_>) -> Option<()> {
        let code = &mut self.code;
        let after = |at: usize| at.saturating_add(1);
        match token & 0x7FF {
            // 資源と、取り方と、定数のバッファと、全体の旗。
            88 => {
                // 2D だけ。
                if bits(token, 11, 5) != 3 {
                    return None;
                }
                let operand = Operand::read(words)?;
                let [(slot, None)] = operand.indexes.as_slice() else { return None };
                // 四つの要素とも、標本は小数。
                if words.next()? != 0x5555 {
                    return None;
                }
                code.views.push(u32::try_from(*slot).ok()?);
            }
            89 => {
                let operand = Operand::read(words)?;
                let [(slot, None), (count, None)] = operand.indexes.as_slice() else { return None };
                code.buffers.push((u32::try_from(*slot).ok()?, u32::try_from(*count).ok()?));
            }
            90 => {
                let operand = Operand::read(words)?;
                let [(slot, None)] = operand.indexes.as_slice() else { return None };
                code.pickers.push(u32::try_from(*slot).ok()?);
            }
            106 => {}
            // 入力。
            95 | 98 => {
                let operand = Operand::read(words)?;
                let Place::Input(at) = operand.place()? else { return None };
                // 画素の入力は、遠近を直した平面だけ。
                if token & 0x7FF == 98 {
                    if bits(token, 11, 4) != 2 {
                        return None;
                    }
                    for (part, bit) in (0..PARTS).zip([4, 5, 6, 7]) {
                        if bits(operand.token, bit, 1) == 1 {
                            code.reads.push((at, part));
                        }
                    }
                }
                code.inputs = code.inputs.max(after(at));
            }
            96 | 97 | 99 | 100 => {
                let Place::Input(at) = Operand::read(words)?.place()? else { return None };
                let system = match (words.next()?, code.stage) {
                    (1, Stage::Pixel) => System::Position,
                    _ => return None,
                };
                code.systems.push((at, system));
                code.inputs = code.inputs.max(after(at));
            }
            // 出力。
            101 => match Operand::read(words)?.place()? {
                Place::Output(at) => code.outputs = code.outputs.max(after(at)),
                Place::Depth => code.depth = true,
                Place::Temp(_) | Place::Input(_) | Place::Constant(..) | Place::Array(..) | Place::Table(_) => return None,
            },
            103 => {
                let (Place::Output(at), 1) = (Operand::read(words)?.place()?, words.next()?) else { return None };
                code.position = Some(at);
                code.outputs = code.outputs.max(after(at));
            }
            104 => code.temps = words.number()?,
            105 => {
                let (at, len, 4) = (words.number()?, words.number()?, words.next()?) else { return None };
                if at != code.arrays.len() {
                    return None;
                }
                code.arrays.push(len);
            }
            _ => return None,
        }
        Some(())
    }

    /// 一番内の開いた命令 `at` の飛び先を、今の次の命令にする。
    ///
    /// # 契約
    /// - 拒む: 飛び先を持つ命令でなければ `None`
    /// - 後: `at` は次に足す命令へ飛ぶ @test(jumps_meet_their_ends)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (外は拒む)
    #[flux_rs::spec(fn(&mut Self, usize) -> Option<()>)]
    fn land(&mut self, at: usize) -> Option<()> {
        let next = self.code.steps.len();
        match self.code.steps.get_mut(at)? {
            Step::If(_, _, to) | Step::Else(to) => *to = next,
            _ => return None,
        }
        Some(())
    }

    /// 頭の語 `token` の命令を読む。
    ///
    /// # 契約
    /// - 拒む: 受けない命令か引数、釣り合わない条件と繰り返しなら `None`
    /// - 後: 命令を足した @test(the_used_shaders_are_read) @test(jumps_meet_their_ends)
    /// - 変える: self, words
    /// - 失敗: 変えうる self, words — 途中まで読む
    ///
    /// 篩型で絞らない: 語はどの値でも (受けないものは拒む)
    #[flux_rs::spec(fn(&mut Self, u32, &mut Words) -> Option<()>)]
    fn step(&mut self, token: u32, words: &mut Words<'_>) -> Option<()> {
        let (opcode, saturate, wanted) = (token & 0x7FF, bits(token, 13, 1) == 1, bits(token, 18, 1) == 1);
        let here = self.code.steps.len();
        let step = if let Some(op) = unary(opcode) {
            let (to, from) = (write(words, saturate)?, read(words)?);
            // 整数を読む命令の符号の印は、値を読むときの印とは別の計算になる。
            if matches!(op, Unary::FromInt | Unary::FromUint | Unary::Not | Unary::Negate) && (from.negative || from.absolute) {
                return None;
            }
            Step::One(op, to, from)
        } else if let Some(op) = binary(opcode) {
            let step = (write(words, saturate)?, read(words)?, read(words)?);
            // 整数の命令の符号の印は 2 の補数で、値を読むときの印とは別の計算になる。
            if op.whole() && (step.1.negative || step.1.absolute || step.2.absolute || (step.2.negative && op != Binary::AddInt)) {
                return None;
            }
            if op == Binary::AddInt && step.2.negative {
                Step::Two(Binary::SubtractInt, step.0, step.1, Read { negative: false, ..step.2 })
            } else {
                Step::Two(op, step.0, step.1, step.2)
            }
        } else {
            match opcode {
                13 => {
                    self.code.discards = true;
                    Step::Discard(wanted, read(words)?)
                }
                15 => Step::Dot(2, write(words, saturate)?, read(words)?, read(words)?),
                16 => Step::Dot(3, write(words, saturate)?, read(words)?, read(words)?),
                17 => Step::Dot(4, write(words, saturate)?, read(words)?, read(words)?),
                50 => Step::Mad(write(words, saturate)?, read(words)?, read(words)?, read(words)?),
                55 => Step::Choose(write(words, saturate)?, read(words)?, read(words)?, read(words)?),
                31 => {
                    self.open.push(here);
                    Step::If(wanted, read(words)?, 0)
                }
                18 => {
                    let start = self.open.pop()?;
                    self.open.push(here);
                    self.code.steps.push(Step::Else(0));
                    let Step::If(..) = self.code.steps.get(start)? else { return None };
                    // 合う画素の無い条件は、替わる命令から続ける。
                    let Some(Step::If(_, _, to)) = self.code.steps.get_mut(start) else { return None };
                    *to = here;
                    return Some(());
                }
                21 => {
                    let start = self.open.pop()?;
                    self.land(start)?;
                    Step::EndIf
                }
                48 => {
                    self.open.push(here);
                    Step::Loop
                }
                3 => {
                    if !self.open.iter().any(|at| self.code.steps.get(*at) == Some(&Step::Loop)) {
                        return None;
                    }
                    Step::Leave(wanted, read(words)?)
                }
                22 => {
                    let start = self.open.pop()?;
                    let Step::Loop = self.code.steps.get(start)? else { return None };
                    Step::EndLoop(start.checked_add(1)?)
                }
                62 if self.open.is_empty() => Step::Return,
                58 => return Some(()),
                69 | 72 => {
                    let to = write(words, saturate)?;
                    let at = read(words)?;
                    let resource = Operand::read(words)?;
                    let sampler = Operand::read(words)?;
                    let ([(view, None)], [(slot, None)]) = (resource.indexes.as_slice(), sampler.indexes.as_slice()) else { return None };
                    let lod = match opcode {
                        69 => Lod::Slopes,
                        _ => Lod::Given(read(words)?),
                    };
                    Step::Sample(Sample { to, at, view: *view, parts: resource.parts()?, sampler: *slot, lod })
                }
                _ => return None,
            }
        };
        self.code.steps.push(step);
        Some(())
    }
}

/// 命令の区画の語 `words` を読む。
///
/// # 契約
/// - 拒む: 段 `stage` が頂点か画素でない、版 4.0 でない、受けない宣言か命令、置き場所が宣言の外、終わりの無い並びなら `None`
/// - 後: 読んだシェーダー。番号で引かない置き場所は全て宣言の中 @test(the_used_shaders_are_read)
///
/// 篩型で絞らない: 語はどの値でも (受けないものは拒む)
#[flux_rs::spec(fn(Stage, &[u32]) -> Option<Code>)]
pub(in crate::win) fn parse(stage: Stage, words: &[u32]) -> Option<Code> {
    let mut words = Words(words);
    if words.next()? & 0xFF != 0x40 || words.number()? != words.0.len().checked_add(2)? || !matches!(stage, Stage::Vertex | Stage::Pixel) {
        return None;
    }
    let code = Code {
        stage, steps: Vec::new(), temps: 0, arrays: Vec::new(), inputs: 0, outputs: 0, reads: Vec::new(), systems: Vec::new(), position: None, table: Vec::new(), buffers: Vec::new(), pickers: Vec::new(), views: Vec::new(),
        depth: false, discards: false,
    };
    let mut reader = Reader { code, open: Vec::new() };
    while let Some(token) = words.next() {
        // シェーダーの持つ定数の並びだけは、長さが次の語に在る。
        if token & 0x7FF == 53 {
            let mut body = words.number()?.checked_sub(2).and_then(|count| words.take(count))?;
            if bits(token, 11, 21) != 3 || !reader.code.table.is_empty() {
                return None;
            }
            while !body.0.is_empty() {
                reader.code.table.push([body.next()?, body.next()?, body.next()?, body.next()?]);
            }
            continue;
        }
        let mut body = bits(token, 24, 7).checked_sub(1).and_then(|count| words.take(count))?;
        if token >> 31 != 0 {
            // 標本のずれは 0 だけ。
            if body.next()? & 0x001F_FFFF != 1 {
                return None;
            }
        }
        if matches!(token & 0x7FF, 88..=106) {
            reader.declare(token, &mut body)?;
        } else {
            reader.step(token, &mut body)?;
            if !body.0.is_empty() || reader.code.steps.len() > MOST_STEPS {
                return None;
            }
        }
    }
    let Reader { code, open } = reader;
    (open.is_empty() && code.steps.last() == Some(&Step::Return)).then_some(code)
}
