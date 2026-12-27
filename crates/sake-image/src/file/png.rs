//! PNG。
//!
//! 検査の数 (CRC) は見ない。画素の流れは、決まった大きさの置き場所へ少しずつ解き、丸ごとある行から絵に移す。流れが壊れていれば、
//! 誤りの見つかったときに置き場所にあった行は残らない。

#[cfg(any(test, kani))]
pub(super) use unfilter::nearest;

#[cfg(test)]
mod tests;
mod woven;

use sake_num::{Absent, AtLeastOne as _, OrAbsent as _};

use self::woven::woven;
use super::inflate::{End, Flow, inflate};
use super::{Fault, Picture, Reads, Rows, Unread};
use crate::{Depth, Format, Palette, Size};

mod chunks;
mod described;
mod layout;
mod unfilter;

use chunks::{Chunks};
pub(super) use described::{single};
use described::{described, key, lines};
use layout::{Layout, row_len};
pub(super) use unfilter::place;
use unfilter::{Taken, moved, step, straight, unfiltered, unpacked};

/// 名乗り。
pub(super) const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
/// 読む絵の一辺の上限。
const LARGEST: u32 = 512_000;
/// 画素の流れを一度に読むバイト数。塊の長さと名前もこの中に数える。
const PORTION: usize = 5120;
/// 塊の長さと名前のバイト数。
const NAMED: usize = 8;
/// 解いた流れの置き場所の、一行より大きい分。
const SPARE: usize = 258;

/// 画素の種類 (見出しの色の種類)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Color {
    Gray,
    Rgb,
    Index,
    GrayAlpha,
    Rgba,
}

impl Color {
    /// 1 画素の標本の数。
    ///
    /// # 契約
    /// - 後: 1 から 4 @test(pictures_match_the_measured_files)
    const fn samples(self) -> u32 {
        match self {
            Color::Gray | Color::Index => 1,
            Color::GrayAlpha => 2,
            Color::Rgb => 3,
            Color::Rgba => 4,
        }
    }
}

impl<'a> Chunks<'a> {
    /// 塊を終わりの塊かファイルの終わりまで読む。
    ///
    /// # 契約
    /// - 拒む: 絵の見出しか画素の塊が無ければ `Header` @test(pictures_match_the_measured_files)
    /// - 後: 見出しとパレットは初め、透明色と解像度は終わりの塊。途中で終わる塊は、初めの画素の塊だけがあるだけ残る @test(pictures_match_the_measured_files)
    fn read(data: &'a [u8]) -> Result<Chunks<'a>, Fault> {
        let mut found = Chunks::default();
        let mut started = false;
        let mut rest = data.get(SIGNATURE.len()..).absent(Absent::PastEnd, &[]);
        while let Some((&[l0, l1, l2, l3, n0, n1, n2, n3], after)) = rest.split_first_chunk::<8>() {
            let name = [n0, n1, n2, n3];
            let start = data.len().saturating_sub(rest.len());
            let length = usize::try_from(u32::from_be_bytes([l0, l1, l2, l3])).map_err(|_| Fault::Header)?;
            // 塊の後の 4 バイトの検査の数まであって、塊が全て揃う。
            let Some(body) = after.get(..length).filter(|_| after.len().saturating_sub(length) >= 4) else {
                if &name == b"IDAT" && found.pixels.is_empty() {
                    found.reached = true;
                    found.start = start;
                    found.portions(after.get(..length).absent(Absent::PastEnd, after));
                }
                break;
            };
            match &name {
                b"IHDR" => found.header = found.header.or_else(|| body.first_chunk().copied()),
                b"PLTE" if found.palette.is_none() => {
                    found.palette = Some(body);
                    found.colors = start;
                }
                b"tRNS" if !started => found.clear = Some(body),
                b"pHYs" if !started => found.density = body.try_into().ok().or(found.density),
                b"IDAT" => {
                    if !started {
                        found.start = start;
                        found.end = Some(start.saturating_add(length).saturating_add(NAMED.wrapping_mul(2).wrapping_add(4)));
                    }
                    started = true;
                    found.reached = true;
                    found.portions(body);
                }
                b"IEND" => break,
                _ => {}
            }
            rest = after.get(length.saturating_add(4)..).absent(Absent::PastEnd, &[]);
        }
        if found.header.is_none() || !found.reached { Err(Fault::Header) } else { Ok(found) }
    }

    /// 絵を作り終えたときの、流れの位置。
    ///
    /// # 契約
    /// - 後: 索引の絵 (`colored`) は、終わりに初めのパレットの塊を読み直すので、その検査の数の後 (塊が無ければ 12)。ほかは初めの画素の塊の名前の後 @test(files_tell_where_they_are_read)
    fn rest(&self, colored: bool) -> usize {
        if colored {
            self.colors.saturating_add(NAMED).saturating_add(self.palette.map(<[u8]>::len).absent(Absent::Omitted, 0)).saturating_add(4)
        } else {
            self.start.saturating_add(NAMED)
        }
    }

    /// 画素を写すときに読む所。
    ///
    /// # 契約
    /// - 後: 画素の塊が一つで、次の塊の名前までを一度に読めれば、その終わり。ほかは終わりを答えない @test(files_tell_where_they_are_read)
    fn reads(&self) -> Reads {
        let end = self.end.filter(|end| self.seams.len() == 1 && end.saturating_sub(self.start) <= PORTION);
        Reads::Ahead { end: end.and_then(|end| u64::try_from(end).ok()) }
    }

    /// 画素の塊の中身を足す。
    ///
    /// # 契約
    /// - 後: 流れの後に `body` と、塊の頭から [`PORTION`] バイトごとの切れ目と終わりの切れ目 @test(errors_past_a_row_lose_it_within_a_portion)
    #[flux_rs::spec(fn(&mut Self, &[u8]))]
    fn portions(&mut self, body: &[u8]) {
        let (first, rest) = body.split_at_checked(PORTION.saturating_sub(NAMED)).absent(Absent::PastEnd, (body, &[]));
        for part in std::iter::once(first).chain(rest.chunks(PORTION)) {
            self.pixels.extend_from_slice(part);
            self.seams.push(self.pixels.len());
        }
    }
}

/// PNG を読む。
///
/// # 契約
/// - 拒む: 塊は [`Chunks::read`]、色の種類・深さ・並べ方・パレットの違いは `Header`、辺が 0 なら `Empty`、[`LARGEST`] を超えれば `Pixels` @test(pictures_match_the_measured_files)
/// - 後: 画素が壊れていても、残った行のある絵と、初めの画素の塊の名前の後の位置 @test(pictures_match_the_measured_files) @test(files_tell_where_they_are_read)
pub(super) fn read(data: &[u8]) -> Result<(Picture, u64), Unread> {
    let found = Chunks::read(data)?;
    if found.pixels.is_empty() {
        return Err(Fault::Header.into());
    }
    described(&found)
}

/// 画素の流れが決まりどおりか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    /// 絵の行が全て揃い、検査の数も合う。
    Whole,
    /// 壊れているか、行が足りない。
    Broken,
    /// 行の後に中身が続くか、知らないフィルタの行がある。
    Odd,
}

/// `data` の画素の流れが決まりどおりか。
///
/// # 契約
/// - 拒む: [`read`] の拒むもの
/// - 後: 上の通り @test(a_stream_is_told_apart)
pub(super) fn stream(data: &[u8]) -> Result<Stream, Unread> {
    let found = Chunks::read(data)?;
    let (picture, _) = described(&found)?;
    let (bits, laced) = lines(&found)?;
    let runs = if laced {
        woven::lines(picture.size, bits)?
    } else {
        let height = usize::try_from(picture.size.height).map_err(|_| Fault::Pixels)?;
        vec![(row_len(picture.size.width, bits)?.saturating_add(1), height)]
    };
    let want = runs.iter().fold(0_usize, |want, &(line, count)| want.saturating_add(line.saturating_mul(count)));
    let flow = inflate(&found.pixels, &[], want.saturating_add(1));
    match flow.end {
        End::Whole if flow.data.len() < want => Ok(Stream::Broken),
        End::Whole if flow.data.len() > want => Ok(Stream::Odd),
        End::Whole => {
            let mut rest = flow.data.as_slice();
            for (line, count) in runs {
                for _ in 0..count {
                    let (row, next) = rest.split_at_checked(line).ok_or(Fault::Pixels)?;
                    if row.first().is_some_and(|&filter| filter > 4) {
                        return Ok(Stream::Odd);
                    }
                    rest = next;
                }
            }
            Ok(Stream::Whole)
        }
        End::More => Ok(Stream::Odd),
        End::Cut | End::Bad(_) => Ok(Stream::Broken),
    }
}

/// 画素の流れをまだ読んでいない PNG の、見出しだけの絵。画素は空の行になる。
///
/// # 契約
/// - 拒む: [`read`] と同じ。画素の塊は見出しがあれば足りる @test(a_head_tells_what_the_whole_file_tells)
/// - 後: [`read`] と同じ大きさ・形式・解像度・パレット @test(a_head_tells_what_the_whole_file_tells)
pub(super) fn head(data: &[u8]) -> Result<Picture, Unread> {
    described(&Chunks::read(data)?).map(|(picture, _)| picture)
}

/// 画素の流れを途中まで読んだ PNG。
#[derive(Clone, Copy, Debug)]
pub struct Partial<'a> {
    /// 初めの画素の塊の見出しで終わる、ファイルの頭。
    pub head: &'a [u8],
    /// 読んだ画素の流れ。
    pub pixels: &'a [u8],
}

/// 絵の上からの行を作るのに要る、画素の流れの中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Needed {
    /// 解いて出すバイト数。
    pub bytes: usize,
    /// 組み込んだ順に並ぶ絵か。どの行にも流れの全てが要る。
    pub woven: bool,
}

/// 頭 `head` の絵の、上から `rows` 行を作るのに要る中身。
///
/// # 契約
/// - 拒む: [`head`] の拒むもの @test(a_partial_stream_gives_the_rows_it_reaches)
/// - 後: 上から順の絵は行の数だけの行 (頭の 1 バイトも)、組み込んだ絵はその行より上で使う段の行まで @test(a_partial_stream_gives_the_rows_it_reaches)
pub(super) fn needed(data: &[u8], rows: u32) -> Result<Needed, Unread> {
    let found = Chunks::read(data)?;
    let (picture, _) = described(&found)?;
    let (bits, laced) = lines(&found)?;
    if laced {
        return Ok(Needed { bytes: woven::length(picture.size, bits, rows.min(picture.size.height))?, woven: true });
    }
    let line = row_len(picture.size.width, bits)?.saturating_add(1);
    let rows = usize::try_from(rows.min(picture.size.height)).map_err(|_| Fault::Pixels)?;
    Ok(Needed { bytes: line.saturating_mul(rows), woven: false })
}

/// 画素の流れを途中まで読んだ絵。流れが届かない行は空の行になる。
///
/// # 契約
/// - 拒む: [`head`] の拒むもの @test(a_partial_stream_gives_the_rows_it_reaches)
/// - 後: 流れが届く行は [`read`] と同じ @test(a_partial_stream_gives_the_rows_it_reaches)
pub(super) fn partial(read: Partial<'_>) -> Result<Picture, Unread> {
    let mut found = Chunks::read(read.head)?;
    found.pixels = read.pixels.to_vec();
    found.seams = vec![read.pixels.len()];
    found.partial = true;
    described(&found).map(|(picture, _)| picture)
}

/// 一度に移すバイト数と、その回数の並び。一行 (頭の 1 バイトも) か、[`Pass`] の段の続き。
type Runs = Vec<(usize, usize)>;
