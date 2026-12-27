//! 字句の並び。`#version` の行を先に読み、残りを前処理の字句の切り出しに渡す。

use sake_shader::preprocess::{Expander, Kind as Lexed, State, Stop, sealed};

use crate::Refused;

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

/// `#version` の行なら、その版。版の行は最初の行にだけ書け、`#` で始まる他の行は読まない。
fn versioned(number: usize, line: &[u8]) -> Result<Option<Version>, Refused> {
    let text = line.trim_ascii();
    if text.first() != Some(&b'#') {
        return Ok(None);
    }
    let Some(rest) = text.strip_prefix(b"#version ") else {
        return Err(Refused::Directive);
    };
    if number != 0 {
        return Err(Refused::Directive);
    }
    match rest.trim_ascii() {
        b"110" => Ok(Some(Version::V110)),
        b"120" => Ok(Some(Version::V120)),
        _ => Err(Refused::Version),
    }
}

/// 版と、版の行を空の行にしたソース。
fn prepared(source: &[u8]) -> Result<(Version, Vec<u8>), Refused> {
    let mut version = Version::default();
    let mut kept = Vec::with_capacity(source.len());
    let mut line = Vec::new();
    let mut number = 0_usize;
    let mut underscore = false;
    for &byte in source {
        if byte == 0 || (underscore && byte == b'_') {
            return Err(Refused::Name);
        }
        underscore = byte == b'_';
        if byte == b'\n' {
            match versioned(number, &line)? {
                Some(named) => version = named,
                None => kept.append(&mut line),
            }
            line.clear();
            kept.push(byte);
            number = number.saturating_add(1);
        } else {
            line.push(byte);
        }
    }
    match versioned(number, &line)? {
        Some(named) => version = named,
        None => kept.append(&mut line),
    }
    Ok((version, kept))
}

/// ソースの版と字句。
pub(crate) fn tokens(source: &[u8]) -> Result<(Version, Vec<Token>), Refused> {
    let (version, text) = prepared(source)?;
    let mut state = State::new(sealed(&text), b"shader", Vec::new(), false);
    let mut expander = Expander::default();
    let mut all = Vec::new();
    loop {
        let token = match expander.next(&mut state) {
            Ok(read) => read.token,
            Err(Stop::Open(_) | Stop::Failed | Stop::Invalid | Stop::Long | Stop::Refused(_)) => return Err(Refused::Directive),
        };
        let bytes = || state.sources.bytes(token.text).to_vec();
        all.push(match token.kind {
            Lexed::End => break,
            Lexed::Newline => continue,
            Lexed::Word => Token::Word(bytes()),
            Lexed::Integer => Token::Integer(bytes()),
            Lexed::Float => Token::Float(bytes()),
            Lexed::Mark => Token::Mark(bytes()),
            Lexed::String | Lexed::Quote => return Err(Refused::Syntax),
        });
    }
    if state.errors.is_empty() { Ok((version, all)) } else { Err(Refused::Directive) }
}
