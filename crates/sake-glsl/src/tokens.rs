//! 字句の並び。[`crate::source`] の読んだ残りを、Direct3D の翻訳器と同じ前処理に渡す。

use sake_shader::preprocess::{Expander, Kind as Lexed, State, Stop, defined, sealed};

use crate::Refused;
use crate::source::{Header, prepared};

/// 字句。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Token {
    /// 名前。
    Word(Vec<u8>),
    /// 整数。
    Integer(Vec<u8>),
    /// 小数。
    Float(Vec<u8>),
    /// 記号。
    Mark(Vec<u8>),
}

/// ソースの版。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Version {
    /// 1.10。版の行が無いものも。
    #[default]
    V110,
    /// 1.20。`int` の値を `float` の値にできる。
    V120,
}

/// 前処理の誤りの文 `errors` の断り。`#error` と知らない指令と `#include` は、GLSL でも必ず失敗する。
fn refusal(errors: &[u8]) -> Refused {
    let holds = |mark: &[u8]| errors.windows(mark.len()).any(|part| part == mark);
    if holds(b": error: ") || holds(b"error X1504") || holds(b"error X1505") { Refused::Invalid } else { Refused::Directive }
}

/// ソースの版と字句。
pub(crate) fn tokens(source: &[u8]) -> Result<(Header, Vec<Token>), Refused> {
    let (header, text) = prepared(source)?;
    let version = header.version;
    let mut state = State::new(sealed(&text), b"shader", Vec::new(), false);
    let number: &[u8] = if version == Version::V120 { b"120" } else { b"110" };
    if !defined(&mut state, &[(b"__VERSION__".to_vec(), number.to_vec())]).is_ok_and(|sound| sound) {
        return Err(Refused::Directive);
    }
    let mut expander = Expander::default();
    let mut all = Vec::new();
    loop {
        let token = match expander.next(&mut state) {
            Ok(read) => read.token,
            Err(Stop::Open(_) | Stop::Failed | Stop::Invalid | Stop::Long | Stop::Refused(_)) => return Err(refusal(&state.errors)),
        };
        let bytes = || state.sources.bytes(token.text).to_vec();
        let next = match token.kind {
            Lexed::End => break,
            Lexed::Newline => continue,
            Lexed::Word => Token::Word(bytes()),
            Lexed::Integer => Token::Integer(bytes()),
            Lexed::Float => Token::Float(bytes()),
            Lexed::Mark => Token::Mark(bytes()),
            Lexed::String | Lexed::Quote => return Err(Refused::Syntax),
        };
        // 前処理は `^^` を二つの `^` に分ける。
        let caret = Token::Mark(b"^".to_vec());
        if next == caret && all.last() == Some(&caret) {
            all.pop();
            all.push(Token::Mark(b"^^".to_vec()));
        } else {
            all.push(next);
        }
    }
    if state.errors.is_empty() { Ok((header, all)) } else { Err(refusal(&state.errors)) }
}
