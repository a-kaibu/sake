//! `fopen` と `fdopen` の開き方の文字列。
//!
//! 確かめた形 (kikizake の組 `dynamic`): `r`・`w`・`a` の後に `b` と `+`、`w` には `x` も。それより先頭の文字がこの三つでない
//! ものは `EINVAL`。他の形は確かめていない。

/// 開き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    /// 始めの文字。
    pub kind: Kind,
    /// `+`: 読みも書きもする。
    pub update: bool,
}

/// 開き方の始め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `r`: ある物を開く。
    Read,
    /// `w`: 無ければ作り、あれば中身を捨てる。
    Write,
    /// `wx`: `Write` で、あれば `EEXIST`。
    Exclusive,
    /// `a`: 末尾に書き足す。無ければ作る。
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
    /// - 後: 向きは `O_RDONLY`・`O_WRONLY`・`O_RDWR`、`r` の他は `O_CREAT` と `O_TRUNC`・`O_EXCL`・`O_APPEND` @test(modes_become_flags)
    #[must_use]
    pub const fn flags(self) -> u32 {
        const CREATE: u32 = 0x200;
        let direction = match (self.update, self.kind) {
            (true, _) => 2,
            (false, Kind::Read) => 0,
            (false, Kind::Write | Kind::Exclusive | Kind::Append) => 1,
        };
        match self.kind {
            Kind::Read => direction,
            Kind::Write => direction | CREATE | 0x400,
            Kind::Exclusive => direction | CREATE | 0x400 | 0x800,
            Kind::Append => direction | CREATE | 8,
        }
    }

    /// 書けるか。
    #[must_use]
    pub const fn writes(self) -> bool {
        self.update || !matches!(self.kind, Kind::Read)
    }

    /// 読めるか。
    #[must_use]
    pub const fn reads(self) -> bool {
        self.update || matches!(self.kind, Kind::Read)
    }
}

/// 記述子が許す向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opening {
    /// 読める。
    pub reads: bool,
    /// 書ける。
    pub writes: bool,
}

/// `fdopen` が普通のファイルの記述子にする答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adopted {
    /// この開き方のストリームを作る (中身は切り詰めず、位置は記述子のまま)。
    Stream,
    /// `EINVAL`。
    Invalid,
    /// 確かめていない形。
    Unmeasured,
}

impl Mode {
    /// 記述子の許す向き `opening` に、この開き方のストリームを付けられるか。
    ///
    /// # 契約
    /// - 拒む: `r`・`w` でない開き方と `+` は `Unmeasured`、記述子の向きが足りなければ `Invalid`
    /// - 後: 他は `Stream` @test(a_stream_needs_the_descriptors_direction)
    #[must_use]
    pub const fn adopt(self, opening: Opening) -> Adopted {
        let allowed = match (self.kind, self.update) {
            (Kind::Read, false) => opening.reads,
            (Kind::Write, false) => opening.writes,
            (Kind::Read | Kind::Write | Kind::Exclusive | Kind::Append, _) => return Adopted::Unmeasured,
        };
        if allowed { Adopted::Stream } else { Adopted::Invalid }
    }
}

/// `text` を読む。
///
/// # 契約
/// - 後: 先頭が `r`・`w`・`a` でなければ `Invalid`、確かめた形は `Mode`、他は `Unmeasured` @test(only_measured_modes_open)
#[must_use]
pub fn parse(text: &[u8]) -> Parsed {
    let mut letters = text.iter();
    let kind = match letters.next() {
        Some(b'r') => Kind::Read,
        Some(b'w') => Kind::Write,
        Some(b'a') => Kind::Append,
        _ => return Parsed::Invalid,
    };
    let (mut exclusive, mut update) = (false, false);
    for letter in letters {
        match letter {
            b'b' => {}
            b'+' => update = true,
            b'x' if kind == Kind::Write => exclusive = true,
            _ => return Parsed::Unmeasured,
        }
    }
    Parsed::Mode(Mode { kind: if exclusive { Kind::Exclusive } else { kind }, update })
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
