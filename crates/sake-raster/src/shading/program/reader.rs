//! 命令の区画の語を [`Recipe`] に読む。

use super::{Binary, Lod, Moved, PARTS, Place, Read, Recipe, Sample, Stage, Step, System, Unary, Value, Write, Binding, Layout, Source};
use sake_num::host_len;

/// 命令と引数の入れ子や数の上限を決める、命令の数の上限。
const MOST_STEPS: usize = 65_536;

/// 語を前から読む。
#[derive(Clone, Copy, Debug)]
struct Tokens<'a>(&'a [u32]);

impl<'a> Tokens<'a> {
    /// 次の語。
    ///
    /// # 契約
    /// - 拒む: 語が無ければ `None`
    /// - 後: 次の語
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
    fn take(&mut self, count: usize) -> Option<Tokens<'a>> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(Tokens(taken))
    }

    /// 次の語を番号として読む。
    ///
    /// # 契約
    /// - 拒む: 語が無ければ `None`
    /// - 後: 次の語の値
    fn number(&mut self) -> Option<usize> {
        self.next().map(host_len)
    }
}

/// 語 `word` の `at` ビット目から `width` ビットの番号。
///
/// # 契約
/// - 後: 0 から 2^`width` - 1
fn bits(word: u32, at: u32, width: u32) -> usize {
    sake_num::host_len(word.unbounded_shr(at) & 1u32.unbounded_shl(width).wrapping_sub(1))
}

/// 引数の頭の語の、種類と要素の選び方と番号。
#[derive(Debug)]
struct Operand {
    /// 頭の語。
    token: u32,
    /// 符号と絶対値の印。
    change: usize,
    /// 番号。
    indexes: Vec<usize>,
    /// 最後の番号に足すレジスタ。
    moved: Option<Moved>,
    /// 即値。
    literal: [u32; PARTS],
}

/// 0 の即値 (構造の番号の無い読み書き)。
const ZERO: Read = Read { value: Value::Literal([0; PARTS]), absolute: false, negative: false };

/// 即値の種類。
const LITERAL: usize = 4;

impl Operand {
    /// 次の引数。
    ///
    /// # 契約
    /// - 拒む: 語が足りないか、受けない番号の表し方か、最後でない番号にレジスタを足すなら `None`
    /// - 後: 引数の頭と番号と即値 @test(the_used_shaders_are_read)
    /// - 失敗: 変えうる words — 途中まで読む
    fn read(words: &mut Tokens<'_>) -> Option<Self> {
        let token = words.next()?;
        let change = match token >> 31 {
            0 => 0,
            _ => bits(words.next().filter(|extra| extra & 0x3F == 1)?, 6, 8),
        };
        let mut literal = [0; PARTS];
        let mut indexes = Vec::new();
        let mut moved = None;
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
                if moved.is_some() {
                    return None;
                }
                let (index, added) = Self::index(words, bits(token, shift, 3))?;
                indexes.push(index);
                moved = added;
            }
        }
        Some(Operand { token, change, indexes, moved, literal })
    }

    /// 表し方 `form` の番号と、それに足すレジスタ。
    ///
    /// # 契約
    /// - 拒む: 即値・レジスタ・その和の他の表し方なら `None`
    /// - 後: 番号 (無ければ 0) とレジスタ @test(the_used_shaders_are_read)
    /// - 失敗: 変えうる words — 途中まで読む
    fn index(words: &mut Tokens<'_>, form: usize) -> Option<(usize, Option<Moved>)> {
        let number = match form {
            0 | 3 => words.number()?,
            2 => 0,
            _ => return None,
        };
        Some((number, if form == 0 { None } else { Some(Self::added(words)?) }))
    }

    /// 番号に足すレジスタ。
    ///
    /// # 契約
    /// - 拒む: 一時のレジスタの一つの要素でなければ `None`
    /// - 後: レジスタと要素 @test(the_used_shaders_are_read)
    /// - 失敗: 変えうる words — 途中まで読む
    fn added(words: &mut Tokens<'_>) -> Option<Moved> {
        let inner = Operand::read(words)?;
        let Place::Temp(temp) = inner.place()? else { return None };
        (inner.token & 0xF == 0xA && inner.change == 0).then(|| Moved { temp, part: bits(inner.token, 4, 2) })
    }

    /// 番号の指す置き場所。
    ///
    /// # 契約
    /// - 拒む: 値を持つレジスタでなければ `None`
    /// - 後: 種類と番号の置き場所 @test(the_used_shaders_are_read)
    fn place(&self) -> Option<Place> {
        Some(match (bits(self.token, 12, 8), self.moved, self.indexes.as_slice()) {
            (0, None, [at]) => Place::Temp(*at),
            (1, None, [at]) => Place::Input(*at),
            (2, None, [at]) => Place::Output(*at),
            (3, _, [array, at]) => Place::Array(*array, *at),
            (8, _, [slot, at]) => Place::Constant(*slot, *at),
            (9, _, [at]) => Place::Table(*at),
            (12, None, []) => Place::Depth,
            // 計算の段の糸の番号は、番号を持たない引数。宣言の順に入力のレジスタに置く。
            (kind, None, []) => Place::Input(thread(kind)?.1),
            _ => return None,
        })
    }

    /// 資源か取り方の口の番号。
    ///
    /// # 契約
    /// - 拒む: レジスタを足さない一つの番号でなければ `None`
    /// - 後: その番号 @test(the_used_shaders_are_read)
    const fn slot(&self) -> Option<usize> {
        match (self.moved, self.indexes.as_slice()) {
            (None, [slot]) => Some(*slot),
            _ => None,
        }
    }

    /// 並べ替えの四つの要素。
    ///
    /// # 契約
    /// - 拒む: 書く要素の覆いなら `None`
    /// - 後: 並べ替えか、一つの要素の四つの写し @test(the_used_shaders_are_read)
    fn parts(&self) -> Option<[usize; PARTS]> {
        match self.token & 0xF {
            0x6 => Some([4, 6, 8, 10].map(|at| bits(self.token, at, 2))),
            0xA => Some([bits(self.token, 4, 2); PARTS]),
            0x1 | 0x5 | 0x9 => Some([0; PARTS]),
            _ => None,
        }
    }
}

/// 引数の種類 `kind` の糸の番号と、それを置く入力のレジスタ。
///
/// # 契約
/// - 拒む: 糸の番号でない種類は `None`
/// - 後: 種類ごとの番号 @test(a_compute_shader_is_read)
const fn thread(kind: usize) -> Option<(System, usize)> {
    match kind {
        32 => Some((System::ThreadId, 0)),
        33 => Some((System::GroupId, 1)),
        34 => Some((System::ThreadInGroup, 2)),
        36 => Some((System::FlatInGroup, 3)),
        _ => None,
    }
}

/// 次の読む引数。
///
/// # 契約
/// - 拒む: 読める値でなければ `None`
/// - 後: 値と、符号と絶対値の印 @test(the_used_shaders_are_read)
/// - 失敗: 変えうる words — 途中まで読む
fn read(words: &mut Tokens<'_>) -> Option<Read> {
    let operand = Operand::read(words)?;
    let value = if bits(operand.token, 12, 8) == LITERAL {
        Value::Literal(operand.literal)
    } else {
        Value::Register { place: operand.place()?, moved: operand.moved, parts: operand.parts()? }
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

/// 次の、整数として読む引数。
///
/// # 契約
/// - 拒む: 読めないか、絶対値の印 (整数の命令には無い) があるなら `None`
/// - 後: 値と、2 の補数にする印 @test(the_used_shaders_are_read)
/// - 失敗: 変えうる words — 途中まで読む
fn integer(words: &mut Tokens<'_>) -> Option<Read> {
    read(words).filter(|read| !read.absolute)
}

/// 次の二つの書く引数 (整数の積と商の命令)。
///
/// # 契約
/// - 拒む: 書けないか、収める印があるか、番号にレジスタを足すなら `None`
/// - 後: 二つの書く先 @test(the_used_shaders_are_read)
/// - 失敗: 変えうる words — 途中まで読む
fn paired(words: &mut Tokens<'_>, saturate: bool) -> Option<(Write, Write)> {
    let (first, second) = (write(words, false)?, write(words, false)?);
    (!saturate && first.moved.is_none() && second.moved.is_none()).then_some((first, second))
}

/// 次の書く引数。
///
/// # 契約
/// - 拒む: 書ける場所でなければ `None`
/// - 後: 場所と覆い @test(the_used_shaders_are_read)
/// - 失敗: 変えうる words — 途中まで読む
fn write(words: &mut Tokens<'_>, saturate: bool) -> Option<Write> {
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
    Some(Write { place, moved: operand.moved, mask, saturate })
}

/// 引数一つの命令の番号。
///
/// # 契約
/// - 拒む: 他の命令なら `None`
/// - 後: 番号の命令 @test(the_used_shaders_are_read)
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
        83 => Binary::MaxUint,
        84 => Binary::MinUint,
        80 => Binary::AtLeastUint,
        85 => Binary::RightUint,
        87 => Binary::Xor,
        _ => return None,
    })
}

/// 一つの宣言。
#[derive(Clone, Copy, Debug)]
enum Declared {
    /// 2D の資源の口。
    View(usize),
    /// 定数のバッファの口と、読む数。
    Buffer(usize, usize),
    /// 取り方の口。
    Picker(usize),
    /// シェーダーの全体の旗。
    Flags,
    /// 頂点のバッファから来る入力。
    Fed(usize),
    /// 前の段から来る入力と、読む要素の覆い。
    Passed(usize, usize),
    /// 補間しない (三角形の初めの頂点の語のままの) 入力と、読む要素の覆い。
    Held(usize, usize),
    /// システムの作る入力。
    Made(usize, System),
    /// 出力。
    Output(usize),
    /// 位置の出力。
    Position(usize),
    /// 深さの出力。
    Depth,
    /// 一時のレジスタの数。
    Temps(usize),
    /// 番号で引く並びの番号と長さ。
    Array(usize, usize),
    /// 計算の段の一つの組の糸の数。
    Group([u32; 3]),
    /// 型のある、符号の無い整数の、バッファの順番の無い見え方の口。
    Store(usize),
    /// 計算の段の他のバッファの口。
    Bound(bool, usize, Layout),
}

impl Declared {
    /// 段 `stage` の頭の語 `token` の宣言。
    ///
    /// # 契約
    /// - 拒む: 宣言でないか、受けない宣言なら `None`
    /// - 後: 宣言の中身 @test(the_used_shaders_are_read)
    /// - 失敗: 変えうる words — 途中まで読む
    fn read(stage: Stage, token: u32, words: &mut Tokens<'_>) -> Option<Self> {
        Some(match token & 0x7FF {
            // 資源は 2D だけで、四つの要素とも標本は小数。
            88 if bits(token, 11, 5) == 3 && stage != Stage::Compute => {
                let slot = Operand::read(words)?.slot()?;
                if words.next()? != 0x5555 {
                    return None;
                }
                Self::View(slot)
            }
            // 計算の段の読む資源は、型のある符号の無い整数のバッファ (次元 1) と、構造の並びと、生の並び。
            88 if bits(token, 11, 5) == 1 && stage == Stage::Compute => {
                let slot = Operand::read(words)?.slot()?;
                if words.next()? != 0x4444 {
                    return None;
                }
                Self::Bound(false, slot, Layout::Typed)
            }
            157 | 161 if stage == Stage::Compute => Self::Bound(token & 0x7FF == 157, Operand::read(words)?.slot()?, Layout::Raw),
            158 | 162 if stage == Stage::Compute => {
                let slot = Operand::read(words)?.slot()?;
                Self::Bound(token & 0x7FF == 158, slot, Layout::Structured(words.next()?))
            }
            89 => {
                let operand = Operand::read(words)?;
                let (Place::Constant(slot, count), true) = (operand.place()?, operand.moved.is_none()) else { return None };
                Self::Buffer(slot, count)
            }
            90 => Self::Picker(Operand::read(words)?.slot()?),
            106 => Self::Flags,
            95 if stage == Stage::Compute => {
                let (system, at) = thread(bits(Operand::read(words)?.token, 12, 8))?;
                Self::Made(at, system)
            }
            95 => {
                let Place::Input(at) = Operand::read(words)?.place()? else { return None };
                Self::Fed(at)
            }
            155 if stage == Stage::Compute => Self::Group([words.next()?, words.next()?, words.next()?]),
            // バッファ (次元 1) で、四つの要素とも符号の無い整数のものだけ。
            156 if stage == Stage::Compute && bits(token, 11, 5) == 1 => {
                let slot = Operand::read(words)?.slot()?;
                if words.next()? != 0x4444 {
                    return None;
                }
                Self::Store(slot)
            }
            // 画素の入力は、遠近を直した平面 (2) と、補間しない値 (1)。
            98 if matches!(bits(token, 11, 4), 1 | 2) => {
                let operand = Operand::read(words)?;
                let Place::Input(at) = operand.place()? else { return None };
                let mask = bits(operand.token, 4, 4);
                if bits(token, 11, 4) == 1 { Self::Held(at, mask) } else { Self::Passed(at, mask) }
            }
            96 | 97 | 99 | 100 => {
                let operand = Operand::read(words)?;
                let Place::Input(at) = operand.place()? else { return None };
                match (words.next()?, stage) {
                    (1, Stage::Pixel) => Self::Made(at, System::Position),
                    // 番号は一つの語で、レジスタの x にある並びだけ。
                    (6, Stage::Vertex) if bits(operand.token, 4, 4) == 1 => Self::Made(at, System::VertexId),
                    (8, Stage::Vertex) if bits(operand.token, 4, 4) == 1 => Self::Made(at, System::InstanceId),
                    _ => return None,
                }
            }
            101 => match Operand::read(words)?.place()? {
                Place::Output(at) => Self::Output(at),
                Place::Depth => Self::Depth,
                Place::Temp(_) | Place::Input(_) | Place::Constant(..) | Place::Array(..) | Place::Table(_) => return None,
            },
            103 => {
                let (Place::Output(at), 1) = (Operand::read(words)?.place()?, words.next()?) else { return None };
                Self::Position(at)
            }
            104 => Self::Temps(words.number()?),
            105 => {
                let (at, len, 4) = (words.number()?, words.number()?, words.next()?) else { return None };
                Self::Array(at, len)
            }
            _ => return None,
        })
    }
}

/// レジスタ `at` の、覆い `mask` の要素を `into` に足す。
///
/// # 契約
/// - 後: 覆いの要素を番号の順に足した @test(the_used_shaders_are_read)
fn masked(into: &mut Vec<(usize, usize)>, at: usize, mask: usize) {
    for (part, bit) in (0..PARTS).zip([1, 2, 4, 8]) {
        if mask & bit != 0 {
            into.push((at, part));
        }
    }
}

impl Recipe {
    /// 宣言 `declared` を書く。
    ///
    /// # 契約
    /// - 拒む: 口の番号が 32 ビットを超えるか、番号で引く並びが番号の順でなければ `None`
    /// - 後: 宣言をシェーダーに書いた @test(the_used_shaders_are_read)
    fn declare(&mut self, declared: Declared) -> Option<()> {
        match declared {
            Declared::View(slot) => self.views.push(u32::try_from(slot).ok()?),
            Declared::Buffer(slot, count) => self.buffers.push((u32::try_from(slot).ok()?, u32::try_from(count).ok()?)),
            Declared::Picker(slot) => self.pickers.push(u32::try_from(slot).ok()?),
            Declared::Flags => {}
            Declared::Fed(at) => self.inputs = self.inputs.max(at.saturating_add(1)),
            Declared::Passed(at, mask) => {
                masked(&mut self.reads, at, mask);
                self.inputs = self.inputs.max(at.saturating_add(1));
            }
            Declared::Held(at, mask) => {
                masked(&mut self.holds, at, mask);
                self.inputs = self.inputs.max(at.saturating_add(1));
            }
            Declared::Made(at, system) => {
                self.systems.push((at, system));
                self.inputs = self.inputs.max(at.saturating_add(1));
            }
            Declared::Output(at) => self.outputs = self.outputs.max(at.saturating_add(1)),
            Declared::Position(at) => {
                self.position = Some(at);
                self.outputs = self.outputs.max(at.saturating_add(1));
            }
            Declared::Depth => self.depth = true,
            Declared::Group(sizes) => self.group = sizes,
            Declared::Store(slot) => self.stores.push(u32::try_from(slot).ok()?),
            Declared::Bound(written, slot, layout) => {
                let slot = u32::try_from(slot).ok()?;
                if written {
                    self.stores.push(slot);
                }
                self.bindings.push(Binding { written, slot, layout });
            }
            Declared::Temps(count) => self.temps = count,
            Declared::Array(at, len) => {
                if at != self.arrays.len() {
                    return None;
                }
                self.arrays.push(len);
            }
        }
        Some(())
    }
}

/// 読みかけのシェーダー。
#[derive(Debug)]
struct Reader {
    /// ここまでの答え。
    code: Recipe,
    /// 閉じていない条件と繰り返しの命令の番号。
    open: Vec<usize>,
}

impl Reader {
    /// 一番内の開いた命令 `at` の飛び先を、今の次の命令にする。
    ///
    /// # 契約
    /// - 拒む: 飛び先を持つ命令でなければ `None`
    /// - 後: `at` は次に足す命令へ飛ぶ @test(jumps_meet_their_ends)
    fn land(&mut self, at: usize) -> Option<()> {
        let next = self.code.steps.len();
        if let Step::If(_, _, to) | Step::Else(to) = self.code.steps.get_mut(at)? {
            *to = next;
            return Some(());
        }
        None
    }

    /// 口の種類と番号の指す、並べ方が `fits` を満たすバッファ。
    ///
    /// # 契約
    /// - 拒む: 宣言の無い口か、並べ方が合わなければ `None`
    /// - 後: 口と構造のバイト数 @test(a_compute_shader_is_read)
    fn declared<F: Fn(Layout) -> bool>(&self, operand: &Operand, fits: F) -> Option<Source> {
        let written = match bits(operand.token, 12, 8) {
            7 => false,
            30 => true,
            _ => return None,
        };
        let slot = u32::try_from(operand.slot()?).ok()?;
        let binding = self.code.bindings.iter().find(|binding| binding.written == written && binding.slot == slot)?;
        let stride = match binding.layout {
            Layout::Structured(stride) => stride,
            Layout::Typed | Layout::Raw => 4,
        };
        fits(binding.layout).then_some(Source { written, slot, stride })
    }

    /// 次の読む相手のバッファと、語の並べ替え。
    ///
    /// # 契約
    /// - 拒む: 合うバッファでなければ `None`
    /// - 後: 口と並べ替え @test(a_compute_shader_is_read)
    /// - 失敗: 変えうる words — 途中まで読む
    fn source<F: Fn(Layout) -> bool>(&self, words: &mut Tokens<'_>, fits: F) -> Option<(Source, [usize; PARTS])> {
        let operand = Operand::read(words)?;
        Some((self.declared(&operand, fits)?, operand.parts()?))
    }

    /// 次の書く相手のバッファと、書く語の数。
    ///
    /// # 契約
    /// - 拒む: 順番の無い見え方の合うバッファでないか、覆いが x から続く要素でなければ `None`
    /// - 後: 口と数 @test(a_compute_shader_is_read)
    /// - 失敗: 変えうる words — 途中まで読む
    fn target<F: Fn(Layout) -> bool>(&self, words: &mut Tokens<'_>, fits: F) -> Option<(Source, usize)> {
        let operand = Operand::read(words)?;
        let count = match bits(operand.token, 4, 4) {
            0x1 => 1,
            0x3 => 2,
            0x7 => 3,
            0xF => 4,
            _ => return None,
        };
        let source = self.declared(&operand, fits)?;
        source.written.then_some((source, count))
    }

    /// 頭の語 `token` の命令を読む。
    ///
    /// # 契約
    /// - 拒む: 受けない命令か引数、釣り合わない条件と繰り返しなら `None`
    /// - 後: 命令を足した @test(the_used_shaders_are_read) @test(jumps_meet_their_ends)
    /// - 失敗: 変えうる self, words — 途中まで読む
    fn step(&mut self, token: u32, words: &mut Tokens<'_>) -> Option<()> {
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
            if op.integral() && (step.1.absolute || step.2.absolute) {
                return None;
            }
            if op == Binary::AddInt && !step.1.negative && step.2.negative {
                Step::Two(Binary::SubtractInt, step.0, step.1, Read { negative: false, ..step.2 })
            } else {
                Step::Two(op, step.0, step.1, step.2)
            }
        } else {
            match opcode {
                13 if self.code.stage != Stage::Compute => {
                    self.code.discards = true;
                    Step::Discard(wanted, read(words)?)
                }
                15 => Step::Dot(2, write(words, saturate)?, read(words)?, read(words)?),
                16 => Step::Dot(3, write(words, saturate)?, read(words)?, read(words)?),
                17 => Step::Dot(4, write(words, saturate)?, read(words)?, read(words)?),
                50 => Step::Mad(write(words, saturate)?, read(words)?, read(words)?, read(words)?),
                35 | 82 => Step::IntMad(write(words, saturate)?, integer(words)?, integer(words)?, integer(words)?),
                38 | 81 => {
                    let (high, low) = paired(words, saturate)?;
                    Step::Product(opcode == 38, high, low, integer(words)?, integer(words)?)
                }
                78 => {
                    let (quotient, rest) = paired(words, saturate)?;
                    Step::Quotient(quotient, rest, integer(words)?, integer(words)?)
                }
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
                164 => {
                    let to = Operand::read(words)?;
                    let slot = to.slot()?;
                    // 順番の無い見え方で、四つの要素を書くものだけ。
                    if bits(to.token, 12, 8) != 30 || bits(to.token, 4, 4) != 0xF || !self.code.stores.contains(&u32::try_from(slot).ok()?) {
                        return None;
                    }
                    Step::Store(slot, integer(words)?, integer(words)?)
                }
                45 if self.code.stage == Stage::Compute => {
                    let to = write(words, saturate)?;
                    let element = integer(words)?;
                    let (source, parts) = self.source(words, |layout| layout == Layout::Typed)?;
                    Step::Fetch(to, source, element, parts)
                }
                165 => {
                    let to = write(words, saturate)?;
                    let offset = integer(words)?;
                    let (source, parts) = self.source(words, |layout| layout == Layout::Raw)?;
                    Step::Load(to, source, ZERO, offset, parts)
                }
                167 => {
                    let to = write(words, saturate)?;
                    let (index, offset) = (integer(words)?, integer(words)?);
                    let (source, parts) = self.source(words, |layout| matches!(layout, Layout::Structured(_)))?;
                    Step::Load(to, source, index, offset, parts)
                }
                166 => {
                    let (source, count) = self.target(words, |layout| layout == Layout::Raw)?;
                    let offset = integer(words)?;
                    Step::Poke(source, count, ZERO, offset, integer(words)?)
                }
                168 => {
                    let (source, count) = self.target(words, |layout| matches!(layout, Layout::Structured(_)))?;
                    let (index, offset) = (integer(words)?, integer(words)?);
                    Step::Poke(source, count, index, offset, integer(words)?)
                }
                178 | 179 => {
                    let to = write(words, saturate)?;
                    let operand = Operand::read(words)?;
                    let source = self.declared(&operand, |layout| layout != Layout::Typed)?;
                    if !source.written {
                        return None;
                    }
                    Step::Count(to, source.slot, opcode == 179)
                }
                58 => return Some(()),
                69 | 72 if self.code.stage != Stage::Compute => {
                    let to = write(words, saturate)?;
                    let at = read(words)?;
                    let resource = Operand::read(words)?;
                    let sampler = Operand::read(words)?;
                    let (view, slot) = (resource.slot()?, sampler.slot()?);
                    let lod = match opcode {
                        69 => Lod::Slopes,
                        _ => Lod::Given(read(words)?),
                    };
                    Step::Sample(Sample { to, at, view, parts: resource.parts()?, sampler: slot, lod })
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
/// - 拒む: 段 の版 4.0 でない、受けない宣言か命令、置き場所が宣言の外、終わりの無い並びなら `None`
/// - 後: 読んだシェーダー。番号で引かない置き場所は全て宣言の中 @test(the_used_shaders_are_read)
#[must_use]
pub fn parse(stage: Stage, words: &[u32]) -> Option<Recipe> {
    let mut rest = Tokens(words);
    let version = match stage {
        Stage::Vertex | Stage::Pixel => 0x40,
        Stage::Compute => 0x50,
    };
    if rest.next()? & 0xFF != version || rest.number()? != rest.0.len().checked_add(2)? {
        return None;
    }
    let code = Recipe {
        stage, steps: Vec::new(), temps: 0, arrays: Vec::new(), inputs: 0, outputs: 0, reads: Vec::new(), holds: Vec::new(), systems: Vec::new(), position: None, table: Vec::new(), buffers: Vec::new(), pickers: Vec::new(), views: Vec::new(),
        depth: false, discards: false, group: [0; 3], stores: Vec::new(), bindings: Vec::new(),
    };
    let mut reader = Reader { code, open: Vec::new() };
    while let Some(token) = rest.next() {
        // シェーダーの持つ定数の並びだけは、長さが次の語に在る。
        if token & 0x7FF == 53 {
            let mut body = rest.number()?.checked_sub(2).and_then(|count| rest.take(count))?;
            if bits(token, 11, 21) != 3 || !reader.code.table.is_empty() {
                return None;
            }
            while !body.0.is_empty() {
                reader.code.table.push([body.next()?, body.next()?, body.next()?, body.next()?]);
            }
            continue;
        }
        let mut body = bits(token, 24, 7).checked_sub(1).and_then(|count| rest.take(count))?;
        let mut more = token >> 31 != 0;
        while more {
            let extra = body.next()?;
            // 標本のずれは 0 だけ。計算の段の読む命令の、資源の次元と要素の型の語は読み飛ばす。
            let known = match extra & 0x3F {
                1 => extra & 0x001F_FFFF == 1,
                2 | 3 => stage == Stage::Compute,
                _ => false,
            };
            if !known {
                return None;
            }
            more = extra >> 31 != 0;
        }
        if matches!(token & 0x7FF, 88..=106 | 155..=158 | 161 | 162) {
            let declared = Declared::read(stage, token, &mut body)?;
            reader.code.declare(declared)?;
        } else {
            reader.step(token, &mut body)?;
            if !body.0.is_empty() || reader.code.steps.len() > MOST_STEPS {
                return None;
            }
        }
    }
    let Reader { code, open } = reader;
    // 計算の段は、1 から 1024 個の糸の数を宣言する。
    let grouped = stage != Stage::Compute || code.group.iter().try_fold(1u32, |threads, size| threads.checked_mul(*size)).is_some_and(|threads| (1..=1024).contains(&threads));
    (open.is_empty() && grouped && code.steps.last() == Some(&Step::Return)).then_some(code)
}
