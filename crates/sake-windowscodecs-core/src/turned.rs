//! ゲストの作った源から、向きの変換が一回の CopyPixels で読む順。
//!
//! 全て Windows 実機 (guest/wicguest.golden) で測った。
//! - 縦横を入れ替えない向き (そのままを除く) は、源を上から一行ずつ、呼んだ側の行へ直に読み、横に裏返すならその行を並べ替える。
//! - 縦横を入れ替える向きは、矩形が絵の全体なら、1 画素が 8・16・32 ビットで源の幅が 8 画素以上のとき 8 行ずつ (残りは一行ずつ)、
//!   他は一行ずつ読む。絵の一部なら、源の矩形を一度に読む。
//! - 源の矩形の座標は 32 ビットで巻き戻り、絵の外の矩形もそのまま源に渡す。

#[cfg(test)]
mod tests;

use sake_image::{Format, Rect, Size, Turn};
use sake_save::Save;

use crate::buffer::{Lines, aligned};
use crate::refusal::Refusal;

/// 8 行ずつ読むときの行の数。
const BAND: u32 = 8;

/// 源の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Way {
    /// 一行ずつ、呼んだ側の行へ直に読む。
    #[save(1)]
    InPlace,
    /// 8 行ずつ (残りは一行ずつ) 置き場へ読み、回して写す。
    #[save(2)]
    Banded,
    /// 一行ずつ置き場へ読み、回して写す。
    #[save(3)]
    Single,
    /// 源の矩形を一度に置き場へ読み、回して写す。
    #[save(4)]
    Whole,
}

/// 一回の CopyPixels の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Plan {
    /// 向き。
    #[save(1)]
    pub turn: Turn,
    /// 画素の形式 (初期化のときに源が答えたもの)。
    #[save(2)]
    pub format: Format,
    /// 源の矩形。
    #[save(3)]
    pub from: Rect,
    /// 読み方。
    #[save(4)]
    pub way: Way,
}

/// 源の矩形の中の、読んだ行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slab {
    /// それより上の読んだ行の数。
    pub done: u32,
    /// 読んだ行の数。
    pub rows: u32,
}

/// 源への一回の読み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    /// 源の矩形。
    pub rect: Rect,
    /// 置き場 (一行ずつ直に読むなら呼んだ側の行) の行の幅。
    pub stride: u32,
    /// 置き場のバイト数。
    pub size: u32,
}

/// 大きさ `extent` の一行のバイト数。ビット数かバイト数が 32 ビットに収まらなければ拒む。
///
/// # 契約
/// - 拒む: `VALUEOVERFLOW`
/// - 後: 一行のバイト数 @test(sake::guests wicguestconv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさと行の幅はどの値でも (拒む)
pub fn bounded(format: Format, extent: Size, stride: u32) -> Result<u64, Refusal> {
    let row = format.row_bytes(extent.width);
    let bits = u64::from(extent.width).wrapping_mul(u64::from(format.bits()));
    if bits > u64::from(u32::MAX) || (Lines { row, stride, height: extent.height }).span() > u64::from(u32::MAX) {
        return Err(Refusal::ValueOverflow);
    }
    Ok(row)
}

/// 呼んだ側の置き場の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Space {
    /// 行の間隔 (バイト)。
    pub stride: u32,
    /// バイト数。
    pub size: u32,
}

/// 呼んだ側の置き場に、幅 `extent` の行が `stride` おきに入ること (向きの変換が源を読む前の確かめ)。
///
/// # 契約
/// - 拒む: 一行のビット数か全体のバイト数が 32 ビットに収まらなければ `ValueOverflow`、置き場が足りなければ `InsufficientBuffer`
/// - 後: 全ての行が置き場に入る @test(a_caller_buffer_is_checked_before_reading)
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
pub fn holds(format: Format, extent: Size, space: Space) -> Result<(), Refusal> {
    let row = bounded(format, extent, space.stride)?;
    Lines { row, stride: space.stride, height: extent.height }.long_enough(space.size)
}

/// 裏返すなら、長さ `length` の中の範囲を端から端へ移した始まり (32 ビットで巻き戻る)。
///
/// # 契約
/// - 後: 収まる範囲なら反対の端からの範囲 @test(rectangles_outside_the_picture_wrap)
///
/// 篩型で絞らない: どの値でも
const fn flipped(flip: bool, length: u32, start: u32, count: u32) -> u32 {
    if flip { length.wrapping_sub(start).wrapping_sub(count) } else { start }
}

impl Plan {
    /// 大きさ `under` の源を向き `turn` にした絵の、矩形 `words` (幅と高さは負でない) の読み方。
    ///
    /// # 契約
    /// - 前: `turn` はそのままではない @caller
    /// - 後: 源の矩形と読み方 @test(rectangles_outside_the_picture_wrap) @test(whole_pictures_are_read_in_bands)
    ///
    /// 篩型で絞らない: 語はどの値でも
    pub fn new(turn: Turn, format: Format, words: [i32; 4], under: Size) -> Plan {
        let [x, y, width, height] = words.map(i32::cast_unsigned);
        let (x, y, width, height) = if turn.swaps() { (y, x, height, width) } else { (x, y, width, height) };
        let from = Rect { x: flipped(turn.across(), under.width, x, width), y: flipped(turn.down(), under.height, y, height), size: Size { width, height } };
        let way = if !turn.swaps() {
            Way::InPlace
        } else if from != under.full() {
            Way::Whole
        } else if matches!(format.bits(), 8 | 16 | 32) && under.width >= BAND {
            Way::Banded
        } else {
            Way::Single
        };
        Plan { turn, format, from, way }
    }

    /// 置き場の行の幅と、バイト数。直に読むなら置き場は使わない。
    ///
    /// # 契約
    /// - 拒む: バイト数が 32 ビットに収まらなければ `ValueOverflow`
    /// - 後: 行の幅は 4 の倍数で、8 行ずつなら 8 画素の倍数の幅の行 @test(whole_pictures_are_read_in_bands)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (拒む)
    pub fn room(self) -> Result<(u32, u32), Refusal> {
        let (width, rows) = match self.way {
            Way::InPlace => return Ok((0, 0)),
            Way::Banded => (self.from.size.width.checked_next_multiple_of(BAND).ok_or(Refusal::ValueOverflow)?, BAND),
            Way::Single => (self.from.size.width, 1),
            Way::Whole => (self.from.size.width, self.from.size.height),
        };
        let stride = aligned(self.format.row_bytes(width))?;
        Ok((stride, stride.checked_mul(rows).ok_or(Refusal::ValueOverflow)?))
    }

    /// 源の矩形の上から `done` 行を読んだ後の、次の読み。読み終えていれば `None`。
    ///
    /// # 契約
    /// - 拒む: 置き場が作れなければ [`Plan::room`] の拒み
    /// - 後: 次の読み @kani(turned_reads_cover_every_row) @test(whole_pictures_are_read_in_bands)
    ///
    /// 篩型で絞らない: 行の数はどの値でも
    pub fn piece(self, done: u32) -> Result<Option<Piece>, Refusal> {
        let height = self.from.size.height;
        let rows = match self.way {
            Way::Whole => {
                if done != 0 {
                    return Ok(None);
                }
                height
            }
            Way::InPlace | Way::Single => 1,
            Way::Banded => {
                if height.saturating_sub(done) >= BAND { BAND } else { 1 }
            }
        };
        if self.way != Way::Whole && done >= height {
            return Ok(None);
        }
        let rect = Rect { x: self.from.x, y: self.from.y.wrapping_add(done), size: Size { width: self.from.size.width, height: rows } };
        let (stride, size) = self.room()?;
        Ok(Some(Piece { rect, stride, size }))
    }

    /// `done` 行を読んだ後で `piece` を読み終えたときの、読んだ行の数。
    ///
    /// # 契約
    /// - 後: 進む。一度に読む読み方は、行が無くても読み終える @kani(turned_reads_cover_every_row)
    ///
    /// 篩型で絞らない: 行の数はどの値でも
    #[must_use]
    pub const fn after(self, done: u32, piece: Piece) -> u32 {
        match self.way {
            Way::Whole => u32::MAX,
            Way::InPlace | Way::Single | Way::Banded => done.saturating_add(piece.rect.size.height),
        }
    }

    /// 上から `read.done` 行目からの `read.rows` 行の読みを回したものを置く、呼んだ側の矩形の中の位置 (入れ替える向きは列、他は行)。
    ///
    /// # 契約
    /// - 後: 源を下から見る向きは反対の端から @test(turned_pieces_land_from_the_far_side)
    ///
    /// 篩型で絞らない: どの値でも
    #[must_use]
    pub const fn lands(self, read: Slab) -> u32 {
        match self.way {
            Way::Whole => 0,
            Way::InPlace | Way::Single | Way::Banded => flipped(self.turn.down(), self.from.size.height, read.done, read.rows),
        }
    }
}
