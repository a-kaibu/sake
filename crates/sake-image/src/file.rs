//! 絵のファイルの読み方: 入れ物を見分け、絵ごとの大きさ・形式・解像度・パレット・画素を出す。
//!
//! 壊れたファイルのどこまでを読み、何と答えるかも Windows と同じにする (docs/measured/windowscodecs.md)。

mod bmp;
mod colors;
mod gif;
mod ico;
mod inflate;
mod jpeg;
mod meta;
#[cfg(kani)]
mod proofs;
mod png;
mod tiff;
mod reach;
#[cfg(test)]
pub(crate) mod tests;

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_ordered::BTreeMap;

use crate::{Format, Palette, Size};

pub use self::jpeg::consume::{Consumed, Plan, Planned, Reached};
pub use self::jpeg::{Groups, Reading, Shrink, Thumb, thumbnail};
pub use self::inflate::Tally;
pub use self::png::{Stream, Needed, Partial};
pub use self::gif::{Shown, Stage, stage as gif_stage};
pub use self::meta::{Answer, Block, Entry, Found, GifPart, Item, Kind, Label, Meta, Miss, Name, Place, Value};
pub use self::colors::{Color, colors};
pub use self::reach::{Close, Ending, Extras, Profiles, Reads, Scan};

mod lines;

pub use lines::{Rows};

/// 絵のファイルの入れ物。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Container {
    /// BMP。
    Bmp,
    /// GIF。
    Gif,
    /// ICO と CUR。
    Ico,
    /// JPEG。
    Jpeg,
    /// PNG。
    Png,
    /// TIFF。
    Tiff,
}

/// 読めないファイルへの Windows の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Fault {
    /// どの入れ物でもない (WINCODEC_ERR_COMPONENTNOTFOUND)。
    Unknown,
    /// 入れ物の名乗りはあるが見出しが違う (WINCODEC_ERR_UNKNOWNIMAGEFORMAT)。
    Header,
    /// 幅か高さが 0 の PNG と、見出しの壊れた JPEG (WINCODEC_ERR_BADHEADER)。
    Empty,
    /// 見出しか区画の印の途中で終わる (WINCODEC_ERR_STREAMREAD)。
    Short,
    /// 画素が足りないか、読み進められない (WINCODEC_ERR_BADIMAGE)。
    Pixels,
    /// 絵の見出しの直後か拡張の小さい塊の途中で終わる GIF (E_INVALIDARG)。
    Argument,
    /// 絵の無い GIF (WINCODEC_ERR_FRAMEMISSING)。
    Nothing,
    /// GIF の絵の大きさ (ERROR_ARITHMETIC_OVERFLOW)。
    Overflow,
    /// GIF の符号の長さが 8 を超える (E_OUTOFMEMORY)。
    Memory,
    /// 一つ目より小さいアイコンの PNG の画素を写すとき (WINCODEC_ERR_INSUFFICIENTBUFFER)。
    Buffer,
    /// 絵の扱いの長さの前で終わる GIF (WINCODEC_ERR_VALUEOUTOFRANGE)。
    Range,
    /// 根が違うか XML の宣言のある XMP (WINCODEC_ERR_BADMETADATAHEADER)。
    MetadataHeader,
    /// x:xmpmeta の中の形の違う XMP (HRESULT 0x88982F8F)。
    MetadataShape,
    /// rdf:RDF の中か既定の名前空間で読めない XMP (E_FAIL)。
    Failed,
    /// x:xmpmeta の中がコメントだけの XMP (E_NOINTERFACE)。
    Interface,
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

/// ファイルの中の一つの絵。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Picture {
    /// 大きさ。
    pub size: Size,
    /// 画素の形式。
    pub format: Format,
    /// 横と縦の解像度 (1 インチの画素の数)。
    pub resolution: [f64; 2],
    /// パレット。索引でない形式は持たない。
    pub palette: Option<Palette>,
    /// 画素。読めなければ、画素を写すときの答え。
    pub pixels: Result<Rows, Fault>,
    /// 画素を写すときに、ファイルのどこを読むか。
    pub reads: Reads,
}

/// 読んだ絵のファイル。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct File {
    /// 入れ物。
    pub container: Container,
    /// 絵。
    pub pictures: Vec<Picture>,
    /// ファイル全体のパレット (GIF だけ)。
    pub palette: Option<Palette>,
    /// 見出しを読み終えたときの、ファイルの初めからの位置。決まらない作りなら `None`。
    pub rest: Option<u64>,
    /// 絵を一つずつ読み進めた位置 (GIF だけ)。
    pub scan: Option<Scan>,
    /// 画素の他に持つ物。
    pub extras: Extras,
}

impl File {
    /// 画素の流れをまだ読んでいない PNG のファイル。画素は空の行で、流れを読んだ位置は持たない。
    ///
    /// # 契約
    /// - 拒む: [`File::read`] の PNG の拒むもの @test(a_head_tells_what_the_whole_file_tells)
    /// - 後: 画素のほかは [`File::read`] と同じ @test(a_head_tells_what_the_whole_file_tells)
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
pub fn cut_bmp(data: &[u8], rows: &[&[u8]]) -> Result<Picture, Unread> {
    bmp::cut(data, rows)
}

impl Partial<'_> {
    /// 画素の流れを途中まで読んだ絵。流れが届かない行は空の行になる。
    ///
    /// # 契約
    /// - 拒む: [`File::head_of_png`] の拒むもの @test(a_partial_stream_gives_the_rows_it_reaches)
    /// - 後: 流れが届く行は [`File::read`] と同じ @test(a_partial_stream_gives_the_rows_it_reaches)
    pub fn picture(self) -> Result<Picture, Unread> {
        png::partial(self)
    }

    /// 絵の上から `rows` 行を作るのに要る中身。
    ///
    /// # 契約
    /// - 拒む: [`File::head_of_png`] の拒むもの @test(a_partial_stream_gives_the_rows_it_reaches)
    /// - 後: 上から順の絵は行の数だけ、組み込んだ絵はその行より上で使う段の行まで @test(a_partial_stream_gives_the_rows_it_reaches)
    pub fn needed(self, rows: u32) -> Result<Needed, Unread> {
        png::needed(self.head, rows)
    }
}

/// PNG の画素の流れが決まりどおりか。
///
/// # 契約
/// - 拒む: PNG として読めない物は `Unread`
/// - 後: 流れの様子 @test(a_stream_is_told_apart)
pub fn png_stream(data: &[u8]) -> Result<Stream, Unread> {
    png::stream(data)
}

/// JPEG を縮めて読む。
///
/// # 契約
/// - 拒む: [`File::read`] と同じ @test(broken_jpegs_answer_as_windows)
/// - 後: `shrink` に縮めた絵 @test(shrunk_jpegs_match_windows)
pub fn shrunk(data: &[u8], shrink: Shrink) -> Result<Picture, Unread> {
    jpeg::read(data, shrink)
}

impl File {
    /// [`File::read`] が読まない ICO・CUR・TIFF を読む (WIC のほかの読み手はこれらを測っていない)。ほかの名乗りは `None`。
    ///
    /// # 契約
    /// - 拒む: Windows の断る中身はその答え、測っていない作りは `Unmeasured` @test(broken_icons_answer_as_windows) @test(unmeasured_tiffs_are_not_read)
    /// - 後: ICO は Windows の順の絵、TIFF はページの順の絵 @test(icons_are_decoded_to_bgra) @test(tiff_pages_are_decoded)
    #[must_use]
    pub fn decoded_alone(data: &[u8]) -> Option<Result<File, Unread>> {
        let (container, read) = if ico::named(data) {
            (Container::Ico, ico::read(data).map(|pictures| (pictures, Vec::new())))
        } else if tiff::named(data) {
            (Container::Tiff, tiff::read(data))
        } else {
            return None;
        };
        Some(read.map(|(pictures, profiles)| File { container, pictures, palette: None, rest: None, scan: None, extras: Extras::new(profiles) }))
    }

    /// ファイルを読む。
    ///
    /// # 契約
    /// - 拒む: 見出しの違うファイルは Windows の答え、測っていない作りは `Unmeasured` @test(files_are_known_by_their_first_bytes)
    /// - 後: 入れ物と、その中の絵 @test(files_are_known_by_their_first_bytes)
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
fn word(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(*data.get(at..)?.first_chunk()?))
}

/// `at` からの小さい桁からの 32 ビット。
///
/// # 契約
/// - 拒む: データの外なら `None` @test(files_are_known_by_their_first_bytes)
/// - 後: 4 バイトの値 @test(bitmaps_match_the_measured_rules)
fn dword(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*data.get(at..)?.first_chunk()?))
}

/// 読まない入れ物の名乗りか。
///
/// # 契約
/// - 後: TIFF・JPEG XR・ICO・CUR・DDS・WebP・HEIF の始まりなら真。名乗りの途中で終わるファイルは偽 @test(files_are_known_by_their_first_bytes)
fn other_container(data: &[u8]) -> bool {
    let known: [&[u8]; 7] = [b"II*\0", b"MM\0*", b"II\xbc", &[0, 0, 1, 0], &[0, 0, 2, 0], b"DDS ", b"RIFF"];
    known.iter().any(|start| data.starts_with(start)) || data.get(4..8) == Some(b"ftyp")
}
