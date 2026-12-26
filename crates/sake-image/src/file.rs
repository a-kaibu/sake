//! 絵のファイルの読み方: 入れ物を見分け、絵ごとの大きさ・形式・解像度・パレット・画素を出す。
//!
//! 壊れたファイルのどこまでを読み、何と答えるかも Windows と同じにする (docs/measured/windowscodecs.md)。

mod bmp;
mod gif;
mod inflate;
mod jpeg;
mod meta;
#[cfg(kani)]
mod proofs;
mod png;
mod reach;
#[cfg(test)]
pub(crate) mod tests;

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_ordered::BTreeMap;

use crate::{Format, Palette, Size};

pub use self::jpeg::consume::{Consumed, Reached};
pub use self::jpeg::{Groups, Reading, Shrink};
pub use self::inflate::Tally;
pub use self::png::{Stream, Needed, Partial};
pub use self::meta::{Answer, Block, Entry, Found, Item, Kind, Meta, Miss, Name, Place, Value};
pub use self::reach::{Close, Ending, Extras, Reads, Scan};

/// 絵のファイルの入れ物。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Container {
    /// BMP。
    #[save(1)]
    Bmp,
    /// GIF。
    #[save(2)]
    Gif,
    /// JPEG。
    #[save(3)]
    Jpeg,
    /// PNG。
    #[save(4)]
    Png,
}

/// 読めないファイルへの Windows の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Fault {
    /// どの入れ物でもない (WINCODEC_ERR_COMPONENTNOTFOUND)。
    #[save(1)]
    Unknown,
    /// 入れ物の名乗りはあるが見出しが違う (WINCODEC_ERR_UNKNOWNIMAGEFORMAT)。
    #[save(2)]
    Header,
    /// 幅か高さが 0 の PNG と、見出しの壊れた JPEG (WINCODEC_ERR_BADHEADER)。
    #[save(3)]
    Empty,
    /// 見出しか区画の印の途中で終わる (WINCODEC_ERR_STREAMREAD)。
    #[save(4)]
    Short,
    /// 画素が足りないか、読み進められない (WINCODEC_ERR_BADIMAGE)。
    #[save(5)]
    Pixels,
    /// 絵の見出しの直後か拡張の小さい塊の途中で終わる GIF (E_INVALIDARG)。
    #[save(6)]
    Argument,
    /// 絵の無い GIF (WINCODEC_ERR_FRAMEMISSING)。
    #[save(7)]
    Nothing,
    /// GIF の絵の大きさ (ERROR_ARITHMETIC_OVERFLOW)。
    #[save(8)]
    Overflow,
    /// GIF の符号の長さが 8 を超える (E_OUTOFMEMORY)。
    #[save(9)]
    Memory,
    /// 絵の扱いの長さの前で終わる GIF (WINCODEC_ERR_VALUEOUTOFRANGE)。
    #[save(10)]
    Range,
}

/// ファイルを読めない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread {
    /// Windows の答え。
    Fault(Fault),
    /// Windows の答えを測っていない作りのファイル。
    Unmeasured,
}

impl From<Fault> for Unread {
    fn from(fault: Fault) -> Unread {
        Unread::Fault(fault)
    }
}

/// 読んだ画素。ファイルに画素の無い行は持たず、どれも同じ一行で答える。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Rows {
    /// ファイルに画素のある行。
    #[save(1)]
    held: BTreeMap<u32, Vec<u8>>,
    /// ほかの行。
    #[save(2)]
    blank: Vec<u8>,
}

impl Rows {
    /// `blank` だけの絵。
    ///
    /// # 契約
    /// - 後: どの行も `blank` @test(rows_without_data_are_blank)
    ///
    /// 篩型で絞らない: 行はどのバイト列でも
    const fn new(blank: Vec<u8>) -> Rows {
        Rows { held: BTreeMap::new(), blank }
    }

    /// `y` 行目を `row` にする。
    ///
    /// # 契約
    /// - 後: `y` 行目は `row`、ほかの行は前のまま @test(rows_without_data_are_blank)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 行はどのバイト列でも
    #[flux_rs::spec(fn(&mut Self, u32, Vec<u8>))]
    fn put(&mut self, y: u32, row: Vec<u8>) {
        self.held.insert(y, row);
    }

    /// `y` 行目を取り出す。書き換えて [`Rows::put`] で戻す。
    ///
    /// # 契約
    /// - 後: `y` 行目。無ければ `blank` の写し @test(rows_without_data_are_blank)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番目はどの値でも
    #[flux_rs::spec(fn(&mut Self, u32) -> Vec<u8>)]
    fn take(&mut self, y: u32) -> Vec<u8> {
        self.held.remove(&y).absent_with(Absent::NotFound, || self.blank.clone())
    }

    /// `y` 行目の、詰めた画素。
    ///
    /// # 契約
    /// - 後: ファイルに画素があればその行、無ければほかの行と同じ一行 @test(rows_without_data_are_blank)
    ///
    /// 篩型で絞らない: 番目はどの値でも
    #[must_use]
    pub fn row(&self, y: u32) -> &[u8] {
        self.held.get(&y).absent(Absent::NotFound, &self.blank)
    }
}

/// ファイルの中の一つの絵。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Picture {
    /// 大きさ。
    #[save(1)]
    pub size: Size,
    /// 画素の形式。
    #[save(2)]
    pub format: Format,
    /// 横と縦の解像度 (1 インチの画素の数)。
    #[save(3)]
    pub resolution: [f64; 2],
    /// パレット。索引でない形式は持たない。
    #[save(4)]
    pub palette: Option<Palette>,
    /// 画素。読めなければ、画素を写すときの答え。
    #[save(5)]
    pub pixels: Result<Rows, Fault>,
    /// 画素を写すときに、ファイルのどこを読むか。
    #[save(6)]
    pub reads: Reads,
}

/// 読んだ絵のファイル。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct File {
    /// 入れ物。
    #[save(1)]
    pub container: Container,
    /// 絵。
    #[save(2)]
    pub pictures: Vec<Picture>,
    /// ファイル全体のパレット (GIF だけ)。
    #[save(3)]
    pub palette: Option<Palette>,
    /// 見出しを読み終えたときの、ファイルの初めからの位置。決まらない作りなら `None`。
    #[save(4)]
    pub rest: Option<u64>,
    /// 絵を一つずつ読み進めた位置 (GIF だけ)。
    #[save(5)]
    pub scan: Option<Scan>,
    /// 画素の他に持つ物。
    #[save(6)]
    pub extras: Extras,
}

impl File {
    /// 画素の流れをまだ読んでいない PNG のファイル。画素は空の行で、流れを読んだ位置は持たない。
    ///
    /// # 契約
    /// - 拒む: [`File::read`] の PNG の拒むもの @test(a_head_tells_what_the_whole_file_tells)
    /// - 後: 画素のほかは [`File::read`] と同じ @test(a_head_tells_what_the_whole_file_tells)
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    pub fn head_of_png(data: &[u8]) -> Result<File, Unread> {
        let picture = png::head(data)?;
        Ok(File { container: Container::Png, pictures: vec![picture], palette: None, rest: None, scan: None, extras: Extras::of_png(data) })
    }
}

impl File {
    /// 大きさ `length` のファイルの、画素の前までを `data` に読んだ BMP。画素は空の行で、流れを読んだ位置は持たない。
    ///
    /// # 契約
    /// - 拒む: [`File::read`] の BMP の拒むもの。画素が `length` に収まらなければ `Pixels` @test(a_bitmap_head_tells_what_the_whole_file_tells)
    /// - 後: 画素のほかは [`File::read`] と同じ @test(a_bitmap_head_tells_what_the_whole_file_tells)
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    pub fn head_of_bmp(data: &[u8], length: u64) -> Result<File, Unread> {
        let picture = bmp::head(data, length)?;
        Ok(File { container: Container::Bmp, pictures: vec![picture], palette: None, rest: None, scan: None, extras: Extras::default() })
    }
}

/// 画素の前までの `data` の BMP の、上から順に並べた行 `rows` だけを持つ絵。
///
/// # 契約
/// - 拒む: [`File::read`] と同じ @test(rows_of_a_bitmap_make_a_picture_of_those_rows)
/// - 後: 高さが行の数の絵 @test(rows_of_a_bitmap_make_a_picture_of_those_rows)
///
/// 篩型で絞らない: バイト列はどれでも (拒む)
pub fn cut_bmp(data: &[u8], rows: &[&[u8]]) -> Result<Picture, Unread> {
    bmp::cut(data, rows)
}

impl Partial<'_> {
    /// 画素の流れを途中まで読んだ絵。流れが届かない行は空の行になる。
    ///
    /// # 契約
    /// - 拒む: [`File::head_of_png`] の拒むもの @test(a_partial_stream_gives_the_rows_it_reaches)
    /// - 後: 流れが届く行は [`File::read`] と同じ @test(a_partial_stream_gives_the_rows_it_reaches)
    ///
    /// 篩型で絞らない: データはどのバイト列でも (拒む)
    pub fn picture(self) -> Result<Picture, Unread> {
        png::partial(self)
    }

    /// 絵の上から `rows` 行を作るのに要る中身。
    ///
    /// # 契約
    /// - 拒む: [`File::head_of_png`] の拒むもの @test(a_partial_stream_gives_the_rows_it_reaches)
    /// - 後: 上から順の絵は行の数だけ、組み込んだ絵はその行より上で使う段の行まで @test(a_partial_stream_gives_the_rows_it_reaches)
    ///
    /// 篩型で絞らない: 行はどの値でも
    pub fn needed(self, rows: u32) -> Result<Needed, Unread> {
        png::needed(self.head, rows)
    }
}

/// PNG の画素の流れが決まりどおりか。
///
/// # 契約
/// - 拒む: PNG として読めない物は `Unread`
/// - 後: 流れの様子 @test(a_stream_is_told_apart)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub fn png_stream(data: &[u8]) -> Result<Stream, Unread> {
    png::stream(data)
}

/// JPEG を縮めて読む。
///
/// # 契約
/// - 拒む: [`File::read`] と同じ @test(broken_jpegs_answer_as_windows)
/// - 後: `shrink` に縮めた絵 @test(shrunk_jpegs_match_windows)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub fn shrunk(data: &[u8], shrink: Shrink) -> Result<Picture, Unread> {
    jpeg::read(data, shrink)
}

impl File {
    /// ファイルを読む。
    ///
    /// # 契約
    /// - 拒む: 見出しの違うファイルは Windows の答え、測っていない作りは `Unmeasured` @test(files_are_known_by_their_first_bytes)
    /// - 後: 入れ物と、その中の絵 @test(files_are_known_by_their_first_bytes)
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    pub fn read(data: &[u8]) -> Result<File, Unread> {
        if data.starts_with(b"BM") {
            let (picture, rest) = bmp::read(data)?;
            Ok(File { container: Container::Bmp, pictures: vec![picture], palette: None, rest, scan: None, extras: Extras::default() })
        } else if data.starts_with(png::SIGNATURE) {
            let (picture, rest) = png::read(data)?;
            Ok(File { container: Container::Png, pictures: vec![picture], palette: None, rest: Some(rest), scan: None, extras: Extras::of_png(data) })
        } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
            let (pictures, palette, close) = gif::read(data)?;
            let scan = Scan::of_gif(data, pictures.len(), close);
            Ok(File { container: Container::Gif, pictures, palette, rest: scan.shots.first().and_then(|&at| u64::try_from(at).ok()), scan: Some(scan), extras: Extras::default() })
        } else if data.starts_with(jpeg::SIGNATURE) {
            let pictures = vec![jpeg::read(data, Shrink::Whole)?];
            let (extras, head) = Extras::of_jpeg(data);
            Ok(File { container: Container::Jpeg, pictures, palette: None, rest: u64::try_from(reach::blocks(data.len(), head)).ok(), scan: None, extras })
        } else if other_container(data) {
            Err(Unread::Unmeasured)
        } else {
            Err(Fault::Unknown.into())
        }
    }
}

/// `at` からの小さい桁からの 16 ビット。
///
/// # 契約
/// - 拒む: データの外なら `None` @test(files_are_known_by_their_first_bytes)
/// - 後: 2 バイトの値 @test(bitmaps_match_the_measured_rules)
///
/// 篩型で絞らない: 位置はどの値でも (拒む)
fn word(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(*data.get(at..)?.first_chunk()?))
}

/// `at` からの小さい桁からの 32 ビット。
///
/// # 契約
/// - 拒む: データの外なら `None` @test(files_are_known_by_their_first_bytes)
/// - 後: 4 バイトの値 @test(bitmaps_match_the_measured_rules)
///
/// 篩型で絞らない: 位置はどの値でも (拒む)
fn dword(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*data.get(at..)?.first_chunk()?))
}

/// 読まない入れ物の名乗りか。
///
/// # 契約
/// - 後: TIFF・JPEG XR・ICO・CUR・DDS・WebP・HEIF の始まりなら真。名乗りの途中で終わるファイルは偽 @test(files_are_known_by_their_first_bytes)
///
/// 篩型で絞らない: ファイルはどのバイト列でも
fn other_container(data: &[u8]) -> bool {
    let known: [&[u8]; 7] = [b"II*\0", b"MM\0*", b"II\xbc", &[0, 0, 1, 0], &[0, 0, 2, 0], b"DDS ", b"RIFF"];
    known.iter().any(|start| data.starts_with(start)) || data.get(4..8) == Some(b"ftyp")
}
