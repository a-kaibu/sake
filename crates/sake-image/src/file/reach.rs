//! 画素の他に分かること: 画素を写すときにファイルのどこを読むかと、画素の他に持つ物。
//!
//! 読む所は Windows の読み手がゲストの作った IStream に出した要求の順 (docs/measured/windowscodecs.md)。

#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use super::Fault;
use super::colors::Shades;
use super::jpeg::Groups;

mod window;

use window::{Window};

/// GIF と JPEG を一度に読むバイト数。
pub(super) const BLOCK: usize = 4096;

/// 画素を写すときに、ファイルのどこを読むか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Reads {
    /// 写すたびに、写す行を上から一行ずつ。
    Lines {
        /// 画素の始まり。
        first: u64,
        /// 行の数。
        height: u32,
        /// 下の行から並ぶか。
        upward: bool,
        /// 行の間隔。
        stride: u64,
        /// 一行のバイト数。
        row: u64,
    },
    /// 初めに写すときに、ファイルの終わりまでを一度だけ。
    Once,
    /// 初めと、前より上の行へ戻るときに、画素の塊の初めから。値は、一度で全てを読めるときの終わり。
    Ahead {
        /// 読み終えた位置。
        end: Option<u64>,
    },
    /// 前より上の行へ戻るときに画素の初めから。見出しと同じ [`BLOCK`] バイトずつの置き場所を使う。
    Blocks {
        /// 行を飛ばして読むと前の行の残る絵の、行の組。
        groups: Option<Groups>,
    },
}

impl Reads {
    /// 一行ずつ読む絵の、`y` 行目の始まりと終わり。
    ///
    /// # 契約
    /// - 拒む: 一行ずつ読まない絵と、絵の外の行は `None` @kani(picture_lines_are_apart)
    /// - 後: 行のバイトの範囲。違う行の範囲は重ならない @kani(picture_lines_are_apart) @test(files_tell_where_they_are_read)
    #[must_use]
    pub fn line(&self, y: u32) -> Option<(u64, u64)> {
        let Reads::Lines { first, height, upward, stride, row } = *self else { return None };
        let below = height.checked_sub(y)?.checked_sub(1)?;
        let start = u64::from(if upward { below } else { y }).checked_mul(stride)?.checked_add(first)?;
        Some((start, start.checked_add(row)?))
    }
}

/// `len` バイトの JPEG の、`head` バイトの見出しを読んだ後の位置。
///
/// # 契約
/// - 後: 見出しの終わりまでの [`BLOCK`] バイトずつの塊の終わりか、ファイルの終わり @test(headers_are_read_as_windows)
pub(super) fn blocks(len: usize, head: usize) -> usize {
    len.min(head.max(1).div_ceil(BLOCK).saturating_mul(BLOCK))
}

/// GIF を読み進めた位置。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Scan {
    /// 番目の絵の見出しまでを読んだ後の位置。
    pub shots: Vec<usize>,
    /// 絵の後。
    pub end: Ending,
}

/// GIF の絵の後の終わり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Ending {
    /// 終わり方。
    pub close: Close,
    /// 絵から続けて、終わりまでを読んだ後の位置。
    pub first: usize,
    /// 読み直しを始める、終わりの絵の見出しの後。
    pub back: usize,
    /// そこから読み直して、終わりまでを読んだ後の位置。
    pub again: usize,
}

/// GIF の絵の後にある物。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Close {
    /// 終わりの印。
    Trailer,
    /// 区画の印でないバイト。
    Broken,
    /// 途中で終わるか、読み進められない区画。無い絵を探すたびに、この答えになる。
    Fault(Fault),
}

impl Scan {
    /// 絵が `count` 枚で、`close` で終わる GIF を読み進める。
    ///
    /// # 契約
    /// - 前: `count` は読めた絵の数 @caller
    /// - 後: 絵ごとの位置と、終わりの位置 @test(headers_are_read_as_windows)
    pub(super) fn of_gif(data: &[u8], count: usize, close: Close) -> Scan {
        let mut window = Window { len: data.len(), at: 0, end: 0 };
        let mut shots = Vec::new();
        window.used(13);
        window.table(data.get(10).copied().absent(Absent::PastEnd, 0));
        let mut back = 0;
        while window.shot(data) {
            window.head(data);
            if shots.len() >= count {
                break;
            }
            back = window.at;
            shots.push(window.end);
            window.pass(data, false);
        }
        let mut anew = Window { len: data.len(), at: back, end: back };
        anew.pass(data, false);
        if anew.shot(data) {
            anew.head(data);
        }
        let end = Ending { close, first: window.end, back, again: anew.end };
        Scan { shots, end }
    }
}

/// 画素の他に持つ物。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Extras {
    /// 絵の順の色のコンテキスト (JPEG と TIFF の ICC と Exif の色の空間、PNG の iCCP)。持たない絵より後ろは並べない。
    profiled: Vec<Profiles>,
}

/// 絵の持つ色のコンテキスト。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Profiles {
    /// この数を持つ。
    Listed(u32),
    /// Exif が読めず、数を尋ねるとこの答え。
    Broken(Fault),
    /// Windows の答えを測っていない作りの Exif。
    Unmeasured,
}

impl Default for Profiles {
    fn default() -> Profiles {
        Profiles::Listed(0)
    }
}

impl Extras {
    /// 絵の順の色のコンテキスト `profiled` を持つ。
    ///
    /// # 契約
    /// - 後: 番目 `n` の答えは `profiled` の `n` 番目、無ければ 0 個 @test(extras_answer_by_their_frame)
    #[must_use]
    pub fn new(mut profiled: Vec<Profiles>) -> Extras {
        while profiled.last() == Some(&Profiles::default()) {
            profiled.pop();
        }
        Extras { profiled }
    }

    /// `frame` 番目の絵の色のコンテキスト。
    ///
    /// # 契約
    /// - 後: 持たない番目は 0 個 @test(extras_answer_by_their_frame)
    #[must_use]
    pub fn profiles(&self, frame: u32) -> Profiles {
        match usize::try_from(frame) {
            Ok(at) => self.profiled.get(at).copied().absent(Absent::PastEnd, Profiles::default()),
            Err(_) => Profiles::default(),
        }
    }

    /// PNG の、画素より前の塊から拾う。
    ///
    /// # 契約
    /// - 後: iCCP の塊があれば色のコンテキストは一つ @test(files_tell_their_extras)
    pub(super) fn of_png(data: &[u8]) -> Extras {
        Extras::new(vec![Profiles::Listed(u32::from(iccp(data).is_some()))])
    }

    /// JPEG の、初めの走査より前の印から拾う。
    ///
    /// # 契約
    /// - 後: 拾った物と、初めの走査の見出しの終わり @test(files_tell_their_extras) @test(files_tell_where_they_are_read)
    pub(super) fn of_jpeg(data: &[u8]) -> (Extras, usize) {
        let (shades, head) = walked(data);
        let profiles = match shades.listed() {
            Ok(colors) => colors.iter().fold(0_u32, |count, _| count.saturating_add(1)),
            Err(broken) => return (Extras::new(vec![broken]), head),
        };
        (Extras::new(vec![Profiles::Listed(profiles)]), head)
    }
}

/// PNG の、画素より前の初めの iCCP の塊の中身。
pub(super) fn iccp(data: &[u8]) -> Option<&[u8]> {
    let mut rest = data.get(super::png::SIGNATURE.len()..).absent(Absent::PastEnd, &[]);
    while let Some((&[l0, l1, l2, l3, n0, n1, n2, n3], after)) = rest.split_first_chunk::<8>() {
        let length = usize::try_from(u32::from_be_bytes([l0, l1, l2, l3])).ok()?;
        match &[n0, n1, n2, n3] {
            b"iCCP" => return Some(after.get(..length).absent(Absent::PastEnd, after)),
            b"IDAT" | b"IEND" => break,
            _ => {}
        }
        rest = after.get(length.saturating_add(4)..).absent(Absent::PastEnd, &[]);
    }
    None
}

/// JPEG の初めの走査より前の印をたどる。拾った色と、初めの走査の見出しの終わり。
pub(super) fn walked(data: &[u8]) -> (Shades<'_>, usize) {
    let mut shades = Shades::default();
    let mut rest = data.get(2..).absent(Absent::PastEnd, &[]);
    while let Some(head) = rest.first_chunk::<4>() {
        let [sign, marker, high, low] = *head;
        if sign != 0xff {
            break;
        }
        if marker == 0xff {
            // 印の前の埋め草。
            rest = rest.get(1..).absent(Absent::PastEnd, &[]);
            continue;
        }
        let length = usize::from(u16::from_be_bytes([high, low])).max(2);
        shades.segment(marker, rest.get(4..length.saturating_add(2)).absent(Absent::PastEnd, &[]));
        rest = rest.get(length.saturating_add(2)..).absent(Absent::PastEnd, &[]);
        if marker == 0xda {
            break;
        }
    }
    (shades, data.len().saturating_sub(rest.len()))
}
