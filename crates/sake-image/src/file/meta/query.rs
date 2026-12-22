//! 問い合わせの名前 (`/[1]tEXt/{str=Title}` など) の読み方と、名前の指す塊か値。
//!
//! 書き方と答えは全て Windows 実機 (guest/wicnames.golden・guest/wicnumbers.golden) で測った。
//! - 名前は `/` ごとの区切りの並びで、初めの区切りから一つずつ読んで探す。後の区切りの誤りは、前の区切りが見つかるまで答えにならない。
//! - 区切りは、番目 `[n]` か `[*]` (前か後ろに一つ)・言葉か `{型=値}`・空の `{}` (幾つでも)・使わない余り。`\` は次の文字をそのままにする。

use std::collections::BTreeSet;
use std::rc::Rc;

use super::number::{self, Numeric};
use super::{Block, Entry, Kind, Meta, Name, Value};
use crate::Container;
use crate::file::Fault;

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
}

/// 読み手の指す所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    /// 塊の並びの全体。
    Whole,
    /// 番目の塊。
    Entry(usize),
    /// 番目の塊の中の XMP。
    Xmp(usize),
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

/// 一つの区切り。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Step<'p> {
    /// 番目。
    index: Option<u16>,
    /// 番目の代わりの `[*]` があるか。
    star: bool,
    /// 名前。
    word: Word,
    /// 使わない余りが付いているか。
    junk: bool,
    /// 次の区切り。`/` が無ければ `None`。
    next: Option<&'p [u16]>,
}

/// 塊の名前のうち、このファイルの入れ物に現れないもの。
const ELSEWHERE: [&str; 25] = [
    "app1", "app13", "ifd", "exif", "gps", "interop", "thumb", "irb", "8bimiptc", "8bimiptcdigest", "8bimresinfo", "iptc", "xmpbag", "xmpseq", "xmpalt", "xmpstruct",
    "dds", "heif", "heifhdr", "heifprops", "anim", "anmf", "tiff", "text", "xmp",
];

/// 塊の名前か。
///
/// # 契約
/// - 拒む: 知らない名前は `Word` @test(names_are_read_as_windows)
/// - 後: 大文字と小文字を区別しない種類。塊の並びに現れない種類は `None` @test(names_are_read_as_windows)
///
/// 篩型で絞らない: 名前はどの値でも (拒む)
#[flux_rs::spec(fn(&[u16]) -> Result<Option<Kind>, Miss>)]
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
///
/// 篩型で絞らない: 名前はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&str, &[u16]) -> bool)]
fn same(name: &str, word: &[u16]) -> bool {
    name.len() == word.len() && name.bytes().zip(word).all(|(ours, theirs)| u8::try_from(*theirs).is_ok_and(|theirs| ours.eq_ignore_ascii_case(&theirs)))
}

impl Meta {
    /// `place` の塊。
    ///
    /// # 契約
    /// - 拒む: 全体と、読めた塊でない所は `None` @test(names_are_read_as_windows)
    /// - 後: 塊 @test(names_are_read_as_windows)
    ///
    /// 篩型で絞らない: 所はどれでも (拒む)
    #[must_use]
    #[flux_rs::spec(fn(&Self, Place) -> Option<&Rc<Block>>)]
    pub fn block(&self, place: Place) -> Option<&Rc<Block>> {
        let (at, inner) = match place {
            Place::Whole => return None,
            Place::Entry(at) => (at, false),
            Place::Xmp(at) => (at, true),
        };
        let Entry::Block(block) = self.entries.get(at)? else { return None };
        if !inner {
            return Some(block);
        }
        block.items.iter().find_map(|item| if let Value::Block(inner) = &item.value { Some(inner) } else { None })
    }

    /// `place` から名前 `path` を探す。`opened` は、もう中を開いた塊。`ansi` は既定の ANSI のコードページへの、似た文字への置き換えもする変換 (測っていない文字は `None`)。
    ///
    /// # 契約
    /// - 前: `place` は全体か、読めた塊 @caller
    /// - 後: Windows の答え @test(names_are_read_as_windows)
    ///
    /// 篩型で絞らない: 名前はどの文字列でも
    #[must_use]
    #[flux_rs::spec(fn(&Self, Place, &[u16], &BTreeSet<Place>, fn(&[u16]) -> Option<Vec<u8>>) -> Answer)]
    pub fn find(&self, place: Place, path: &[u16], opened: &BTreeSet<Place>, ansi: Ansi) -> Answer {
        let mut answer = Answer { result: Err(Miss::Slash), cleared: false, named: false, reached: None, opened: Vec::new() };
        answer.result = match path.split_first() {
            Some((&SLASH, path)) => self.found(place, path, (opened, ansi), &mut answer),
            _ => Err(self.unslashed(place, path)),
        };
        answer
    }

    /// [`Meta::find`] の中身。したことを `answer` に残す。
    ///
    /// # 契約
    /// - 拒む: 見つからなければその訳 @test(names_are_read_as_windows)
    /// - 後: 名前の指すもの @test(names_are_read_as_windows)
    /// - 変える: answer
    /// - 失敗: 変えうる answer — 見つからない所までにしたこと
    ///
    /// 篩型で絞らない: 名前はどの文字列でも (拒む)
    #[flux_rs::spec(fn(&Self, Place, &[u16], (&BTreeSet<Place>, fn(&[u16]) -> Option<Vec<u8>>), &mut Answer) -> Result<Found, Miss>)]
    fn found(&self, place: Place, path: &[u16], (opened, ansi): (&BTreeSet<Place>, Ansi), answer: &mut Answer) -> Result<Found, Miss> {
        let mut place = place;
        let mut path = path;
        loop {
            let (step, cleared) = step(path, place == Place::Whole);
            answer.cleared |= cleared;
            let step = step?;
            let block = if place == Place::Whole { None } else { self.block(place) };
            let found = match block {
                None if step.star => return self.starred(&step, (opened, ansi), answer),
                None => {
                    answer.named |= matches!(step.word, Word::Wide(_));
                    let (at, reached) = self.entry(&step, step.index.unwrap_or(0));
                    answer.reached = reached.or(answer.reached);
                    let at = at?;
                    if step.junk {
                        return Err(Miss::Word);
                    }
                    Found::Block(Place::Entry(at))
                }
                Some(block) => {
                    if step.index.is_none() {
                        opening(place, block, opened, answer)?;
                    }
                    answer.cleared |= step.converts(block.kind);
                    block.item(&step, place, ansi)?
                }
            };
            match (found, step.next) {
                (found, None) => return Ok(found),
                (Found::Value(_), Some(_)) => return Err(Miss::Within),
                (Found::Block(inner), Some(next)) => {
                    place = inner;
                    path = next;
                }
            }
        }
    }

    /// 番目の代わりに `[*]` のある区切り `step` から探す: その種類の塊の一つずつに残りの名前を尋ね、初めに見つかったものを答える。
    ///
    /// # 契約
    /// - 拒む: 塊が無ければ `Absent`、どの塊からも見つからなければその訳 (塊ごとに違えば `Unmeasured`) @test(stars_ask_every_block)
    /// - 後: 名前の指すもの @test(stars_ask_every_block)
    /// - 変える: answer
    /// - 失敗: 変えうる answer — 見つからない所までにしたこと
    ///
    /// 篩型で絞らない: 名前はどの文字列でも (拒む)
    #[flux_rs::spec(fn(&Self, &Step, (&BTreeSet<Place>, fn(&[u16]) -> Option<Vec<u8>>), &mut Answer) -> Result<Found, Miss>)]
    fn starred(&self, step: &Step<'_>, (opened, ansi): (&BTreeSet<Place>, Ansi), answer: &mut Answer) -> Result<Found, Miss> {
        if step.junk {
            return Err(Miss::Word);
        }
        answer.named |= matches!(step.word, Word::Wide(_));
        let mut missed = None;
        for index in 0..=u16::MAX {
            let (at, reached) = self.entry(step, index);
            answer.reached = reached.or(answer.reached);
            let place = match at {
                Ok(at) => Place::Entry(at),
                Err(Miss::Absent) => break,
                Err(miss) => return Err(miss),
            };
            let result = match (step.next, self.block(place)) {
                (Some(next), _) => self.found(place, next, (opened, ansi), answer),
                (None, Some(block)) => opening(place, block, opened, answer).and(Err(if matches!(block.kind, Kind::Text | Kind::App0) { Miss::Absent } else { Miss::Argument })),
                (None, None) => Err(Miss::Absent),
            };
            let miss = match result {
                Ok(found) => return Ok(found),
                Err(miss) => miss,
            };
            if missed.is_some_and(|missed| missed != miss) {
                return Err(Miss::Unmeasured);
            }
            missed = Some(miss);
        }
        Err(missed.unwrap_or(Miss::Absent))
    }

    /// `/` で始まらない名前の答え。
    ///
    /// # 契約
    /// - 後: PNG と JPEG の全体に尋ねる `System.` で始まる名前 (写真の情報の決まった名前) は `Unmeasured`、ほかは `Slash` @test(names_are_read_as_windows) @test(policies_are_unmeasured)
    ///
    /// 篩型で絞らない: 名前はどの文字列でも
    #[flux_rs::spec(fn(&Self, Place, &[u16]) -> Miss)]
    fn unslashed(&self, place: Place, path: &[u16]) -> Miss {
        let policy = path.get(..7).is_some_and(|head| same("System.", head));
        if policy && place == Place::Whole && self.container != Container::Gif { Miss::Unmeasured } else { Miss::Slash }
    }

    /// 全体の並びから、区切りの塊を探す。
    ///
    /// # 契約
    /// - 拒む: 塊の名前でなければ `Word`、無ければ `Absent`。読めない塊に当たればその答え @test(names_are_read_as_windows)
    /// - 後: 塊の番目と、探したなら読んだ塊の数 @test(names_are_read_as_windows)
    ///
    /// 篩型で絞らない: 名前はどれでも (拒む)
    #[flux_rs::spec(fn(&Self, &Step, u16) -> (Result<usize, Miss>, Option<usize>))]
    fn entry(&self, step: &Step<'_>, index: u16) -> (Result<usize, Miss>, Option<usize>) {
        let wanted = match &step.word {
            Word::Wide(word) => match handler(word) {
                Ok(kind) => kind,
                Err(miss) => return (Err(miss), None),
            },
            Word::Guid(guid) => Kind::ALL.into_iter().find(|kind| kind.guid() == *guid),
            Word::Nothing | Word::Ansi(_) | Word::Number(_) => return (Err(Miss::Word), None),
        };
        let mut left = index;
        for (at, entry) in self.entries.iter().enumerate() {
            let reached = Some(at.saturating_add(1));
            match entry {
                Entry::Broken(fault) => return (Err(Miss::Broken(*fault)), reached),
                Entry::Unmeasured => return (Err(Miss::Unmeasured), reached),
                Entry::Block(block) if Some(block.kind) == wanted => {
                    let Some(next) = left.checked_sub(1) else { return (Ok(at), reached) };
                    left = next;
                }
                Entry::Block(_) => {}
            }
        }
        (Err(Miss::Absent), Some(self.entries.len()))
    }
}

/// 塊 `block` の中を開く。
///
/// # 契約
/// - 拒む: 初めて開く、終わりの 0 の無い tEXt は `Argument` @test(names_are_read_as_windows)
/// - 後: 初めてなら `answer` に残す @test(names_are_read_as_windows)
/// - 変える: answer
/// - 失敗: 変えうる answer — 拒んでも開いた
///
/// 篩型で絞らない: 塊はどれでも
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

/// `path` の初めの区切り。
///
/// # 契約
/// - 拒む: 書き方の誤り @test(names_are_read_as_windows)
/// - 後: 区切りと、数を十進として読んだか (誤りでも) @test(names_are_read_as_windows)
///
/// 篩型で絞らない: 名前はどの文字列でも (拒む)
#[flux_rs::spec(fn(&[u16], bool) -> (Result<Step, Miss>, bool))]
fn step(path: &[u16], whole: bool) -> (Result<Step<'_>, Miss>, bool) {
    let mut cleared = false;
    (step_of(path, whole, &mut cleared), cleared)
}

/// [`step`] の中身。十進の数を読めば `cleared` を真にする。
///
/// # 契約
/// - 拒む: 書き方の誤り。名前が二つある区切りは `Unmeasured` @test(names_are_read_as_windows)
/// - 後: 区切り @test(names_are_read_as_windows)
/// - 変える: cleared
/// - 失敗: 変えうる cleared — 誤りより前の数を読んだ
///
/// 篩型で絞らない: 名前はどの文字列でも (拒む)
#[flux_rs::spec(fn(&[u16], bool, &mut bool) -> Result<Step, Miss>)]
fn step_of<'p>(path: &'p [u16], whole: bool, cleared: &mut bool) -> Result<Step<'p>, Miss> {
    let mut read = Step { index: None, star: false, word: Word::Nothing, junk: false, next: None };
    let mut path = path;
    while let Some((&unit, rest)) = path.split_first() {
        match unit {
            SLASH => {
                read.next = Some(rest);
                break;
            }
            OPEN if read.index.is_some() => return Err(Miss::Word),
            OPEN if rest.first() == Some(&STAR) => {
                if !whole {
                    return Err(Miss::Star);
                }
                let Some((&CLOSE, after)) = rest.split_first().and_then(|(_, rest)| rest.split_first()) else { return Err(Miss::Kind) };
                if read.star {
                    return Err(Miss::Unmeasured);
                }
                read.star = true;
                path = after;
            }
            OPEN => {
                let (index, after) = index(rest)?;
                read.index = Some(index);
                path = after;
            }
            LEFT => {
                let (typed, after) = typed(rest)?;
                path = after;
                let word = match typed {
                    Some((kind, value)) => {
                        let (word, decimal) = kind.word(&value);
                        *cleared |= decimal;
                        word?
                    }
                    None => Word::Nothing,
                };
                if word != Word::Nothing {
                    if read.word != Word::Nothing || read.junk {
                        return Err(Miss::Unmeasured);
                    }
                    read.word = word;
                }
            }
            _ if read.word == Word::Nothing => {
                let (word, after) = bare(path)?;
                read.word = Word::Wide(word);
                path = after;
            }
            _ => {
                read.junk = true;
                path = if unit == ESCAPE { rest.split_first().ok_or(Miss::Word)?.1 } else { rest };
            }
        }
    }
    Ok(read)
}

/// `[` の後の番目。
///
/// # 契約
/// - 拒む: 数字だけでないか終わらなければ `Index`、16 ビットに収まらなければ `Far` @test(names_are_read_as_windows)
/// - 後: 番目と、`]` の後 @test(names_are_read_as_windows)
///
/// 篩型で絞らない: 名前はどの文字列でも (拒む)
#[flux_rs::spec(fn(&[u16]) -> Result<(u16, &[u16]), Miss>)]
fn index(path: &[u16]) -> Result<(u16, &[u16]), Miss> {
    let mut value = None;
    let mut path = path;
    while let Some((&unit, rest)) = path.split_first() {
        match (unit, value) {
            (0x30..=0x39, _) => value = Some(value.unwrap_or(0_u32).saturating_mul(10).saturating_add(u32::from(unit.wrapping_sub(0x30)))),
            (CLOSE, Some(value)) => return u16::try_from(value).map(|value| (value, rest)).map_err(|_| Miss::Far),
            _ => return Err(Miss::Index),
        }
        path = rest;
    }
    Err(Miss::Index)
}

/// 言葉。
///
/// # 契約
/// - 拒む: `\` で終われば `Word` @test(names_are_read_as_windows)
/// - 後: 次の `/` か `[` か `{` までの言葉と、その後 @test(names_are_read_as_windows)
///
/// 篩型で絞らない: 名前はどの文字列でも (拒む)
#[flux_rs::spec(fn(&[u16]) -> Result<(Vec<u16>, &[u16]), Miss>)]
fn bare(path: &[u16]) -> Result<(Vec<u16>, &[u16]), Miss> {
    let mut word = Vec::new();
    let mut path = path;
    while let Some((&unit, rest)) = path.split_first() {
        match unit {
            SLASH | OPEN | LEFT => break,
            ESCAPE => {
                let (&unit, rest) = rest.split_first().ok_or(Miss::Word)?;
                word.push(unit);
                path = rest;
            }
            _ => {
                word.push(unit);
                path = rest;
            }
        }
    }
    Ok((word, path))
}

/// `{型=値}` の型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Typed {
    /// str。
    Ansi,
    /// wstr。
    Wide,
    /// guid。
    Guid,
    /// 数。
    Number(Numeric),
}

impl Typed {
    /// 型の名前から。
    ///
    /// # 契約
    /// - 拒む: 知らない名前は `Kind` @test(names_are_read_as_windows)
    /// - 後: 大文字と小文字を区別しない型 @test(names_are_read_as_windows)
    ///
    /// 篩型で絞らない: 名前はどの文字列でも (拒む)
    #[flux_rs::spec(fn(&[u16]) -> Result<Self, Miss>)]
    fn named(name: &[u16]) -> Result<Typed, Miss> {
        if same("str", name) {
            Ok(Typed::Ansi)
        } else if same("wstr", name) {
            Ok(Typed::Wide)
        } else if same("guid", name) {
            Ok(Typed::Guid)
        } else {
            Numeric::named(|known| same(known, name)).map(Typed::Number).ok_or(Miss::Kind)
        }
    }

    /// 値 `value` の名前。
    ///
    /// # 契約
    /// - 拒む: 読めない GUID は `Argument`、読めない数はその訳 @test(names_are_read_as_windows)
    /// - 後: 名前と、十進として読んだか (読めなくても) @test(names_are_read_as_windows)
    ///
    /// 篩型で絞らない: 値はどの文字列でも (拒む)
    #[flux_rs::spec(fn(Self, &[u16]) -> (Result<Word, Miss>, bool))]
    fn word(self, value: &[u16]) -> (Result<Word, Miss>, bool) {
        match self {
            Typed::Ansi => (Ok(Word::Ansi(value.to_vec())), false),
            Typed::Wide => (Ok(Word::Wide(value.to_vec())), false),
            Typed::Guid => (guid(value).map(Word::Guid).ok_or(Miss::Argument), false),
            Typed::Number(kind) => {
                let (key, decimal) = number::key(kind, value);
                (key.map(Word::Number), decimal)
            }
        }
    }
}

/// `{` の後の型と値。
///
/// # 契約
/// - 拒む: 知らない型か `=` が無ければ `Kind`、値が終わらなければ `Word` @test(names_are_read_as_windows)
/// - 後: 型と値と、`}` の後。`{}` は `None` @test(names_are_read_as_windows)
///
/// 篩型で絞らない: 名前はどの文字列でも (拒む)
#[flux_rs::spec(fn(&[u16]) -> Result<(Option<(Typed, Vec<u16>)>, &[u16]), Miss>)]
fn typed(path: &[u16]) -> Result<(Option<(Typed, Vec<u16>)>, &[u16]), Miss> {
    if let Some((&RIGHT, rest)) = path.split_first() {
        return Ok((None, rest));
    }
    let mut name = Vec::new();
    let mut path = path;
    loop {
        let (&unit, rest) = path.split_first().ok_or(Miss::Kind)?;
        path = rest;
        if unit == EQUAL {
            break;
        }
        name.push(unit);
    }
    let kind = Typed::named(&name)?;
    let mut value = Vec::new();
    loop {
        let (&unit, rest) = path.split_first().ok_or(Miss::Word)?;
        path = rest;
        match unit {
            RIGHT => return Ok((Some((kind, value)), path)),
            ESCAPE => {
                let (&unit, rest) = path.split_first().ok_or(Miss::Word)?;
                value.push(unit);
                path = rest;
            }
            _ => value.push(unit),
        }
    }
}

/// `568D8936-C0A9-4923-905D-DF2B38238FBC` の形の GUID を、メモリの並びにする。
///
/// # 契約
/// - 拒む: 桁の数か区切りが違えば `None` @test(names_are_read_as_windows)
/// - 後: 初めの三つの数は小さい桁から並ぶ 16 バイト @test(names_are_read_as_windows)
///
/// 篩型で絞らない: 文字列はどの値でも (拒む)
#[flux_rs::spec(fn(&[u16]) -> Option<[u8; 16]>)]
fn guid(text: &[u16]) -> Option<[u8; 16]> {
    if text.len() != 36 {
        return None;
    }
    let mut digits = Vec::new();
    for (at, &unit) in text.iter().enumerate() {
        if matches!(at, 8 | 13 | 18 | 23) {
            if unit != 0x2d {
                return None;
            }
        } else {
            digits.push(super::number::digit(unit, 16)?);
        }
    }
    let mut bytes = Vec::new();
    for pair in digits.as_chunks::<2>().0 {
        let [high, low] = *pair;
        bytes.push(high.wrapping_shl(4) | low);
    }
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = <[u8; 16]>::try_from(bytes).ok()?;
    Some([d, c, b, a, f, e, h, g, i, j, k, l, m, n, o, p])
}

impl Step<'_> {
    /// 種類 `kind` の塊が、この名前を ANSI の文字列から読み替えるか。
    ///
    /// # 契約
    /// - 後: 言葉の名前を持つ塊と XMP への `{str=…}`、tEXt への無い名前なら真 @test(names_are_read_as_windows)
    ///
    /// 篩型で絞らない: 名前はどれでも
    #[flux_rs::spec(fn(&Self, Kind) -> bool)]
    const fn converts(&self, kind: Kind) -> bool {
        if self.index.is_some() {
            return false;
        }
        match self.word {
            Word::Ansi(_) => !matches!(kind, Kind::Text | Kind::App0 | Kind::Unknown),
            Word::Nothing => matches!(kind, Kind::Text),
            Word::Wide(_) | Word::Guid(_) | Word::Number(_) => false,
        }
    }
}

impl Block {
    /// 区切りの指すもの。`place` はこの塊の所。
    ///
    /// # 契約
    /// - 拒む: 無い名前は、種類ごとに `Absent` か `Argument` @test(names_are_read_as_windows)
    /// - 後: iTXt の中の XMP か、値 @test(names_are_read_as_windows)
    ///
    /// 篩型で絞らない: 名前はどれでも (拒む)
    #[flux_rs::spec(fn(&Self, &Step, Place, fn(&[u16]) -> Option<Vec<u8>>) -> Result<Found, Miss>)]
    fn item(&self, step: &Step<'_>, place: Place, ansi: Ansi) -> Result<Found, Miss> {
        let inner = match &step.word {
            Word::Wide(word) => handler(word).ok(),
            Word::Guid(guid) => Some(Kind::ALL.into_iter().find(|kind| kind.guid() == *guid)),
            Word::Nothing | Word::Ansi(_) | Word::Number(_) => None,
        };
        if let Some(inner) = inner {
            return match (self.kind, place) {
                (Kind::Itxt, Place::Entry(at)) if inner == Some(Kind::Xmp) && !step.junk => Ok(Found::Block(Place::Xmp(at))),
                (Kind::Itxt | Kind::Unknown, _) => Err(Miss::Argument),
                _ => Err(Miss::Absent),
            };
        }
        if step.index.is_some() {
            return Err(Miss::Argument);
        }
        let value = self.value(&step.word, ansi)?;
        match (value, place) {
            (Value::Block(_), Place::Entry(at)) => Ok(Found::Block(Place::Xmp(at))),
            _ => Ok(Found::Value(value.clone())),
        }
    }

    /// 名前 `word` の値。
    ///
    /// # 契約
    /// - 拒む: 無い名前は、種類ごとに `Absent` か `Argument`。tEXt の名前と比べる、ANSI への変換を測っていない名前は `Unmeasured` @test(names_are_read_as_windows)
    /// - 後: 値 @test(names_are_read_as_windows)
    ///
    /// 篩型で絞らない: 名前はどれでも (拒む)
    #[flux_rs::spec(fn(&Self, &Word, fn(&[u16]) -> Option<Vec<u8>>) -> Result<&Value, Miss>)]
    fn value(&self, word: &Word, ansi: Ansi) -> Result<&Value, Miss> {
        let text = match word {
            Word::Nothing => {
                if self.kind == Kind::Text {
                    return Err(Miss::Absent);
                }
                if self.kind == Kind::App0 {
                    return self.numbered(0);
                }
                return self.items.iter().find(|item| item.name == Name::Nothing).map(|item| &item.value).ok_or(Miss::Argument);
            }
            Word::Number(key) => {
                return match (self.kind, key) {
                    (Kind::Unknown | Kind::Xmp, _) => Err(Miss::Argument),
                    (Kind::Text, _) | (_, None) => Err(Miss::Absent),
                    (Kind::App0, Some(key)) => self.numbered(*key),
                    (_, Some(key)) => key.checked_sub(1).and_then(|at| self.items.get(usize::from(at))).map(|item| &item.value).ok_or(Miss::Argument),
                };
            }
            Word::Guid(_) => return Err(Miss::Absent),
            Word::Wide(text) | Word::Ansi(text) => text,
        };
        for item in &self.items {
            let found = match &item.name {
                Name::Word(name) => same(name, text),
                Name::Text(key) => ansi(text).ok_or(Miss::Unmeasured)? == *key,
                Name::Number(_) | Name::Nothing => false,
            };
            if found {
                return Ok(&item.value);
            }
        }
        Err(if matches!(self.kind, Kind::Text | Kind::App0 | Kind::Xmp) { Miss::Absent } else { Miss::Argument })
    }

    /// 番号 `key` の値。
    ///
    /// # 契約
    /// - 拒む: 無い番号は `Argument` @test(names_are_read_as_windows)
    /// - 後: 値 @test(names_are_read_as_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (拒む)
    #[flux_rs::spec(fn(&Self, u16) -> Result<&Value, Miss>)]
    fn numbered(&self, key: u16) -> Result<&Value, Miss> {
        self.items.iter().find(|item| item.name == Name::Number(key)).map(|item| &item.value).ok_or(Miss::Argument)
    }
}
