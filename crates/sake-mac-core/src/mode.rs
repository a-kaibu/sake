//! `fopen` と `fdopen` の開き方の文字列。
//!
//! 確かめた形 (kikizake の組 `dynamic`): `r`・`w`・`a` の後に `b`、`w` には `x` も。それより先頭の文字がこの三つでない
//! ものは `EINVAL`。他の形は確かめていない。

/// 開き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// 読むだけ。
    Read,
    /// 書くだけ。無ければ作り、あれば中身を捨てる。
    Write,
    /// `Write` で、あれば `EEXIST`。
    Exclusive,
    /// 末尾に書き足す。無ければ作る。
    Append,
}

/// 開き方の文字列の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parsed {
    /// 分かった。
    Mode(Mode),
    /// `EINVAL`。
    Invalid,
    /// 確かめていない形。
    Unmeasured,
}

impl Mode {
    /// macOS の `open` の旗。
    ///
    /// # 契約
    /// - 後: 読むだけは `O_RDONLY`、他は `O_WRONLY | O_CREAT` と `O_TRUNC`・`O_EXCL`・`O_APPEND` @test(modes_become_flags)
    #[must_use]
    pub const fn flags(self) -> u32 {
        const WRITE_CREATE: u32 = 0x201;
        match self {
            Mode::Read => 0,
            Mode::Write => WRITE_CREATE | 0x400,
            Mode::Exclusive => WRITE_CREATE | 0x400 | 0x800,
            Mode::Append => WRITE_CREATE | 8,
        }
    }

    /// 書けるか。
    #[must_use]
    pub const fn writes(self) -> bool {
        !matches!(self, Mode::Read)
    }
}

/// `text` を読む。
///
/// # 契約
/// - 後: 先頭が `r`・`w`・`a` でなければ `Invalid`、確かめた形は `Mode`、他は `Unmeasured` @test(only_measured_modes_open)
///
/// 篩型で絞らない: どの文字列でも
#[must_use]
pub fn parse(text: &[u8]) -> Parsed {
    let mut letters = text.iter();
    let mode = match letters.next() {
        Some(b'r') => Mode::Read,
        Some(b'w') => Mode::Write,
        Some(b'a') => Mode::Append,
        _ => return Parsed::Invalid,
    };
    let mut exclusive = false;
    for letter in letters {
        match letter {
            b'b' => {}
            b'x' if mode == Mode::Write => exclusive = true,
            _ => return Parsed::Unmeasured,
        }
    }
    Parsed::Mode(if exclusive { Mode::Exclusive } else { mode })
}

#[cfg(test)]
mod tests;
