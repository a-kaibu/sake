//! libiconv の、UTF-8-MAC (濁点などを分けて書く UTF-8) から UTF-8 への変換。macOS 26 の記録 (kikizake の mac/objc/iconv・
//! iconvcomposing・iconvedges) と同じ。
//!
//! 隣の文字と合わせられる間は一文字にまとめ (並べ替えはしない)、まとめ終えた文字を書く。次の文字が読めない誤りなら、
//! まとめている文字も書かない。2 バイトの番号に入らない文字は、その前の文字を書いた後で誤りにする。

pub mod compose;
pub mod decode;

use compose::Adjacent;
use sake_num::{Absent, OrAbsent as _};

/// `iconv_open` の引数のうち、この変換を指すもの。
pub const OPENED: (&[u8], &[u8]) = (b"UTF-8", b"UTF-8-MAC");

/// NULL の `iconv_close` の `errno` (`EBADF`)。libgit2 は、開いていない変換もこの形で閉じる。
pub const NO_CONVERTER: u8 = 9;

/// 変換が途中で終わる理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// 出力の場所が足りない (`E2BIG`)。
    TooBig,
    /// 文字の始まりが違うか、途中で切れている (`EINVAL`)。
    Invalid,
    /// 使えないバイトの並びか、移せない文字 (`EILSEQ`)。
    Illegal,
    /// 確かめていない並び。
    Unmeasured,
}

impl Fault {
    /// ゲストの `errno`。確かめていない並びには無い。
    ///
    /// # 契約
    /// - 後: macOS の番号 @test(faults_have_the_numbers_of_macos)
    #[must_use]
    pub const fn errno(self) -> Option<u8> {
        match self {
            Fault::TooBig => Some(7),
            Fault::Invalid => Some(22),
            Fault::Illegal => Some(92),
            Fault::Unmeasured => None,
        }
    }
}

/// 一回の `iconv` の結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Converted {
    /// 読んだバイト数。
    pub used: usize,
    /// 書くバイト。
    pub written: Vec<u8>,
    /// 途中で終わった理由 (全部を移せば `None`)。
    pub fault: Option<Fault>,
}

/// `input` を `room` バイトの場所へ。
///
/// # 契約
/// - 後: 書いたバイトは場所に入り、読んだバイトは文字の切れ目まで @test(conversion_matches_a_model)
#[must_use]
pub fn convert(input: &[u8], room: u64) -> Converted {
    let mut done = Converted { used: 0, written: Vec::new(), fault: None };
    while done.used < input.len() && done.fault.is_none() {
        done.fault = unit(input, room, &mut done).err();
    }
    done
}

/// まとまり一つを読んで書く。
fn unit(input: &[u8], room: u64, done: &mut Converted) -> Result<(), Fault> {
    let rest = |at| input.get(at..).absent_default(Absent::PastEnd);
    let start = decode::first(rest(done.used))?;
    if u16::try_from(start.code).is_err() {
        return Err(Fault::Illegal);
    }
    let (mut code, mut end) = (start.code, done.used.saturating_add(start.length));
    while end < input.len() {
        let next = decode::first(rest(end))?;
        let Some(both) = compose::compose(Adjacent { first: code, second: next.code }) else { break };
        (code, end) = (both, end.saturating_add(next.length));
    }
    let mut bytes = [0; 4];
    // (読んだ番号も表の文字も、文字として使える番号)
    let text = char::from_u32(code).ok_or(Fault::Unmeasured)?.encode_utf8(&mut bytes);
    if sake_num::len64(done.written.len().saturating_add(text.len())) > room {
        return Err(Fault::TooBig);
    }
    done.written.extend_from_slice(text.as_bytes());
    done.used = end;
    Ok(())
}

#[cfg(test)]
mod tests;
