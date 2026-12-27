//! 文書の並べ方の試験。

use proptest::prelude::*;

use super::{Extent, Item, Laid, Page, Refusal, Shown, estimate, items, lay, letters, links, page};

fn units(text: &str) -> Vec<u16> {
    letters(&text.encode_utf16().collect::<Vec<_>>())
}

fn laid(text: &str, limit: i32, kept: bool) -> Result<Laid, Refusal> {
    let letters = units(text);
    let widths: Vec<i32> = letters.iter().map(|letter| if *letter < 0x20 { 0 } else if *letter < 0x80 { 6 } else { 12 }).collect();
    lay(&letters, &widths, Page { limit, kept })
}

/// CR LF と、一つだけの CR と LF が、一つの段落の終わりになる。
#[test]
fn paragraph_ends_become_one_letter() {
    assert_eq!(units("a\r\nb\rc\nd\r\r\n"), units("a\rb\rc\rd\r\r"));
    assert_eq!(units("\n\r"), vec![0x0D, 0x0D]);
}

/// 測った文書の高さ (guest/wizlines.ja-golden の mixed の max と、日本語の文書を読んだ後の lines)。
#[test]
fn the_line_heights_of_a_document() {
    for (text, count, height) in [
        ("a\r\nb\r\nc\r\n漢\r\nd\r\ne\r\nf\r\ng\r\nh", 9, 0x84),
        ("漢\r\na\r\nb\r\nc\r\nd\r\ne\r\nf\r\ng\r\nh", 9, 0x90),
        ("a\r\nb\r\nc\r\nd\r\ne\r\nf\r\ng\r\nh\r\n漢\r\n", 10, 0x7C),
        ("漢\r\n\r\n\r\n\r\n\r\n\r\n\r\n\r\n", 9, 0x8C),
        ("\r\n\r\n\r\n\r\n\r\n\r\n\r\n\r\n漢", 9, 0x70),
        ("a\r\nb\r\nc\r\nd\r\ne\r\nf\r\ng\r\nh\r\n", 9, 0x6C),
    ] {
        assert_eq!(laid(text, 77, false).map(|laid| (laid.rows.len(), laid.height)), Ok((count, height)), "{text:?}");
    }
    assert_eq!(laid("1\r\n2", 77, true).map(|laid| laid.height), Ok(32));
    assert_eq!(laid("1\r\n", 77, true), Err(Refusal::Line));
    assert_eq!(laid("aa 漢", 13, false), Err(Refusal::Line));
}

/// 測っていない組の所で分ける行だけを断る。
#[test]
fn only_a_line_split_at_an_unmeasured_pair_is_refused() {
    let heads = |text: &str, limit| laid(text, limit, false).map(|laid| laid.rows.iter().map(|row| row.head).collect::<Vec<_>>());
    assert_eq!(heads("漢漢漢漢", 36), Ok(vec![0, 3]));
    assert_eq!(heads("漢漢漢、漢", 36), Ok(vec![0, 2]));
    assert_eq!(heads("漢a、漢漢", 36), Ok(vec![0, 3]));
    assert_eq!(heads("漢漢a、漢", 36), Err(Refusal::Wrap));
    assert_eq!(heads("abcdefgh", 36), Ok(vec![0, 6]));
}

/// 測ったリンクの終わり (guest/wizlines.ja-golden の picture wide)。
#[test]
fn links_end_where_they_were_measured() {
    let found = |text: &str| {
        let letters = units(text);
        links(&letters).map(|links| links.into_iter().map(|link| letters.get(link).unwrap_or_default().to_vec()).collect::<Vec<_>>())
    };
    for (text, link) in [
        ("は http://www.example.org/ を", "http://www.example.org/"),
        ("(www.example.com)、", "www.example.com"),
        ("、mailto:sake@example.org。", "mailto:sake@example.org"),
        ("ftp://ftp.example.net/a_b?c=1 end", "ftp://ftp.example.net/a_b?c=1"),
        ("https://example.org/漢字", "https://example.org/"),
    ] {
        assert_eq!(found(text), Ok(vec![units(link)]), "{text}");
    }
    assert_eq!(found("the Example.org Foundation"), Ok(vec![]));
    assert_eq!(found("http://example.org/."), Err(Refusal::Link));
}

/// 左右の余白を一つずつ除いた幅に並べる。
#[test]
fn the_page_leaves_the_margins() {
    assert_eq!(page(true, 79), Page { limit: 77, kept: true });
}

/// リンクとタブで文字の列が分かれ、リンクには下線が付く。
#[test]
fn links_and_tabs_split_the_drawn_text() {
    let letters = units("a\twww.a.jp b");
    let widths: Vec<i32> = letters.iter().map(|letter| if *letter < 0x20 { 0 } else { 6 }).collect();
    let laid = lay(&letters, &widths, Page { limit: 400, kept: false }).unwrap();
    let links = links(&letters).unwrap();
    let drawn = items(Shown { letters: &letters, widths: &widths, rows: &laid.rows, links: &links }, 100).unwrap();
    assert_eq!(drawn, vec![
        Item::Text { at: (1, 1), letters: 0..1, link: false },
        Item::Text { at: (49, 1), letters: 2..10, link: true },
        Item::Underline { left: 49, top: 12, right: 97, bottom: 13 },
        Item::Text { at: (97, 1), letters: 10..12, link: false },
    ]);
}

proptest! {
    /// 見積もりの幅は、どの段落の文字の数よりも小さくならない。
    #[test]
    fn the_estimate_bounds_every_paragraph(units in prop::collection::vec(prop_oneof![Just(0x0Du16), Just(0x09), 0x20u16..0x7F], 0..64)) {
        let Extent { rows, widest } = estimate(&units);
        prop_assert_eq!(usize::try_from(rows).unwrap(), units.split(|unit| *unit == 0x0D).count());
        for paragraph in units.split(|unit| *unit == 0x0D) {
            prop_assert!(usize::try_from(widest).unwrap() >= paragraph.len().saturating_mul(16));
        }
    }

    /// リンクは文書の中にあり、重ならず順に並び、測った始まりの並びを持つ。
    #[test]
    fn links_are_ordered_parts_of_the_document(head in "[a-z ]{0,8}", host in "[a-z]{1,8}", tail in "[a-z ]{0,8}") {
        let letters = units(&format!("{head} www.{host} {tail}"));
        let found = links(&letters).unwrap();
        prop_assert_eq!(found.len(), 1);
        for link in found {
            let text = letters.get(link).unwrap_or_default();
            let wanted = units(&format!("www.{host}"));
            prop_assert_eq!(text, wanted.as_slice());
        }
    }
}
