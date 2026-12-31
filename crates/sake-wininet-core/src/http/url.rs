//! 要求の URL (INTERNET_OPTION_URL)。

use sake_num::{Absent, OrAbsent as _};

/// URL の形が測った外なら。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unmeasured;

/// 小文字の 16 進の `%xx`。
fn escaped(out: &mut Vec<u8>, byte: u8) {
    let digit = |nibble: u8| if nibble < 10 { b'0'.saturating_add(nibble) } else { b'a'.saturating_add(nibble.saturating_sub(10)) };
    out.extend([b'%', digit(byte >> 4), digit(byte & 0xf)]);
}

/// 相手の名前の形: 英字は小文字にし、区切りに読める字と表示できない字は `%xx` にする。
fn host_form(out: &mut Vec<u8>, host: &[u8]) {
    for &byte in host {
        match byte {
            0..=b' ' | b'"' | b'#' | b'%' | b'/' | b'<' | b'>' | b'?' | b'@' | b'\\' | b'^' | b'`' | b'{' | b'|' | b'}' | 0x7f.. => escaped(out, byte),
            _ => out.push(byte.to_ascii_lowercase()),
        }
    }
}

/// 道の部分の `.` と `..` を解く。
pub(super) fn resolved(path: &[u8]) -> Result<Vec<u8>, Unmeasured> {
    let mut segments: Vec<&[u8]> = Vec::new();
    let parts: Vec<&[u8]> = path.strip_prefix(b"/").absent(Absent::NotFound, path).split(|&byte| byte == b'/').collect();
    let last = parts.len().saturating_sub(1);
    for (at, part) in parts.into_iter().enumerate() {
        match part {
            b"." | b".." if at == last => return Err(Unmeasured),
            b"." => {}
            b".." => {
                if segments.pop().is_none() {
                    return Err(Unmeasured);
                }
            }
            _ => segments.push(part),
        }
    }
    let mut out = Vec::new();
    for segment in segments {
        out.push(b'/');
        out.extend_from_slice(segment);
    }
    if out.is_empty() {
        out.push(b'/');
    }
    Ok(out)
}

/// 道の形: タブと改行は除き、`\` は `/`、空白は `%20`、先頭の `/` を足し、`?`・`#` の前の `.` と `..` を解く。
fn path_form(out: &mut Vec<u8>, path: &[u8]) -> Result<(), Unmeasured> {
    let mut cleaned = Vec::new();
    for &byte in path {
        match byte {
            b'\t' | b'\r' | b'\n' => {}
            b'\\' => cleaned.push(b'/'),
            _ => cleaned.push(byte),
        }
    }
    let cut = cleaned.iter().position(|&byte| matches!(byte, b'?' | b'#')).absent(Absent::NotFound, cleaned.len());
    let Some((before, after)) = cleaned.split_at_checked(cut) else { return Err(Unmeasured) };
    if after.windows(2).any(|pair| pair == b"/.") {
        return Err(Unmeasured);
    }
    let mut joined = if before.is_empty() { b"/".to_vec() } else { resolved(before)? };
    joined.extend_from_slice(after);
    for byte in joined {
        if byte == b' ' {
            escaped(out, byte);
        } else {
            out.push(byte);
        }
    }
    Ok(())
}

/// 要求の道を、URL に書く形 (`.`・`..` を解き、空白は `%20`) にする。
///
/// # 契約
/// - 後: もう一度通しても変わらない @test(a_canonical_path_is_a_fixed_point)
pub(super) fn canonical_path(path: &[u8]) -> Result<Vec<u8>, Unmeasured> {
    let mut out = Vec::new();
    path_form(&mut out, path)?;
    Ok(out)
}

/// 要求の行き先。
pub struct Target<'a> {
    /// INTERNET_FLAG_SECURE。
    pub secure: bool,
    /// 接続の相手。
    pub host: &'a [u8],
    /// 接続のポート。
    pub port: u16,
    /// 要求の道。
    pub path: &'a [u8],
}

impl Target<'_> {
    /// 要求の URL。既定のポート (`http` は 80、`https` は 443) は書かない。
    ///
    /// # 契約
    /// - 拒む: 末尾の `.`・`..`、根より上の `..`、`?`・`#` の後の `/.` は [`Unmeasured`]
    /// - 後: `http://` か `https://` で始まり、空白を含まない @test(urls_have_no_space)
    pub fn url(&self) -> Result<Vec<u8>, Unmeasured> {
        let (mut out, usual) = if self.secure { (b"https://".to_vec(), 443) } else { (b"http://".to_vec(), 80) };
        host_form(&mut out, self.host);
        if self.port != usual {
            out.push(b':');
            out.extend(self.port.to_string().bytes());
        }
        path_form(&mut out, self.path)?;
        Ok(out)
    }
}
