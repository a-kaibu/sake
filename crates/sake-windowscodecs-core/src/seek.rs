//! 流れの位置の計算: 起点からの移動と、残りの長さ。Windows 実機との照合は guest/wicstream.c。

use super::refusal::Refusal;

#[cfg(test)]
mod tests;

/// 移動の起点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// 先頭。
    Start,
    /// 今の位置。
    Here,
    /// 終わり。
    End,
}

impl Origin {
    /// IStream::Seek の起点の語。
    ///
    /// # 契約
    /// - 拒む: 3 以上は `InvalidArgument`
    /// - 後: 0 は先頭、1 は今の位置、2 は終わり @kani(wic_stream_moves) @test(sake::guests wicstream::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (拒む)
    pub const fn of(word: u32) -> Result<Origin, Refusal> {
        match word {
            0 => Ok(Origin::Start),
            1 => Ok(Origin::Here),
            2 => Ok(Origin::End),
            3.. => Err(Refusal::InvalidArgument),
        }
    }

    /// 起点の語。
    ///
    /// # 契約
    /// - 後: [`Origin::of`] で元に戻る語 @kani(wic_stream_moves)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[must_use]
    pub const fn word(self) -> u32 {
        match self {
            Origin::Start => 0,
            Origin::Here => 1,
            Origin::End => 2,
        }
    }

    /// 位置が `at`、大きさが `size` の流れの、起点の位置。
    ///
    /// # 契約
    /// - 後: 先頭は 0、今の位置は `at`、終わりは `size` @kani(wic_stream_moves)
    ///
    /// 篩型で絞らない: 位置はどの値でも (選ぶだけ)
    const fn base(self, at: u64, size: u64) -> u64 {
        match self {
            Origin::Start => 0,
            Origin::Here => at,
            Origin::End => size,
        }
    }
}

/// `base` から符号付きの `by` だけ動いた位置。
///
/// # 契約
/// - 拒む: 0 を下回るか 2^63 以上なら `None`
/// - 後: 動いた位置 @kani(wic_stream_moves)
///
/// 篩型で絞らない: 位置はどの値でも (拒む)
pub(crate) const fn moved(base: u64, by: i64) -> Option<u64> {
    match base.checked_add_signed(by) {
        Some(to) if to <= i64::MAX.cast_unsigned() => Some(to),
        Some(_) | None => None,
    }
}

/// 元の流れの一部の、位置と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// 位置。
    pub at: u64,
    /// 作ったときに頼まれた大きさ。
    pub size: u64,
    /// 元の流れに在る分の大きさ ([`Stretch::present`])。
    pub present: u64,
}

impl Part {
    /// 在る分に収まるかを見ない、動いた先の位置 (元の流れが自分で決める所)。
    ///
    /// # 契約
    /// - 拒む: 負の位置と 2^63 以上は `None`
    /// - 後: 起点の位置に移動量を足した所 @test(seeking_stays_inside)
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    #[must_use]
    pub const fn reached(self, origin: Origin, by: i64) -> Option<u64> {
        moved(origin.base(self.at, self.size), by)
    }

    /// 在る分の終わりまでのバイト数。
    ///
    /// # 契約
    /// - 後: 在る分から位置を引いた数 (位置が先なら 0) @test(a_stretch_places_its_positions)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[must_use]
    pub const fn left(self) -> u64 {
        self.present.saturating_sub(self.at)
    }

    /// 動いた先の位置。
    ///
    /// 元の流れが頼まれた大きさに足りなければ、終わりからの移動は移動量を見ずに在る分の終わりへ動く。
    ///
    /// # 契約
    /// - 拒む: 負の位置と 2^63 以上は `ValueOverflow`、在る分の終わりより先は `ValueOutOfRange`
    /// - 後: 在る分の大きさ以下の位置 @kani(wic_stream_moves) @test(sake::guests wicstream::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    pub const fn sought(self, origin: Origin, by: i64) -> Result<u64, Refusal> {
        if matches!(origin, Origin::End) && self.present < self.size {
            return Ok(self.present);
        }
        match moved(origin.base(self.at, self.size), by) {
            Some(to) if to <= self.present => Ok(to),
            Some(_) => Err(Refusal::ValueOutOfRange),
            None => Err(Refusal::ValueOverflow),
        }
    }
}

/// 位置を自分で持つメモリの流れの、位置と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    /// 位置 (大きさ以下)。
    pub at: u32,
    /// バイト数。
    pub size: u32,
}

impl Cursor {
    /// 動いた先の位置。
    ///
    /// # 契約
    /// - 拒む: 負の位置と 2^32 以上は `ValueOverflow`、終わりより先は `InvalidArgument`
    /// - 後: 大きさ以下の位置 @kani(wic_memory_stream_moves) @test(sake::guests wicstream::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    pub fn sought(self, origin: Origin, by: i64) -> Result<u32, Refusal> {
        let to = moved(origin.base(u64::from(self.at), u64::from(self.size)), by).ok_or(Refusal::ValueOverflow)?;
        let to = u32::try_from(to).map_err(|_| Refusal::ValueOverflow)?;
        if to > self.size { Err(Refusal::InvalidArgument) } else { Ok(to) }
    }

    /// 終わりまでのバイト数。
    ///
    /// # 契約
    /// - 後: 大きさから位置を引いた数 (位置が先なら 0) @test(a_cursor_splits_its_size)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[must_use]
    pub const fn left(self) -> u32 {
        self.size.saturating_sub(self.at)
    }

    /// `len` バイト進んだ位置。
    ///
    /// # 契約
    /// - 後: 位置と `len` の和 (32 ビットに収まる所まで) @test(a_cursor_splits_its_size)
    ///
    /// 篩型で絞らない: 数はどの値でも
    #[must_use]
    pub const fn advanced(self, len: u32) -> u32 {
        self.at.saturating_add(len)
    }

    /// 始まりが `start` のメモリの、今の位置の番地。
    ///
    /// # 契約
    /// - 後: 32 ビットの番地の計算 (あふれは回る) @test(a_cursor_splits_its_size)
    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[must_use]
    pub const fn address(self, start: u32) -> u32 {
        start.wrapping_add(self.at)
    }
}

/// 元の流れの中の、頼まれた範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stretch {
    /// 元の流れの中の始まり。
    pub start: u64,
    /// 頼まれた大きさ。
    pub size: u64,
}

impl Stretch {
    /// 元の流れの `under` バイトに在る分。
    ///
    /// # 契約
    /// - 拒む: 始まりが終わりより先なら `None`
    /// - 後: 大きさと、始まりから終わりまでの小さい方 @kani(wic_stream_moves) @test(sake::guests wicstream::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (拒む)
    #[must_use]
    pub const fn present(self, under: u64) -> Option<u64> {
        match under.checked_sub(self.start) {
            Some(left) if left < self.size => Some(left),
            Some(_) => Some(self.size),
            None => None,
        }
    }

    /// 範囲の中の位置 `at` の、元の流れでの位置。
    ///
    /// # 契約
    /// - 後: 始まりと `at` の和 (64 ビットに収まる所まで) @test(a_stretch_places_its_positions)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[must_use]
    pub const fn position(self, at: u64) -> u64 {
        self.start.saturating_add(at)
    }
}

/// `at` 番目から `count` 個を飛ばした番目。
///
/// # 契約
/// - 拒む: 番目に収まらなければ `None`
/// - 後: 和 @test(a_stretch_places_its_positions)
///
/// 篩型で絞らない: 番目はどの値でも (拒む)
#[must_use]
pub fn skipped(at: usize, count: u32) -> Option<usize> {
    at.checked_add(usize::try_from(count).ok()?)
}

/// 位置 `at` から `len` バイト進んだ位置。
///
/// # 契約
/// - 後: 和 (64 ビットに収まる所まで) @test(a_stretch_places_its_positions)
///
/// 篩型で絞らない: 位置はどの値でも
#[must_use]
pub fn advanced(at: u64, len: u32) -> u64 {
    at.saturating_add(u64::from(len))
}

/// `count` バイトを頼まれて、残り `left` バイトから読み書きする数。
///
/// # 契約
/// - 後: 小さい方 @kani(wic_stream_moves)
///
/// 篩型で絞らない: 数はどの値でも (小さい方を選ぶだけ)
#[must_use]
pub const fn within(count: u32, left: u64) -> u32 {
    let [a, b, c, d, e, f, g, h] = left.to_le_bytes();
    let low = u32::from_le_bytes([a, b, c, d]);
    if u32::from_le_bytes([e, f, g, h]) == 0 && low < count { low } else { count }
}
