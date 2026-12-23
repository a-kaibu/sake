//! ピクセルシェーダー 1.0 の文の組み立て (D3DXAssembleShader の中身)。ゲストのメモリに触れない、文から語と知らせへの関数。
//!
//! 文は、版 (`ps.1.0`・`ps_1_0`)、定数の宣言 `def`、テクスチャの宣言 `tex`、計算の命令 (`mov`・`add`・`sub`・`mul`・`dp3`) の並び。
//! ps_1_0 は ps_1_1 として組み立て、そのことを知らせる。文法の誤りはそこで止まり、検査の誤りは続けて知らせる
//! (guest/asmps10.golden)。Windows で答えを測っていない書き方と誤りの重なりは `Refusal` で止める。

mod check;
mod fault;
mod lexer;
mod operand;
#[cfg(kani)]
mod proofs;


use self::check::Written;
use self::fault::Fault;
use self::lexer::{Lexer, Placed, Token};
use self::operand::{Channels, Reading, Register, Selector, destination, mask, reads, register, selector, source};

/// 組み立てが答えを決められないソース。sake は d3dx9 の扱わない使い方にする。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 誤りの組み合わせ (続けて何を知らせるかを測っていない)
    UnmeasuredErrors,
    /// 測っていないシェーダーの版・命令・書き方
    UnmeasuredSource,
}

/// D3DXERR_INVALIDDATA。
const D3DXERR_INVALIDDATA: u32 = 0x8876_0B59;
/// E_FAIL (文の終わりの検査の誤り)。
const E_FAIL: u32 = 0x8000_4005;

/// 語の先頭 (ピクセルシェーダー 1.1)。
const VERSION_1_1: u32 = 0xFFFF_0101;
/// 語の終わり (D3DSIO_END)。
const FINISH: u32 = 0x0000_FFFF;
/// `def` の命令の語。
const DEFINE: u32 = 0x51;
/// `tex` の命令の語。
const SAMPLE: u32 = 0x42;

/// 組み立ての結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assembly {
    /// 出来た語か、失敗の値。
    pub outcome: Result<Vec<u32>, u32>,
    /// 知らせの文 (終わりの 0 は含まない)。
    pub messages: String,
}

/// 計算の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operation {
    /// 写す。
    Move,
    /// 足す。
    Add,
    /// 引く。
    Subtract,
    /// 掛ける。
    Multiply,
    /// 色の内積。
    Product,
}

impl Operation {
    /// 命令の語。
    ///
    /// # 契約
    /// - 後: D3DSIO_MOV・ADD・SUB・MUL・DP3 の番号 @test(sake::guests asmps10::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> u32{n: 1 <= n && n <= 8})]
    const fn word(self) -> u32 {
        match self {
            Operation::Move => 1,
            Operation::Add => 2,
            Operation::Subtract => 3,
            Operation::Multiply => 5,
            Operation::Product => 8,
        }
    }

    /// 二つめの読み元を取るか。
    ///
    /// # 契約
    /// - 後: `mov` の他は取る @test(sake::guests asmps10::the_default_host_matches_windows)
    const fn takes_two(self) -> bool {
        match self {
            Operation::Move => false,
            Operation::Add | Operation::Subtract | Operation::Multiply | Operation::Product => true,
        }
    }
}

/// 命令の名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mnemonic {
    /// `def`。
    Define,
    /// `tex`。
    Sample,
    /// 計算の命令。
    Compute(Operation),
}

/// 他のシェーダーの命令の名前 (Direct3D 9 の d3d9types.h の D3DSIO_*)。この版での答えは測っていない。
const OTHER_MNEMONICS: [&str; 69] = [
    "abs", "bem", "break", "breakc", "breakp", "call", "callnz", "cmp", "cnd", "crs", "dcl", "defb", "defi", "dp2add", "dp4", "dst", "dsx", "dsy",
    "else", "endif", "endloop", "endrep", "exp", "expp", "frc", "if", "ifc", "label", "lit", "log", "logp", "loop", "lrp", "m3x2", "m3x3", "m3x4",
    "m4x3", "m4x4", "mad", "max", "min", "mova", "nop", "nrm", "phase", "pow", "rcp", "rep", "ret", "rsq", "setp", "sge", "sgn", "sincos", "slt",
    "texbem", "texbeml", "texcoord", "texcrd", "texdepth", "texdp3", "texdp3tex", "texkill", "texld", "texldb", "texldd", "texldl", "texldp", "texm3x3",
];

/// 命令の名前を読む。
///
/// # 契約
/// - 拒む: 他の版か測っていない命令 (`tex` の仲間を含む) と、命令の名前の形でない語なら `UnmeasuredSource`
/// - 後: 命令。命令でない小文字の語は `None` (文法の誤り) @test(only_measured_mnemonics_answer)
fn mnemonic(word: &str) -> Result<Option<Mnemonic>, Refusal> {
    match word {
        "def" => Ok(Some(Mnemonic::Define)),
        "tex" => Ok(Some(Mnemonic::Sample)),
        "mov" => Ok(Some(Mnemonic::Compute(Operation::Move))),
        "add" => Ok(Some(Mnemonic::Compute(Operation::Add))),
        "sub" => Ok(Some(Mnemonic::Compute(Operation::Subtract))),
        "mul" => Ok(Some(Mnemonic::Compute(Operation::Multiply))),
        "dp3" => Ok(Some(Mnemonic::Compute(Operation::Product))),
        _ if OTHER_MNEMONICS.contains(&word) || word.starts_with("tex") || !plain(word) => Err(Refusal::UnmeasuredSource),
        _ => Ok(None),
    }
}

/// 誤りの知らせに出る形を測った語か: 小文字と数字だけの語。
///
/// # 契約
/// - 後: 小文字と数字だけなら真 @test(only_measured_mnemonics_answer)
fn plain(word: &str) -> bool {
    word.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
}

/// 文の途中で止まる理由。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Halt {
    /// Windows で測っていない。
    Case(Refusal),
    /// 文法の誤りとその行。
    Syntax(Fault, u32),
}

impl From<Refusal> for Halt {
    /// 測っていない使い方。
    fn from(case: Refusal) -> Halt {
        Halt::Case(case)
    }
}

/// 命令の引数の所の語 `placed` が文法に合わないときの止まり方。
///
/// # 契約
/// - 後: 小文字の語と `,` は `UnexpectedToken`、文の終わりは `UnexpectedEnd`、他は測っていない @test(sake::guests asmps10::the_default_host_matches_windows)
fn unexpected(placed: Placed<'_>) -> Halt {
    let fault = match placed.token {
        Token::Word(word) if plain(word) => Fault::UnexpectedToken(word.to_owned()),
        Token::Comma => Fault::UnexpectedToken(",".to_owned()),
        Token::End => Fault::UnexpectedEnd,
        Token::Word(_) | Token::Number(_) => return Halt::Case(Refusal::UnmeasuredSource),
    };
    Halt::Syntax(fault, placed.line)
}

/// 組み立ての途中。
struct Assembler<'a> {
    lexer: Lexer<'a>,
    written: Written,
    words: Vec<u32>,
    /// 検査の誤りとその行。
    faults: Vec<(Fault, u32)>,
}

impl<'a> Assembler<'a> {
    /// 版の後ろの全ての命令を組み立て、文の終わりの行を返す。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りか、測っていない書き方なら `Halt`
    /// - 後: 全ての命令の語を足し、検査の誤りを並べた。返すのは文の終わりの行 @test(sake::guests asmps10::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 前の命令を足した後で止まる
    ///
    /// 篩型で絞らない: 行はどの値でも (知らせに載せるだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<u32, Halt>)]
    fn instructions(&mut self) -> Result<u32, Halt> {
        loop {
            let placed = self.lexer.next()?;
            let line = placed.line;
            let word = match placed.token {
                Token::End => return Ok(line),
                Token::Word(word) => word,
                Token::Comma | Token::Number(_) => return Err(unexpected(placed)),
            };
            match mnemonic(word)? {
                None => return Err(unexpected(placed)),
                Some(Mnemonic::Define) => self.define(line)?,
                Some(Mnemonic::Sample) => self.sample(line)?,
                Some(Mnemonic::Compute(operation)) => self.compute(operation, line)?,
            }
        }
    }

    /// 検査の誤りを一つ並べる。
    ///
    /// # 契約
    /// - 拒む: 書いていない印の読みの他の誤りが二つ以上になれば `UnmeasuredErrors`
    /// - 後: 誤りがあれば列の終わりへ足した @test(sake::guests asmps10::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 行はどの値でも (知らせに載せるだけ)
    #[flux_rs::spec(fn(&mut Self, Option<Fault>, u32) -> Result<(), Refusal>)]
    fn note(&mut self, fault: Option<Fault>, line: u32) -> Result<(), Refusal> {
        let Some(fault) = fault else { return Ok(()) };
        let alone = |fault: &Fault| !matches!(fault, Fault::Uninitialized { .. });
        if !self.faults.is_empty() && (alone(&fault) || self.faults.iter().any(|(fault, _)| alone(fault))) {
            return Err(Refusal::UnmeasuredErrors);
        }
        self.faults.push((fault, line));
        Ok(())
    }

    /// 登録の語を一つ読む。
    ///
    /// # 契約
    /// - 拒む: 文の終わりなら文法の誤り、登録でない語なら `UnmeasuredSource`
    /// - 後: 登録と `.` の後ろの文字。範囲の外の番号は誤りを並べて `None` @test(sake::guests asmps10::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 語を読んだ後で止まる
    fn operand(&mut self) -> Result<Option<(Register, &'a str)>, Halt> {
        let placed = self.lexer.next()?;
        let word = match placed.token {
            Token::Word(word) => word,
            Token::End => return Err(unexpected(placed)),
            Token::Comma | Token::Number(_) => return Err(Halt::Case(Refusal::UnmeasuredSource)),
        };
        match register(word)? {
            Reading::Register(register, suffix) => Ok(Some((register, suffix))),
            Reading::OutOfRange => {
                self.note(Some(Fault::InvalidRegister(word.to_owned())), placed.line)?;
                Ok(None)
            }
        }
    }

    /// `,` を一つ読む。
    ///
    /// # 契約
    /// - 拒む: `,` でなければ文法の誤り ([`unexpected`])
    /// - 後: `,` を読んだ @test(sake::guests asmps10::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 語を読んだ後で止まる
    fn comma(&mut self) -> Result<(), Halt> {
        let placed = self.lexer.next()?;
        if placed.token == Token::Comma { Ok(()) } else { Err(unexpected(placed)) }
    }

    /// `def c0, x, y, z, w`。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りか、数でない引数、印の付いた書き先なら `Halt`
    /// - 後: 命令の語・書き先・四つの単精度の数を足した @test(sake::guests asmps10::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 語を足した後で止まる
    ///
    /// 篩型で絞らない: 行はどの値でも (知らせに載せるだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Halt>)]
    fn define(&mut self, line: u32) -> Result<(), Halt> {
        let target = self.operand()?;
        let mut values = [0; 4];
        for value in &mut values {
            self.comma()?;
            let Token::Number(number) = self.lexer.next()?.token else { return Err(Halt::Case(Refusal::UnmeasuredSource)) };
            *value = number.to_bits();
        }
        let Some((register, suffix)) = target else { return Ok(()) };
        if !suffix.is_empty() {
            return Err(Halt::Case(Refusal::UnmeasuredSource));
        }
        let fault = self.written.define(register)?;
        self.note(fault, line)?;
        self.words.extend([DEFINE, destination(register, Channels::ALL)]);
        self.words.extend(values);
        Ok(())
    }

    /// `tex t0`。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りか、印の付いた書き先なら `Halt`
    /// - 後: 命令の語と書き先を足した @test(sake::guests asmps10::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 語を読んだ後で止まる
    ///
    /// 篩型で絞らない: 行はどの値でも (知らせに載せるだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Halt>)]
    fn sample(&mut self, line: u32) -> Result<(), Halt> {
        let Some((register, suffix)) = self.operand()? else { return Ok(()) };
        if !suffix.is_empty() {
            return Err(Halt::Case(Refusal::UnmeasuredSource));
        }
        let fault = self.written.sample(register)?;
        self.note(fault, line)?;
        self.words.extend([SAMPLE, destination(register, Channels::ALL)]);
        Ok(())
    }

    /// 計算の命令。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りか、測っていない印と選び方、測っていない誤りの重なりなら `Halt`
    /// - 後: 命令の語・書き先・読み元を足し、読み元・書き先の誤りを並べた @test(sake::guests asmps10::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 誤りを並べた後で止まる
    ///
    /// 篩型で絞らない: 行はどの値でも (知らせに載せるだけ)
    #[flux_rs::spec(fn(&mut Self, Operation, u32) -> Result<(), Halt>)]
    fn compute(&mut self, operation: Operation, line: u32) -> Result<(), Halt> {
        let target = self.operand()?;
        self.comma()?;
        let first = self.operand()?;
        let second = if operation.takes_two() {
            self.comma()?;
            Some(self.operand()?)
        } else {
            None
        };
        // 範囲の外の登録のある命令は語にしない (誤りは並べた)。
        let (Some((target, suffix)), Some(first)) = (target, first) else { return Ok(()) };
        let second = match second {
            Some(None) => return Ok(()),
            Some(Some(second)) => Some(second),
            None => None,
        };
        let product = operation == Operation::Product;
        let mask = mask(suffix)?;
        match (mask, product) {
            (Channels::ALL | Channels::COLOR, _) | (Channels::ALPHA, false) => {}
            (Channels::ALPHA, true) => self.note(Some(Fault::ProductMask), line)?,
            (_, false) => self.note(Some(Fault::DestinationMask), line)?,
            (_, true) => return Err(Halt::Case(Refusal::UnmeasuredErrors)),
        }
        self.words.extend([operation.word(), destination(target, mask)]);
        for (index, (register, suffix)) in core::iter::once(first).chain(second).enumerate() {
            let alpha = match (selector(suffix)?, index) {
                (Selector::Whole, _) => false,
                (Selector::Alpha, _) => true,
                (Selector::Blue, 0) if mask != Channels::ALPHA => {
                    self.note(Some(Fault::BlueSelector), line)?;
                    false
                }
                (Selector::Color, 0) => {
                    self.note(Some(Fault::SourceSwizzle), line)?;
                    false
                }
                (Selector::Blue | Selector::Color, _) => return Err(Halt::Case(Refusal::UnmeasuredSource)),
            };
            let fault = self.written.read(register, reads(mask, alpha, product))?;
            self.note(fault, line)?;
            self.words.push(source(register, alpha));
        }
        let fault = self.written.write(target, mask)?;
        self.note(fault, line)?;
        Ok(())
    }

    /// 命令を全て読み、文の終わりまで検査した結果の値と、並べる誤り。
    ///
    /// # 契約
    /// - 拒む: 測っていない書き方と誤りの重なりなら `Refusal`
    /// - 後: 文法の誤りと命令の検査の誤りは D3DXERR_INVALIDDATA、文の終わりの検査の誤りだけなら E_FAIL、誤りが無ければ `None`。範囲の外の登録の後は文の終わりを検査しない @test(sake::guests asmps10::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 命令を足した後で止まる
    ///
    /// 篩型で絞らない: 失敗の値は決まった二つだけ
    #[flux_rs::spec(fn(&mut Self) -> Result<Option<u32>, Refusal>)]
    fn run(&mut self) -> Result<Option<u32>, Refusal> {
        let line = match self.instructions() {
            Ok(line) => line,
            Err(Halt::Case(case)) => return Err(case),
            Err(Halt::Syntax(fault, line)) => {
                self.note(Some(fault), line)?;
                return Ok(Some(D3DXERR_INVALIDDATA));
            }
        };
        if self.faults.len() == 1 && self.faults.iter().all(|(fault, _)| matches!(fault, Fault::InvalidRegister(_))) {
            return Ok(Some(D3DXERR_INVALIDDATA));
        }
        let fault = self.written.finish()?;
        match (self.faults.is_empty(), fault) {
            (true, None) => Ok(None),
            (true, Some(fault)) => {
                self.faults.push((fault, line));
                Ok(Some(E_FAIL))
            }
            (false, None) => Ok(Some(D3DXERR_INVALIDDATA)),
            (false, Some(_)) => Err(Refusal::UnmeasuredErrors),
        }
    }
}

/// 文 `text` を組み立てる。
///
/// # 契約
/// - 拒む: 測っていない版・命令・書き方・誤りの重なりなら `Refusal`
/// - 後: 版の無い文は知らせ X2001 と D3DXERR_INVALIDDATA。他は知らせ X2015 の後に誤りの知らせを並べ、誤りが無ければ版 1.1 の語の列 @test(sake::guests asmps10::the_default_host_matches_windows) @test(messages_match_windows)
///
/// 篩型で絞らない: 文はどのバイト列でも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> Result<Assembly, Refusal>)]
pub fn assemble(text: &[u8]) -> Result<Assembly, Refusal> {
    let mut lexer = Lexer::new(text);
    let version = lexer.next()?;
    match version.token {
        Token::Word("ps.1.0" | "ps_1_0") => {}
        // 他の版の名前 (`ps`・`vs`・`fx`・`tx` で始まる語) は答えを測っていない。
        Token::Word(word) if ["ps", "vs", "fx", "tx"].iter().any(|kind| word.starts_with(kind)) => return Err(Refusal::UnmeasuredSource),
        Token::Word(_) | Token::End => {
            return Ok(Assembly { outcome: Err(D3DXERR_INVALIDDATA), messages: format!("({}): {}\n", version.line, Fault::VersionExpected) });
        }
        Token::Comma | Token::Number(_) => return Err(Refusal::UnmeasuredSource),
    }
    let mut assembler = Assembler { lexer, written: Written::NOTHING, words: vec![VERSION_1_1], faults: Vec::new() };
    let failure = assembler.run()?;
    let mut messages = format!("({}): warning X2015: ps_1_0 is no longer supported; using ps_1_1\n", version.line);
    for (fault, line) in &assembler.faults {
        messages.push_str(&format!("({line}): {fault}\n"));
    }
    let outcome = if let Some(result) = failure {
        Err(result)
    } else {
        assembler.words.push(FINISH);
        Ok(assembler.words)
    };
    Ok(Assembly { outcome, messages })
}

#[cfg(test)]
mod tests {
    use super::{Assembly, D3DXERR_INVALIDDATA, Refusal, E_FAIL, assemble, mnemonic};

    /// 知らせの文と返す値 (guest/asmps10.golden の read.*・end.*・def.twice)。
    #[test]
    fn messages_match_windows() {
        let warning = "(1): warning X2015: ps_1_0 is no longer supported; using ps_1_1\n";
        for (text, result, message) in [
            ("ps.1.0\nmov r0.rgb, c0\n", E_FAIL, "(3): error X5090: r0 must be written by shader. Uninitialized component(*): r/0 g/1 b/2 *a/3\n"),
            ("ps.1.0\nmov r1.a, c0\ndp3 r0, r1, c0\n", D3DXERR_INVALIDDATA, "(3): error X5036: Read of uninitialized components(*) in r1: *r/0 *g/1 *b/2 a/3\n"),
            ("ps.1.0\ndef c0, 1, 2, 3, 4\ndef c0, 5, 6, 7, 8\nmov r0, c0\n", D3DXERR_INVALIDDATA, "(3): error X5224: c0 already def'd in the shader. \n"),
        ] {
            assert_eq!(assemble(text.as_bytes()), Ok(Assembly { outcome: Err(result), messages: format!("{warning}{message}") }));
        }
    }

    /// 測った命令だけが答え、他の版の命令は止まり、命令でない語は文法の誤りになる。
    #[test]
    fn only_measured_mnemonics_answer() {
        assert!(matches!(mnemonic("dp3"), Ok(Some(_))));
        assert_eq!(mnemonic("foo"), Ok(None));
        for word in ["mad", "texm3x2pad", "mov_sat", "MOV", "r0.a"] {
            assert_eq!(mnemonic(word), Err(Refusal::UnmeasuredSource), "{word}");
        }
        for text in ["ps.1.1\nmov r0, c0\n", "vs.1.1\n", "ps.1.0\nmov r0, r1\nmov r0.rb, c0\n", "ps.1.0\nadd r0, c0, c1.rgb\n"] {
            assert!(assemble(text.as_bytes()).is_err(), "{text}");
        }
    }
}
