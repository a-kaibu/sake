//! 画素の他に分かること: 画素を写すときにファイルのどこを読むかと、画素の他に持つ物。
//!
//! 読む所は Windows の読み手がゲストの作った IStream に出した要求の順 (docs/measured/windowscodecs.md)。

#[cfg(test)]
mod tests;

use super::jpeg::Groups;

/// GIF と JPEG を一度に読むバイト数。
pub(super) const BLOCK: usize = 4096;

/// 画素を写すときに、ファイルのどこを読むか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    ///
    /// 篩型で絞らない: 行はどの値でも (拒む)
    #[must_use]
    #[flux_rs::spec(fn(&Self, u32) -> Option<(u64, u64)>)]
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
///
/// 篩型で絞らない: 長さはどの値でも
#[flux_rs::spec(fn(usize, usize) -> u64)]
pub(super) fn blocks(len: usize, head: usize) -> u64 {
    u64::try_from(len.min(head.max(1).div_ceil(BLOCK).saturating_mul(BLOCK))).unwrap_or(u64::MAX)
}

/// GIF を読み進めた位置。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scan {
    /// 番目の絵の見出しまでを読んだ後の位置。
    pub shots: Vec<u64>,
    /// 絵の後。壊れた絵で終わり、位置を測っていない作りなら `None`。
    pub end: Option<Ending>,
}

/// GIF の絵の後の終わり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ending {
    /// 終わり方。
    pub close: Close,
    /// 絵から続けて、終わりまでを読んだ後の位置。
    pub first: u64,
    /// 読み直しを始める、終わりの絵の見出しの後。
    pub back: u64,
    /// そこから読み直して、終わりまでを読んだ後の位置。
    pub again: u64,
}

/// GIF の絵の後にある物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Close {
    /// 終わりの印。
    Trailer,
    /// 区画の印でないバイト。
    Broken,
    /// ファイルの終わり。
    Cut,
}

/// 拡張の区画の後にある物。
enum Gap {
    /// 絵。
    Shot,
    /// 絵の終わり。
    Close(Close),
}

/// GIF を読む [`BLOCK`] バイトの置き場。
struct Window {
    /// ファイルの長さ。
    len: usize,
    /// 次に使うバイト。
    at: usize,
    /// 置き場にあるバイトの終わり (流れの位置)。
    end: usize,
}

impl Window {
    /// `count` バイトを使う。置き場に足りなければ、使っていないバイトを前へ詰めて置き場を満たす。
    ///
    /// # 契約
    /// - 後: 使ったバイトの初め。置き場の終わりはそこから [`BLOCK`] バイト以内 @test(headers_are_read_as_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 数はどの値でも
    #[flux_rs::spec(fn(&mut Self, usize) -> usize)]
    fn used(&mut self, count: usize) -> usize {
        let start = self.at;
        self.at = start.saturating_add(count);
        if self.at > self.end {
            self.end = self.len.min(start.saturating_add(BLOCK));
        }
        start
    }

    /// `count` バイトを読まずに飛ばす。置き場を越えれば、次は飛んだ先から読む。
    ///
    /// # 契約
    /// - 後: 次に使うのは飛んだ先のバイト @test(headers_are_read_as_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 数はどの値でも
    #[flux_rs::spec(fn(&mut Self, usize))]
    fn jump(&mut self, count: usize) {
        self.at = self.at.saturating_add(count);
        self.end = self.end.max(self.at.min(self.len));
    }

    /// 小さい塊の並びを、長さ 0 の塊まで飛ばす。`peeks` なら初めの塊の一バイト目は読む。
    ///
    /// # 契約
    /// - 後: 次に使うのは長さ 0 の塊の後のバイト @test(headers_are_read_as_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&mut Self, &[u8], bool))]
    fn pass(&mut self, data: &[u8], peeks: bool) {
        let mut peeks = peeks;
        while let Some(&count) = data.get(self.used(1)) {
            if count == 0 {
                return;
            }
            let peeked = usize::from(peeks);
            self.used(peeked);
            self.jump(usize::from(count).saturating_sub(peeked));
            peeks = false;
        }
    }

    /// 旗の下の 3 ビットの大きさの色の表を使う。
    ///
    /// # 契約
    /// - 後: 旗の上のビットがあれば、次に使うのは表の後のバイト @test(headers_are_read_as_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 旗はどの値でも
    #[flux_rs::spec(fn(&mut Self, u8))]
    fn table(&mut self, flags: u8) {
        if flags & 0x80 != 0 {
            self.used(6_usize.wrapping_shl(u32::from(flags & 7)));
        }
    }

    /// 拡張の区画を飛ばして、次の絵か終わりの印を使う。
    ///
    /// # 契約
    /// - 後: 次に使うのは印の後のバイト @test(headers_are_read_as_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Gap)]
    fn gap(&mut self, data: &[u8]) -> Gap {
        loop {
            match data.get(self.used(1)).copied() {
                Some(0) => {}
                Some(0x21) => {
                    let label = data.get(self.used(1)).copied();
                    if label == Some(0xf9) {
                        self.jump(5);
                    } else {
                        let body = data.get(self.at..).unwrap_or(&[]);
                        let repeats = label.is_some_and(|label| super::gif::loops(label, body).is_some());
                        if label == Some(0xff) && body.first() == Some(&11) {
                            // 名前の長さが 11 の応用は、名前を読む。
                            self.used(1);
                            self.used(11);
                        }
                        self.pass(data, repeats);
                    }
                }
                Some(0x2c) => return Gap::Shot,
                Some(0x3b) => return Gap::Close(Close::Trailer),
                Some(_) => return Gap::Close(Close::Broken),
                None => return Gap::Close(Close::Cut),
            }
        }
    }

    /// 流れの位置。
    ///
    /// # 契約
    /// - 後: 置き場にあるバイトの終わり @test(headers_are_read_as_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Self) -> u64)]
    fn place(&self) -> u64 {
        u64::try_from(self.end).unwrap_or(u64::MAX)
    }
}

impl Scan {
    /// 絵が `count` 枚の GIF を読み進める。
    ///
    /// # 契約
    /// - 前: `count` は読めた絵の数 @caller
    /// - 後: 絵ごとの位置と、終わりの位置 @test(headers_are_read_as_windows)
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも
    #[flux_rs::spec(fn(&[u8], usize) -> Self)]
    pub(super) fn of_gif(data: &[u8], count: usize) -> Scan {
        let mut window = Window { len: data.len(), at: 0, end: 0 };
        let mut scan = Scan::default();
        window.used(13);
        window.table(data.get(10).copied().unwrap_or(0));
        let mut back = 0;
        let close = loop {
            match window.gap(data) {
                Gap::Shot if scan.shots.len() < count => {
                    let head = window.used(9);
                    window.table(data.get(head.saturating_add(8)).copied().unwrap_or(0));
                    window.used(1);
                    back = window.at;
                    scan.shots.push(window.place());
                    window.pass(data, false);
                }
                Gap::Shot => return scan,
                Gap::Close(close) => break close,
            }
        };
        let mut anew = Window { len: data.len(), at: back, end: back };
        anew.pass(data, false);
        anew.gap(data);
        scan.end = Some(Ending { close, first: window.place(), back: u64::try_from(back).unwrap_or(u64::MAX), again: anew.place() });
        scan
    }
}

/// 画素の他に持つ物。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extras {
    /// 色のプロファイル (JPEG の ICC と Exif、PNG の iCCP)。
    pub profile: bool,
    /// 小さい絵 (JPEG の JFIF の見出しと Exif)。
    pub thumbnail: bool,
}

impl Extras {
    /// PNG の、画素より前の塊から拾う。
    ///
    /// # 契約
    /// - 後: iCCP か eXIf の塊があれば色のプロファイル @test(files_tell_their_extras)
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも
    #[flux_rs::spec(fn(&[u8]) -> Self)]
    pub(super) fn of_png(data: &[u8]) -> Extras {
        let mut rest = data.get(super::png::SIGNATURE.len()..).unwrap_or(&[]);
        while let Some((&[l0, l1, l2, l3, n0, n1, n2, n3], after)) = rest.split_first_chunk::<8>() {
            match &[n0, n1, n2, n3] {
                b"iCCP" | b"eXIf" => return Extras { profile: true, thumbnail: false },
                b"IDAT" | b"IEND" => break,
                _ => {}
            }
            let length = usize::try_from(u32::from_be_bytes([l0, l1, l2, l3])).unwrap_or(usize::MAX);
            rest = after.get(length.saturating_add(4)..).unwrap_or(&[]);
        }
        Extras::default()
    }

    /// JPEG の、初めの走査より前の印から拾う。
    ///
    /// # 契約
    /// - 後: 拾った物と、初めの走査の見出しの終わり @test(files_tell_their_extras) @test(files_tell_where_they_are_read)
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも
    #[flux_rs::spec(fn(&[u8]) -> (Self, usize))]
    pub(super) fn of_jpeg(data: &[u8]) -> (Extras, usize) {
        let mut found = Extras::default();
        let mut rest = data.get(2..).unwrap_or(&[]);
        while let Some(&[0xff, marker, high, low]) = rest.first_chunk::<4>() {
            if marker == 0xff {
                // 印の前の埋め草。
                rest = rest.get(1..).unwrap_or(&[]);
                continue;
            }
            let length = usize::from(u16::from_be_bytes([high, low])).max(2);
            let body = rest.get(4..length.saturating_add(2)).unwrap_or(&[]);
            match marker {
                0xe0 if body.starts_with(b"JFIF\0") => found.thumbnail |= matches!(body.get(12..14), Some(&[across, down]) if across != 0 && down != 0),
                0xe0 if body.starts_with(b"JFXX\0") => found.thumbnail = true,
                0xe1 if body.starts_with(b"Exif\0") => found = Extras { profile: true, thumbnail: true },
                0xe2 if body.starts_with(b"ICC_PROFILE\0") => found.profile = true,
                _ => {}
            }
            rest = rest.get(length.saturating_add(2)..).unwrap_or(&[]);
            if marker == 0xda {
                break;
            }
        }
        (found, data.len().saturating_sub(rest.len()))
    }
}
