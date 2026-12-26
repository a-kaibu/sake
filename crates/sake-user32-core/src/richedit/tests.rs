//! RICHEDIT の行と選択と書式の性質の試験。

use proptest::prelude::*;
use sake_geom::Size;
use sake_raster::gdi::region::Area;

use super::{BREAK, LOGFONT_LEN, Line, Page, Rows, Selected, across, appendable, both_words, characters, format_bytes, lines, selected};

/// 試験の二バイトの文字の始めのバイト。
fn lead(byte: u8) -> bool {
    byte >= 0x81
}

/// CR と LF の無い行。
fn row() -> impl Strategy<Value = Vec<u8>> {
    proptest::collection::vec(0x20u8..=0xFF, 0..8)
}

/// 一バイトか二バイトの文字の並びと、それぞれの文字。
fn letters() -> impl Strategy<Value = Vec<Vec<u8>>> {
    proptest::collection::vec(prop_oneof![(0x20u8..0x81).prop_map(|byte| vec![byte]), (0x81u8..=0xFF, any::<u8>()).prop_map(|(head, tail)| vec![head, tail])], 0..10)
}

/// CR LF で切り、終わりの CR LF の後ろは空の行。
#[test]
fn the_lines_end_at_the_breaks() {
    let line = |start, text: &[u8]| Line { start, text: text.to_vec() };
    assert_eq!(lines(b""), vec![line(0, b"")]);
    assert_eq!(lines(b"ab"), vec![line(0, b"ab")]);
    assert_eq!(lines(b"ab\r\n"), vec![line(0, b"ab"), line(4, b"")]);
    assert_eq!(lines(b"\r\n\r\nc"), vec![line(0, b""), line(2, b""), line(4, b"c")]);
}

/// 932 の二バイトの文字は一つに数え、途中の位置は次の文字の始めになる。一バイトのコードページはバイトごと。
#[test]
fn the_characters_are_counted_by_their_lead_bytes() {
    let text = b"\x82\xA0a\x82\xA2";
    assert_eq!([0, 1, 2, 3, 4, 5].map(|at| characters(text, Some(lead), at)), [(3, 0), (3, 2), (3, 2), (3, 3), (3, 5), (3, 5)]);
    assert_eq!([0, 1, 4, 5].map(|at| characters(text, None, at)), [(5, 0), (5, 1), (5, 4), (5, 5)]);
}

/// 書式は 26 バイトの頭の後に名前と終わりの 0 が続き、そこで終わる。太い書体の書式は無い。
#[test]
fn the_format_ends_at_the_end_of_the_face() {
    let logfont = |weight: u8| -> [u8; LOGFONT_LEN] {
        core::array::from_fn(|at| match at {
            0 => 12,
            16 => weight,
            17 => 1,
            23 => 128,
            27 => 0x32,
            28 => b'M',
            29 => b'S',
            31 => b'x',
            _ => 0,
        })
    };
    let head = [60, 0, 0, 0, 0x3F, 0, 0, 0xF8, 0, 0, 0, 0x40, 180, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 128, 0x32];
    assert_eq!(format_bytes(&logfont(0x90)), Some([&head[..], b"MS\0"].concat()));
    assert_eq!(format_bytes(&logfont(0xBC)), None);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 測った書体の書式は、twip の高さと、文字の組と幅の種類と名前を持つ。
    #[test]
    fn the_format_carries_the_height_and_the_face(height in -1000i32..1000, charset in any::<u8>(), pitch in any::<u8>(), face in proptest::collection::vec(1u8..=255, 0..31)) {
        let mut logfont = [0u8; LOGFONT_LEN];
        let fields = [(0, height.to_le_bytes().to_vec()), (16, 400u32.to_le_bytes().to_vec()), (23, vec![charset]), (27, vec![pitch]), (28, face.clone())];
        for (at, bytes) in fields {
            for (to, byte) in logfont.iter_mut().skip(at).zip(bytes) {
                *to = byte;
            }
        }
        let bytes = format_bytes(&logfont);
        let twips = height.unsigned_abs().saturating_mul(15).to_le_bytes();
        prop_assert_eq!(bytes.as_ref().and_then(|bytes| bytes.get(12..16)), Some(&twips[..]));
        let tail = [&[charset, pitch][..], &face, &[0]].concat();
        prop_assert_eq!(bytes.as_ref().and_then(|bytes| bytes.get(24..)), Some(&tail[..]));
    }

    /// 行を CR LF でつなぐと元の文字になり、始めは行のある所を指す。
    #[test]
    fn the_lines_join_back_to_the_text(rows in proptest::collection::vec(row(), 1..6)) {
        let text = rows.join(BREAK);
        let found = lines(&text);
        prop_assert_eq!(found.iter().map(|line| line.text.clone()).collect::<Vec<_>>(), rows);
        for line in found {
            prop_assert_eq!(text.get(line.start..).and_then(|rest| rest.get(..line.text.len())), Some(&line.text[..]));
        }
    }

    /// 文字の数は単位の数で、途中の位置は次の文字の始めになる。
    #[test]
    fn a_position_moves_to_the_next_character(letters in letters(), at in 0usize..24) {
        let text = letters.concat();
        let starts: Vec<usize> = letters.iter().scan(0usize, |place, letter| {
            let start = *place;
            *place = place.saturating_add(letter.len());
            Some(start)
        }).collect();
        let (units, next) = characters(&text, Some(lead), at);
        prop_assert_eq!(u32::try_from(letters.len()).ok(), Some(units));
        prop_assert_eq!(next, starts.into_iter().find(|start| *start >= at).unwrap_or(text.len()));
    }

    /// 選べるのは、文字の終わりから後ろの空の選択と、空の文字の全体だけ。
    #[test]
    fn only_the_tail_or_the_empty_whole_is_selected(text in row(), from in prop_oneof![0u32..12, any::<u32>()], to in prop_oneof![0u32..12, Just(u32::MAX), any::<u32>()], wide in any::<bool>()) {
        let lead: Option<fn(u8) -> bool> = wide.then_some(lead);
        let (units, _) = characters(&text, lead, 0);
        let want = if text.is_empty() && from == 0 && to == u32::MAX {
            Some(Selected { whole: true, end: if wide { 2 } else { 0 } })
        } else {
            (from == to && to >= units && i32::try_from(to).is_ok()).then_some(Selected { whole: false, end: units })
        };
        prop_assert_eq!(selected(&text, lead, from..to), want);
    }

    /// 足せるのは、CR LF だけで行を切り、合わせて上限に収まる文字。
    #[test]
    fn only_whole_breaks_within_the_limit_are_appended(old in row(), rows in proptest::collection::vec(row(), 1..4), stray in proptest::option::of(prop_oneof![Just(b'\r'), Just(b'\n')]), limit in 0usize..40) {
        let mut added = rows.join(BREAK);
        added.extend(stray);
        let fits = old.len().saturating_add(added.len()) <= limit;
        prop_assert_eq!(appendable(&old, &added, limit), fits && stray.is_none());
    }

    /// 上下の語は同じ終わりの位置。
    #[test]
    fn both_words_are_the_end(end in any::<u16>()) {
        let [low, high] = end.to_le_bytes();
        prop_assert_eq!(both_words(end).to_le_bytes(), [low, high, low, high]);
    }

    /// 行は上の余白から行の高さごとに並び、幅を超える行は足せない。
    #[test]
    fn the_rows_are_stacked_below_the_margin(charset in prop_oneof![Just(128u8), any::<u8>()], text in 1i64..64, wides in proptest::collection::vec(0i64..100, 1..6), width in 0i64..120, height in 0i64..600) {
        let rows = Rows::of(charset, text);
        let mut page = Page::new(rows);
        for wide in &wides {
            let added = page.push(Line { start: 0, text: Vec::new() }, *wide, Size { width, height });
            prop_assert_eq!(added.is_some(), wide.saturating_add(2) <= width);
        }
        for (top, row) in (0i64..).map(|number| number.saturating_mul(rows.height).saturating_add(1)).zip(&page.placed) {
            prop_assert_eq!(row.top, top);
            prop_assert_eq!(page.origin(row), (1, top.saturating_add(rows.above)));
            prop_assert_eq!(across(row.wide), row.wide.saturating_add(1));
        }
        let count = i64::try_from(page.placed.len()).map(|count| count.saturating_mul(rows.height).saturating_add(1) <= height);
        prop_assert_eq!(Ok(page.fits(height)), count);
    }

    /// 位置の手前の文字は、その位置のある行の始めからの文字。
    #[test]
    fn the_text_before_a_position_is_on_its_row(rows in proptest::collection::vec(row(), 1..5), index in 0usize..48) {
        let text = rows.join(BREAK);
        let mut page = Page::new(Rows::of(0, 16));
        for line in lines(&text) {
            prop_assert_eq!(page.push(line, 0, Size { width: 2, height: 0 }), Some(()));
        }
        let found = page.upto(index, None);
        let row = page.placed.iter().rev().find(|row| row.line.start <= index);
        let before = row.and_then(|row| row.line.text.get(..index.saturating_sub(row.line.start).min(row.line.text.len())));
        prop_assert_eq!(found, row.zip(before));
    }

    /// キャレットは最後の行の文字の右の、幅 1・行の高さ。
    #[test]
    fn the_caret_follows_the_last_row(wides in proptest::collection::vec(0i64..100, 0..5), text in 1i64..64) {
        let rows = Rows::of(0, text);
        let mut page = Page::new(rows);
        for wide in &wides {
            prop_assert_eq!(page.push(Line { start: 0, text: Vec::new() }, *wide, Size { width: 200, height: 0 }), Some(()));
        }
        let want = wides.last().zip(page.placed.last()).map(|(wide, row)| {
            Area { left: wide.saturating_add(1), top: row.top, right: wide.saturating_add(2), bottom: row.top.saturating_add(text) }
        });
        prop_assert_eq!(page.caret(), want);
    }
}
