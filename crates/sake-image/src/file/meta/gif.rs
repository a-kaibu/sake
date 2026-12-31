//! GIF の塊。全体は画面の見出しと初めの絵より前の拡張、絵はその見出しと前の絵からの間の拡張を持つ。

use std::rc::Rc;

use sake_num::{Absent, OrAbsent as _};

use super::super::gif::{Extension, Layout, Section, loops};
use super::{Block, Entry, Kind, Value, block, text, unknown};

/// `picture` 番目の絵 (`None` ならファイル全体) の塊。
///
/// # 契約
/// - 後: 絵の扱いは初めの絵のものも絵に、初めの絵より前のほかの拡張は全体に付く。終わりの絵より後の拡張はどこにも無い @test(blocks_match_windows)
pub(super) fn blocks(data: &[u8], picture: Option<u32>) -> Vec<Entry> {
    let Ok(layout) = Layout::read(data) else { return Vec::new() };
    let parts = layout.sections.iter().map(|section| match section {
        Section::Extension(Extension::Control(control)) => GifPart::Control(*control),
        Section::Extension(Extension::Other { label, raw, body }) => GifPart::Extension { label: *label, raw, body },
        Section::Shot(shot) => GifPart::Shot(shot.head),
    });
    assembled(layout.head, parts, picture)
}

/// 塊の読み手の元になる一つの区画。
#[derive(Clone, Copy, Debug)]
pub enum GifPart<'a> {
    /// 絵の扱いの中身。
    Control([u8; 4]),
    /// ほかの拡張。`raw` は区切りから終わりの 0 まで、`body` は長さの付いた小さい塊の並び。
    Extension {
        /// 拡張の種類。
        label: u8,
        /// 塊の全て。
        raw: &'a [u8],
        /// 小さい塊の並び。
        body: &'a [u8],
    },
    /// 区切りを除いた絵の記述子。
    Shot([u8; 9]),
    /// 中身を読んでいない塊。
    Unread,
    /// 尋ねられてから読む塊。`index` は読むときに指す番目。
    Pending {
        /// 塊の種類。
        label: Label,
        /// 番目。
        index: u32,
    },
}

/// 尋ねられてから読む塊の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label {
    /// 注釈の拡張。
    Comment,
    /// 11 バイトの名前の応用の拡張。
    Application,
    /// 絵の記述子。
    Image,
}

/// 画面の見出し `head` と区画の並び `parts` からの `picture` の塊。
///
/// # 契約
/// - 拒む: 中身を読んでいない区画は `Unmeasured` @test(blocks_match_windows) @test(unread_parts_are_unmeasured)
/// - 後: [`blocks`] と同じ並び @test(blocks_match_windows)
pub(super) fn assembled<'a>(head: [u8; 13], parts: impl Iterator<Item = GifPart<'a>>, picture: Option<u32>) -> Vec<Entry> {
    let mut before = Vec::new();
    let mut looped = false;
    let mut number = 0_u32;
    let mut applications = 0_u32;
    for part in parts {
        match part {
            GifPart::Control(control) => {
                if picture.is_some() {
                    before.push(controlled(control));
                }
            }
            GifPart::Unread => before.push(Entry::Unmeasured),
            GifPart::Pending { label: Label::Image, index } => {
                if picture.is_none_or(|wanted| wanted == number) {
                    let first = if picture.is_some() { pending(Kind::Image, index) } else { screen(head) };
                    return std::iter::once(first).chain(before).collect();
                }
                before.clear();
                applications = 0;
                number = number.saturating_add(1);
            }
            GifPart::Pending { label: Label::Comment, index } => {
                if number > 0 || picture.is_none() {
                    before.push(pending(Kind::Comment, index));
                }
            }
            GifPart::Pending { label: Label::Application, index } => {
                if number > 0 || picture.is_none() {
                    // 二つ目の応用は、中身の繰り返しの塊で並ぶかが決まるので、読む前には分からない。
                    applications = applications.saturating_add(1);
                    before.push(if applications > 1 { Entry::Unmeasured } else { pending(Kind::Application, index) });
                }
            }
            GifPart::Extension { label, raw, body } => {
                let repeats = loops(label, body).is_some_and(|rest| rest.first().is_some_and(|count| *count >= 3) && rest.get(1) == Some(&1));
                let again = repeats && looped;
                looped |= repeats;
                if !again && (number > 0 || picture.is_none()) {
                    before.extend(other(label, raw, body));
                }
            }
            GifPart::Shot(shot) => {
                if picture.is_none_or(|wanted| wanted == number) {
                    let first = if picture.is_some() { drawn(shot) } else { screen(head) };
                    return std::iter::once(first).chain(before).collect();
                }
                before.clear();
                number = number.saturating_add(1);
            }
        }
    }
    Vec::new()
}

/// まだ読んでいない `kind` の塊。
///
/// # 契約
/// - 後: 値の無い、番目を持つ塊 @test(pending_parts_are_read_when_asked)
fn pending(kind: Kind, index: u32) -> Entry {
    Entry::Block(Rc::new(Block { kind, items: Vec::new(), broken: false, unread: Some(index) }))
}

/// 旗 `flags` の下から `at` 番目のビット。
///
/// # 契約
/// - 後: ビットの真偽 @test(blocks_match_windows)
const fn flag(flags: u8, at: u32) -> Value {
    Value::Flag(flags.wrapping_shr(at) & 1 == 1)
}

/// 画面の見出し。
///
/// # 契約
/// - 後: 九つの値 @test(blocks_match_windows)
fn screen(head: [u8; 13]) -> Entry {
    let [s0, s1, s2, s3, s4, s5, w0, w1, h0, h1, flags, ground, aspect] = head;
    block(Kind::Screen, vec![
        ("Signature", Value::Bytes(vec![s0, s1, s2, s3, s4, s5])),
        ("Width", Value::Short(u16::from_le_bytes([w0, w1]))),
        ("Height", Value::Short(u16::from_le_bytes([h0, h1]))),
        ("GlobalColorTableFlag", flag(flags, 7)),
        ("ColorResolution", Value::Byte(flags.wrapping_shr(4) & 7)),
        ("SortFlag", flag(flags, 3)),
        ("GlobalColorTableSize", Value::Byte(flags & 7)),
        ("BackgroundColorIndex", Value::Byte(ground)),
        ("PixelAspectRatio", Value::Byte(aspect)),
    ])
}

/// 絵の見出し。
///
/// # 契約
/// - 後: 八つの値。大きさの無い絵は `Unmeasured` @test(blocks_match_windows) @test(empty_shots_are_unmeasured)
fn drawn([x0, x1, y0, y1, w0, w1, h0, h1, flags]: [u8; 9]) -> Entry {
    if [w0, w1] == [0, 0] || [h0, h1] == [0, 0] {
        return Entry::Unmeasured;
    }
    block(Kind::Image, vec![
        ("Left", Value::Short(u16::from_le_bytes([x0, x1]))),
        ("Top", Value::Short(u16::from_le_bytes([y0, y1]))),
        ("Width", Value::Short(u16::from_le_bytes([w0, w1]))),
        ("Height", Value::Short(u16::from_le_bytes([h0, h1]))),
        ("LocalColorTableFlag", flag(flags, 7)),
        ("InterlaceFlag", flag(flags, 6)),
        ("SortFlag", flag(flags, 5)),
        ("LocalColorTableSize", Value::Byte(flags & 7)),
    ])
}

/// 絵の扱いの拡張。
///
/// # 契約
/// - 後: 五つの値 @test(blocks_match_windows)
fn controlled([flags, low, high, index]: [u8; 4]) -> Entry {
    block(Kind::Control, vec![
        ("Disposal", Value::Byte(flags.wrapping_shr(2) & 7)),
        ("UserInputFlag", flag(flags, 1)),
        ("TransparencyFlag", flag(flags, 0)),
        ("Delay", Value::Short(u16::from_le_bytes([low, high]))),
        ("TransparentColorIndex", Value::Byte(index)),
    ])
}

/// 絵の扱いでない拡張。
///
/// # 契約
/// - 拒む: 注釈・応用・文字の拡張のほかは `None` @test(blocks_match_windows)
/// - 後: 注釈は小さい塊をつないだ文字列、11 文字の名前の応用は名前と小さい塊の並び、ほかの応用と文字の拡張は中身を読まない塊。回数の塊の無い繰り返しに塊が続けば、名前の値は無く、並びは空 @test(blocks_match_windows) @test(sake::guests wicloops::the_default_host_matches_windows)
fn other(label: u8, raw: &[u8], body: &[u8]) -> Option<Entry> {
    match label {
        0xfe => {
            let mut whole = Vec::new();
            let mut rest = body;
            while let Some((&count, after)) = rest.split_first() {
                let (part, left) = after.split_at_checked(usize::from(count)).absent(Absent::PastEnd, (after, &[]));
                whole.extend_from_slice(part);
                rest = left;
            }
            Some(block(Kind::Comment, vec![("TextEntry", Value::Text(text(&whole)))]))
        }
        // 回数の塊の無い繰り返しの、0 の後に塊が続くもの。
        0xff if loops(label, body).is_some_and(|rest| rest.len() > 1 && rest.first() == Some(&0)) => Some(block(Kind::Application, vec![("Application", Value::Empty), ("Data", Value::Bytes(Vec::new()))])),
        0xff => match body.strip_prefix(&[11]).and_then(|named| named.split_at_checked(11)) {
            Some((name, data)) => {
                // 回数の塊の無い繰り返しの 0 は中身に入らない。
                let data = if loops(label, body).is_some_and(|rest| rest == [0]) { &[] } else { data };
                Some(block(Kind::Application, vec![("Application", Value::Bytes(name.to_vec())), ("Data", Value::Bytes(data.to_vec()))]))
            }
            None => Some(unknown(raw)),
        },
        0x01 => Some(unknown(raw)),
        _ => None,
    }
}
