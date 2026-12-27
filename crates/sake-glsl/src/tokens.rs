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

/// `#version` の行を空の行にして、ソースを返す。版の行は、最初の行にだけ書ける。
fn versioned(source: &[u8]) -> Result<Vec<u8>, Refused> {
    let mut kept = Vec::with_capacity(source.len());
    for (number, line) in source.split(|&byte| byte == b'\n').enumerate() {
        if number > 0 {
            kept.push(b'\n');
        }
        let text = line.trim_ascii();
        if !text.starts_with(b"#") {
            kept.extend_from_slice(line);
            continue;
        }
        let mut words = text.split(u8::is_ascii_whitespace).filter(|word| !word.is_empty());
        if number != 0 || words.next() != Some(b"#version".as_slice()) {
            return Err(Refused::Directive);
        }
        match (words.next(), words.next()) {
            (Some(b"110" | b"120"), None) => {}
            _ => return Err(Refused::Version),
        }
    }
    Ok(kept)
}

/// ソースの字句。
pub(crate) fn tokens(source: &[u8]) -> Result<Vec<Token>, Refused> {
    let text = versioned(source)?;
    if text.contains(&0) || text.windows(2).any(|pair| pair == b"__") {
        return Err(Refused::Name);
    }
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
    if state.errors.is_empty() { Ok(all) } else { Err(Refused::Directive) }
}
