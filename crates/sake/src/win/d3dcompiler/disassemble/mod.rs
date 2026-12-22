//! D3DDisassemble の本文: シェーダーの本体の語の並びを、命令ごとの行の文にする純粋な関数。
//!
//! 命令の名前と引数の形は表 ([`opcodes`])、引数は [`operand`]、宣言は [`declare`]、付録の資料は [`data`] が持つ。文の形は
//! 番号・位置・色の旗で変わる ([`Look`])。

mod bindings;
mod code;
mod data;
mod declare;
mod heading;
mod instruction;
mod labels;
mod names;
mod numbers;
mod opcodes;
mod operand;
#[cfg(kani)]
mod proofs;
mod text;

use super::container::Container;
use super::part::Tag;
use super::reflection::{PROGRAMS, Reflection, Unread};

use self::text::{BODY, NOTE, OPCODE, Text};
use self::code::Code;

/// 逆アセンブルを止める理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stop {
    /// Windows が E_FAIL を答える本体。
    Fail,
    /// Windows が確かめずに外のメモリを読むか、落ちる本体。
    Strange,
}

/// 文の書き方の旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Style {
    /// 色の印 (HTML) を付ける。
    Colored,
    /// 命令の番号を付ける。
    Numbered,
    /// 位置を付ける。
    Placed,
    /// 見出しと終わりの注釈を書かない。
    Bare,
    /// 即値を 16 進で書く。
    Hex,
}

/// 文の書き方。
#[derive(Clone, Copy, Debug)]
pub(super) struct Look {
    /// D3DDisassemble の旗。
    flags: u32,
    /// 資源の番号が範囲と場所を持つ (5.1 の) 版か。
    ranged: bool,
}

impl Look {
    /// D3DDisassemble の旗 `flags` の書き方。
    ///
    /// # 契約
    /// - 拒む: 知らない旗があれば `None` @kani(d3dcompiler_looks)
    /// - 後: 旗のとおりの書き方。値の番号の旗 (0x2) と命令の数の旗 (0x10) は文を変えない @test(sake::guests d3dasmflags::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 旗はどの値でも (知らない旗を拒むのが仕事)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    pub(super) const fn of(flags: u32) -> Option<Self> {
        if flags & !0xF7 == 0 { Some(Self { flags, ranged: false }) } else { None }
    }

    /// `style` の旗があるか。
    ///
    /// # 契約
    /// - 後: その旗のビットが立っているか @test(sake::guests d3dasmflags::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数はどの値でも
    #[flux_rs::spec(fn(Self, Style) -> bool)]
    pub(super) const fn has(self, style: Style) -> bool {
        let bit = match style {
            Style::Colored => 0x1,
            Style::Numbered => 0x4,
            Style::Placed => 0x20,
            Style::Bare => 0x40,
            Style::Hex => 0x80,
        };
        self.flags & bit != 0
    }
}

/// 版の語 `version` の行。
///
/// # 契約
/// - 拒む: 無い段か、上の余りのビットの立った語なら `None` @test(sake::guests d3dasmflags::the_default_host_matches_windows)
/// - 後: 段の名前と版
///
/// 篩型で絞らない: 語はどの値でも (無い段は拒む)
#[flux_rs::spec(fn(u32) -> Option<String>)]
fn version_name(version: u32) -> Option<String> {
    let stage = match version >> 16 {
        0 => "ps",
        1 => "vs",
        2 => "gs",
        3 => "hs",
        4 => "ds",
        5 => "cs",
        _ => return None,
    };
    Some(format!("{stage}_{}_{}", version >> 4 & 0xF, version & 0xF))
}

/// 行の並びを書くもの。
struct Lines {
    /// 書く先。
    text: Text,
    /// 書き方。
    look: Look,
    /// 次の命令の番号。
    number: u32,
    /// 字下げの深さ。
    depth: usize,
}

impl Lines {
    /// `at` 語目からの行の先頭を書く。`counted` なら番号を付ける。
    ///
    /// # 契約
    /// - 変える: self
    /// - 後: 色の文では番号の注釈、番号の旗では 4 桁の番号か同じ幅の空白、位置の旗では 16 進の位置 @test(sake::guests d3dasmflags::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&mut Self, u32, bool))]
    fn start(&mut self, at: u32, counted: bool) {
        if counted && self.look.has(Style::Colored) {
            self.text.push(&format!("<!-- id={} -->", self.number));
        }
        if self.look.has(Style::Numbered) {
            if counted {
                self.text.mark(BODY, &format!("{:>4}{} ", self.number, if self.look.has(Style::Placed) { " " } else { ":" }));
            } else {
                self.text.push("      ");
            }
        }
        if self.look.has(Style::Placed) {
            self.text.mark(BODY, &format!("0x{:08X}: ", at.saturating_mul(4)));
        }
        if counted {
            self.number = self.number.saturating_add(1);
        }
    }

    /// `words` の次の命令を一行にする。
    ///
    /// # 契約
    /// - 拒む: 無い番号・長さ 0 の命令・引数を読めない命令ならその [`Stop`]
    /// - 後: 先頭・字下げ・命令・改行。字下げは、中に入る命令の後と出る命令の前で変わる @test(sake::guests d3dasmflags::the_default_host_matches_windows)
    /// - 変える: self, words
    /// - 失敗: 変えうる self — 途中まで書く。変えうる words — 途中まで読む
    ///
    /// 篩型で絞らない: 語はどの値でも
    #[flux_rs::spec(fn(&mut Self, &mut Code) -> Result<(), Stop>)]
    fn instruction(&mut self, words: &mut Code<'_>) -> Result<(), Stop> {
        let begin = *words;
        let token = words.next()?;
        let number = token & 0x7FF;
        let opcode = opcodes::opcode(number).ok_or(Stop::Strange)?;
        if number == data::NUMBER {
            let kind = token >> 11;
            self.start(begin.read(), kind == data::MESSAGE);
            self.text.mark(OPCODE, "");
            let length = words.next()?.max(2);
            let content = words.take(length.saturating_sub(2))?;
            data::write(&mut self.text, self.look, kind, &content);
            self.text.push("\n");
            return Ok(());
        }
        let length = token >> 24 & 0x7F;
        if length == 0 {
            return Err(Stop::Strange);
        }
        if matches!(number, 0x12 | 0x15 | 0x16 | 0x17) {
            self.depth = self.depth.saturating_sub(1);
        }
        self.start(begin.read(), opcode.plain.is_some());
        for _ in 0..self.depth {
            self.text.push("  ");
        }
        match opcode.plain {
            Some(plain) => instruction::write(words, &mut self.text, self.look, (number, token), opcode, plain)?,
            None => declare::write(words, &mut self.text, self.look, (number, token), opcode)?,
        }
        self.text.push("\n");
        if matches!(number, 0x12 | 0x1F | 0x30 | 0x4C) {
            self.depth = self.depth.saturating_add(1);
        }
        *words = begin.after(length)?;
        Ok(())
    }
}

/// 本体の外の、逆アセンブルの文に載る区画のうち、文の作り方を測っていないもの: 9 の代の本体・クラスの継ぎ・デバッグの情報・関数の集まり。
const FOREIGN: &[Tag] = &[*b"Aon9", *b"XNAS", *b"XNAP", *b"IFCE", *b"SDBG", *b"SPDB", *b"LIBF", *b"LIBH"];

/// 入れ物 `container` の文。`comments` は見出しに挟む注釈。
///
/// # 契約
/// - 拒む: 本体が無いか、Windows が断る本体なら [`Stop::Fail`]。[`FOREIGN`] の区画があるか、外のメモリを指す入れ物なら [`Stop::Strange`]
/// - 後: 本体の文。D3DReflect の読める入れ物なら、見出しと命令の数の注釈も付く @test(sake::guests d3dasmhead::the_default_host_matches_windows)
///
/// 篩型で絞らない: 入れ物は確かめたもので、区画の中身はどの値でも
#[flux_rs::spec(fn(&Container, Look, &[u8]) -> Result<Vec<u8>, Stop>)]
pub(super) fn text(container: &Container, look: Look, comments: &[u8]) -> Result<Vec<u8>, Stop> {
    if container.find(FOREIGN).is_some() {
        return Err(Stop::Strange);
    }
    let body = container.body(container.find(PROGRAMS).ok_or(Stop::Fail)?);
    let words: Vec<u32> = (0..).step_by(4).map_while(|at| body.word(at)).collect();
    let look = Look { ranged: words.first().is_some_and(|version| version & 0xFF >= 0x51), ..look };
    let headless = Look { flags: look.flags | 0x40, ..look };
    if look.has(Style::Bare) {
        return disassemble(&words, headless, &[], 0);
    }
    match Reflection::read(container) {
        Ok(shader) => disassemble(&words, look, &heading::heading(&shader, container, comments, look)?, shader.statistics.slots()),
        Err(Unread::Missing) => disassemble(&words, headless, &[], 0),
        Err(Unread::Broken) => Err(Stop::Strange),
    }
}

/// 本体の語 `body` の文。見出し `heading` を前に、命令の数 `slots` の注釈を後ろに書く。
///
/// # 契約
/// - 拒む: 読めない本体ならその [`Stop`]
/// - 後: 見出し・版・命令・命令の数の注釈の順の、NUL で終わる文。見出しの要らない書き方なら版と命令だけ @test(sake::guests d3dasmflags::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (読めない本体を拒むのが仕事)
#[flux_rs::spec(fn(&[u32], Look, &[u8], u32) -> Result<Vec<u8>, Stop>)]
fn disassemble(body: &[u32], look: Look, heading: &[u8], slots: u32) -> Result<Vec<u8>, Stop> {
    let mut words = Code::new(body);
    let version = words.next()?;
    let end = words.next()?;
    let mut text = Text::new(look.has(Style::Colored));
    if look.has(Style::Colored) {
        text.push("<pre><body bgcolor=\"#000000\">");
    }
    text.open(NOTE);
    if !look.has(Style::Bare) {
        text.bytes(heading);
    }
    text.close();
    text.open(BODY);
    let mut lines = Lines { text, look, number: 0, depth: 0 };
    lines.start(0, false);
    lines.text.push(&version_name(version).ok_or(Stop::Fail)?);
    lines.text.push("\n");
    while words.read() < end {
        lines.instruction(&mut words)?;
    }
    let mut text = lines.text;
    text.close();
    if !look.has(Style::Bare) {
        text.open(NOTE);
        text.push(&format!("// Approximately {} instruction slots used\n", slots.cast_signed()));
        text.close();
    }
    if text.colored() {
        text.push("</pre>");
    }
    let mut out = text.finish();
    out.push(0);
    Ok(out)
}

