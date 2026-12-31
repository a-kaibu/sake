//! 問い合わせの名前 (`/[1]tEXt/{str=Title}` など) の読み方と、名前の指す塊か値。
//!
//! 書き方と答えは全て Windows 実機 (guest/wicnames.golden・guest/wicnumbers.golden) で測った。
//! - 名前は `/` ごとの区切りの並びで、初めの区切りから一つずつ読んで探す。後の区切りの誤りは、前の区切りが見つかるまで答えにならない。
//! - 区切りは、番目 `[n]` か `[*]` (前か後ろに一つ)・言葉か `{型=値}`・空の `{}` (幾つでも)・使わない余り。`\` は次の文字をそのままにする。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_ordered::BTreeSet;
use std::rc::Rc;

use super::number::{self, Numeric};
use super::{Block, Entry, Kind, Meta, Name, Value};
use crate::Container;
use crate::file::Fault;

mod directory;
mod path;
mod walk;
mod xmp;

use path::step;
use super::exif;
use walk::{Step};

/// 名前を ANSI のコードページに変換する関数。
type Ansi = fn(&[u16]) -> Option<Vec<u8>>;

/// 名前から見つからない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Miss {
    /// `/` で始まらない。
    Slash,
    /// `{型=値}` の型の誤り。
    Kind,
    /// 知らない塊の名前か、終わらない書き方。
    Word,
    /// `[n]` の誤り。
    Index,
    /// 16 ビットに収まらない番目。
    Far,
    /// 塊か値が無い。
    Absent,
    /// 塊の答えない名前。
    Argument,
    /// 塊でない値の中。
    Within,
    /// 塊の中の `[*]`。
    Star,
    /// 数でない。
    Mismatch,
    /// 型に収まらない数。
    Range,
    /// 読めない塊。
    Broken(Fault),
    /// Windows の答えを測っていない。
    Unmeasured,
    /// 番目の塊の中身をまだ読んでいない。
    Unread(u32),
}

/// 読み手の指す所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Place {
    /// 塊の並びの全体。
    Whole,
    /// 番目の塊。
    Entry(usize),
    /// 番目の塊の中の XMP。
    Xmp(usize),
    /// 番目の塊の中の Exif の IFD の一つ。
    Directory(usize, Nest),
    /// 番目の XMP の塊の中の、深さ優先の順で数えた入れ子の塊。
    Nested(usize, u32),
    /// 番目の XMP の塊の中の、塊 (0 は初めの塊、ほかは `Nested` の番目の次) の値の一つ。開いた値を覚える。
    Item(usize, u32, u32),
}

/// Exif の塊の中の IFD。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Nest {
    /// 初めの IFD。
    Image,
    /// Exif の IFD。
    Exif,
    /// GPS の IFD。
    Gps,
    /// 次の IFD (縮小した絵)。
    Thumb,
    /// Exif の IFD の中の、相互運用の IFD。
    Interop,
}

/// 見つかったもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// 塊。
    Block(Place),
    /// 値。
    Value(Value),
}

/// 一つの問い合わせの答えと、答える間にしたこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// 答え。
    pub result: Result<Found, Miss>,
    /// 数か ANSI の文字列を読み替えたか (最後のエラーが 0 になる)。
    pub cleared: bool,
    /// 塊の名前を、登録されている名前から探したか。
    pub named: bool,
    /// 全体の並びから塊を探したなら、読んだ塊の数。
    pub reached: Option<usize>,
    /// 中を初めて開いた塊。
    pub opened: Vec<Place>,
}

/// 区切りの名前。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Word {
    /// 名前が無い。
    Nothing,
    /// 言葉か `{wstr=…}`。
    Wide(Vec<u16>),
    /// `{str=…}`。
    Ansi(Vec<u16>),
    /// `{guid=…}`。
    Guid([u8; 16]),
    /// 数。番号に収まらなければ `None`。
    Number(Option<u16>),
}

/// 塊の名前のうち、このファイルの入れ物に現れないもの。
const ELSEWHERE: [&str; 17] = [
    "app13", "interop", "thumb", "irb", "8bimiptc", "8bimiptcdigest", "8bimresinfo", "iptc", "dds", "heif", "heifhdr", "heifprops", "anim", "anmf", "tiff", "text", "xmp",
];

/// 塊の名前か。
///
/// # 契約
/// - 拒む: 知らない名前は `Word` @test(names_are_read_as_windows)
/// - 後: 大文字と小文字を区別しない種類。塊の並びに現れない種類は `None` @test(names_are_read_as_windows)
fn handler(word: &[u16]) -> Result<Option<Kind>, Miss> {
    for kind in Kind::ALL {
        if same(kind.name(), word) {
            return Ok(Some(kind));
        }
    }
    if ELSEWHERE.iter().any(|name| same(name, word)) { Ok(None) } else { Err(Miss::Word) }
}

/// 名前が、大文字と小文字を区別せずに同じか。
///
/// # 契約
/// - 後: ASCII の大文字と小文字だけを同じと見る @test(names_are_read_as_windows)
fn same(name: &str, word: &[u16]) -> bool {
    name.len() == word.len() && name.bytes().zip(word).all(|(ours, theirs)| u8::try_from(*theirs).is_ok_and(|theirs| ours.eq_ignore_ascii_case(&theirs)))
}

/// 塊 `block` の中を開く。
///
/// # 契約
/// - 拒む: 初めて開く、終わりの 0 の無い tEXt は `Argument` @test(names_are_read_as_windows)
/// - 後: 初めてなら `answer` に残す @test(names_are_read_as_windows)
/// - 失敗: 変えうる answer — 拒んでも開いた
#[flux_rs::spec(fn(Place, &Block, &BTreeSet<Place>, &mut Answer) -> Result<(), Miss>)]
fn opening(place: Place, block: &Block, opened: &BTreeSet<Place>, answer: &mut Answer) -> Result<(), Miss> {
    if opened.contains(&place) || answer.opened.contains(&place) {
        return Ok(());
    }
    answer.opened.push(place);
    if block.broken { Err(Miss::Argument) } else { Ok(()) }
}

/// `/`。
const SLASH: u16 = 0x2f;
/// `\`。
const ESCAPE: u16 = 0x5c;
/// `[`。
const OPEN: u16 = 0x5b;
/// `]`。
const CLOSE: u16 = 0x5d;
/// `*`。
const STAR: u16 = 0x2a;
/// `{`。
const LEFT: u16 = 0x7b;
/// `}`。
const RIGHT: u16 = 0x7d;
/// `=`。
const EQUAL: u16 = 0x3d;
