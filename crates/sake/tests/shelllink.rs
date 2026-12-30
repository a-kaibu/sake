//! MS Shell Dlg 2 の行の寸法 (guest/shelldlg.ja-golden) と、つないだ MS UI Gothic の字の置き場所 (guest/shelllink.golden) の突き合わせ。
//!
//! sake はつないだ字を Tahoma の行の基線に揃えて描く。二つの実機の出力がその規則に従うことを、測った全ての高さで確かめる。

#[cfg(test)]
mod shelllink {
    use sake_testkit::{GUESTS, SHELLLINK_GOLDEN};

    /// MS UI Gothic の usWinAscent と em の単位。
    const GOTHIC: (u32, u32) = (220, 256);

    /// 行 `line` の欄 `name` の 16 進の値。
    fn value(line: &str, name: &str) -> u32 {
        let text = line.split(' ').find_map(|part| part.strip_prefix(name)?.strip_prefix("=0x")).unwrap();
        u32::from_str_radix(text, 16).unwrap()
    }

    #[test]
    fn the_linked_glyphs_sit_on_the_line_of_the_shell_font() {
        let sizes = GUESTS.iter().find(|guest| guest.name == "shelldlg").and_then(|guest| guest.japanese).unwrap();
        let sizes = String::from_utf8_lossy(sizes.0).into_owned();
        let plain: Vec<&str> = sizes.lines().filter(|line| line.starts_with("row ") && value(line, "weight") == 400).collect();
        let links = String::from_utf8_lossy(SHELLLINK_GOLDEN).into_owned();
        let links: Vec<&str> = links.lines().filter(|line| line.starts_with("row ")).collect();
        assert_eq!((plain.len(), links.len()), (55, 55));
        for (font, link) in plain.into_iter().zip(links) {
            assert_eq!(value(font, "asked"), value(link, "asked"));
            let (up, em) = GOTHIC;
            let ascent = (up * value(link, "size") + em / 2) / em;
            assert_eq!(value(font, "ascent"), ascent + value(link, "shift"), "{font} {link}");
        }
    }
}
