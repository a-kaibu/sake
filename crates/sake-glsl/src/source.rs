//! 前処理の前のソース。コメントを空白にし、GLSL だけの指令の行 (`#version`・`#extension`・`#pragma`) を読んで空の行にする。
//! 他の指令は Direct3D の翻訳器と同じ前処理に任せる。

use crate::Refused;
use crate::tokens::Version;

/// コメントを空白にしたソース。行の数は変わらない。
fn uncommented(source: &[u8]) -> Vec<u8> {
    let mut made = Vec::with_capacity(source.len());
    let (mut line_comment, mut block_comment) = (false, false);
    let mut bytes = source.iter().copied().peekable();
    let mut before = 0_u8;
    while let Some(byte) = bytes.next() {
        if line_comment {
            // 行の終わりの `\` は、コメントを次の行へ続ける。
            if byte == b'\n' {
                line_comment = before == b'\\';
                made.push(byte);
            }
        } else if block_comment {
            if byte == b'*' && bytes.next_if_eq(&b'/').is_some() {
                block_comment = false;
                made.push(b' ');
            } else if byte == b'\n' {
                made.push(byte);
            }
        } else if byte == b'/' && bytes.next_if_eq(&b'/').is_some() {
            line_comment = true;
        } else if byte == b'/' && bytes.next_if_eq(&b'*').is_some() {
            block_comment = true;
        } else {
            made.push(byte);
        }
        if byte != b'\r' {
            before = byte;
        }
    }
    made
}

/// 指令の行の、指令の名前と残り。指令の行でなければ `None`。
fn directive(line: &[u8]) -> Option<(&[u8], &[u8])> {
    let rest = line.trim_ascii().strip_prefix(b"#")?.trim_ascii_start();
    let end = rest.iter().take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b'_').count();
    let (name, rest) = rest.split_at_checked(end)?;
    Some((name, rest.trim_ascii()))
}

/// `名前 : 働き` の働きが `behavior` なら、その名前。
fn asked<'a>(rest: &'a [u8], behavior: &[u8]) -> Option<&'a [u8]> {
    Some(rest.strip_suffix(behavior)?.trim_ascii_end().strip_suffix(b":")?.trim_ascii_end())
}

/// `#extension` の行。使えない拡張を求める指令の成否は、実装の持つ拡張で決まる。
fn extension(rest: &[u8]) -> Result<bool, Refused> {
    for behavior in [&b"enable"[..], b"warn", b"disable"] {
        if asked(rest, behavior).is_some() {
            return Ok(false);
        }
    }
    let everything = asked(rest, b"require") == Some(&b"all"[..]);
    Err(if everything { Refused::Invalid } else { Refused::Directive })
}

/// `#extension GL_ARB_shader_texture_lod` の行なら、使うか。互換パックはこの拡張を持つ (guest/gl2vtexture)。
fn lod_extension(rest: &[u8]) -> Option<bool> {
    for (behavior, wanted) in [(&b"require"[..], true), (b"enable", true), (b"warn", true), (b"disable", false)] {
        if asked(rest, behavior) == Some(&b"GL_ARB_shader_texture_lod"[..]) {
            return Some(wanted);
        }
    }
    None
}

/// 行を順に読んでいる途中。
#[derive(Default)]
struct Reading {
    version: Version,
    /// 指令か文を読んだ。`#version` はその前にだけ書ける。
    begun: bool,
    /// 開いている条件の指令の深さ。
    depth: usize,
    /// `GL_ARB_shader_texture_lod` を使う指令があった。
    lod: bool,
}

impl Reading {
    /// 一つの行を読み、前処理に渡すかを返す。
    fn line(&mut self, line: &[u8]) -> Result<bool, Refused> {
        let found = directive(line);
        let begun = self.begun;
        self.begun |= !line.trim_ascii().is_empty();
        // 拡張の名前のマクロが決まっているかは、実装の持つ拡張で決まる。
        let extensions = found.is_some_and(|(name, _)| name == b"extension");
        if !extensions && line.windows(3).any(|three| three == b"GL_") {
            return Err(Refused::Name);
        }
        let Some((name, rest)) = found else { return Ok(true) };
        match name {
            b"version" if self.depth == 0 => {
                if begun {
                    return Err(Refused::Invalid);
                }
                self.version = match rest {
                    b"110" => Version::V110,
                    b"120" => Version::V120,
                    _ => return Err(Refused::Version),
                };
                Ok(false)
            }
            b"extension" => {
                if let Some(wanted) = lod_extension(rest) {
                    self.lod = wanted;
                    return Ok(false);
                }
                extension(rest)
            }
            b"version" | b"pragma" => Ok(false),
            // 行の番号の付け替えは、C と数え方が違う。
            b"line" => Err(Refused::Directive),
            // 文字列にする `#` とつなぐ `##` は GLSL に無い。
            b"define" if rest.contains(&b'#') => Err(Refused::Directive),
            b"if" | b"ifdef" | b"ifndef" => {
                self.depth = self.depth.saturating_add(1);
                Ok(true)
            }
            b"endif" => {
                self.depth = self.depth.checked_sub(1).ok_or(Refused::Invalid)?;
                Ok(true)
            }
            // 何もしない指令。
            b"" if rest.is_empty() => Ok(false),
            _ => Ok(true),
        }
    }
}

/// 指令の決めること。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Header {
    pub(crate) version: Version,
    /// 画素の段でも `texture2DLod` などを読める (`GL_ARB_shader_texture_lod`)。
    pub(crate) lod: bool,
}

/// 指令の行と、前処理に渡すソース。
pub(crate) fn prepared(source: &[u8]) -> Result<(Header, Vec<u8>), Refused> {
    if source.contains(&0) {
        return Err(Refused::Name);
    }
    let code = uncommented(source);
    let mut reading = Reading::default();
    let mut kept = Vec::with_capacity(code.len());
    let mut line = Vec::new();
    for &byte in &code {
        if byte == b'\n' {
            if reading.line(&line)? {
                kept.append(&mut line);
            }
            line.clear();
            kept.push(byte);
        } else {
            line.push(byte);
        }
    }
    if reading.line(&line)? {
        kept.append(&mut line);
    }
    // 閉じていない条件の指令は、コンパイルに失敗する。
    if reading.depth == 0 { Ok((Header { version: reading.version, lod: reading.lod }, kept)) } else { Err(Refused::Invalid) }
}
