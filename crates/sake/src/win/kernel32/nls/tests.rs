use super::installed::{ALTERNATE_SORTS, INSTALLED};
use super::installed_value;
use crate::run::CodePage;

/// Windows 実機の出力 (guest/locales.golden) の `enum.installed` の各行は、表の地域の 7 つの種類を 1252 のバイトで
/// 書いたもの (印字できないバイトは \xHH)。
fn golden_line(lcid: u32) -> String {
    let mut line = format!(" {lcid:08x} =");
    for (at, kind) in [0x0001, 0x0003, 0x0007, 0x000B, 0x1004, 0x1001, 0x1002].into_iter().enumerate() {
        if at > 0 {
            line.push('|');
        }
        let Some(region) = INSTALLED.iter().find(|region| region.lcid == lcid) else { return line };
        let Ok(bytes) = installed_value(region, kind, CodePage::Western) else { return line };
        for byte in bytes.iter().take(bytes.len().saturating_sub(1)) {
            match byte {
                0x20..=0x7E if *byte != b'\\' => line.push(char::from(*byte)),
                _ => line.push_str(&format!("\\x{byte:02x}")),
            }
        }
    }
    line
}

#[test]
fn the_table_matches_the_golden() {
    let golden = include_str!("../../../../../../guest/locales.golden");
    let rows: Vec<&str> = golden.lines().filter(|line| line.starts_with(' ')).map(|line| line.trim_end_matches('\r')).collect();
    let expected: Vec<String> = INSTALLED.iter().map(|region| golden_line(region.lcid)).collect();
    assert_eq!(rows, expected);
    let alternate = golden.lines().find(|line| line.starts_with("enum.alternate:")).map(|line| line.trim_end_matches('\r'));
    let listed: Vec<String> = ALTERNATE_SORTS.iter().map(|lcid| format!("{lcid:08x}")).collect();
    assert_eq!(alternate, Some(format!("enum.alternate: {}", listed.join(" "))).as_deref());
}

/// 測った全ての種類と、表に無い種類で、日本語の設定の地域の値の性質が成り立つ (Kani の
/// `kernel32_japanese_screen_names` と同じ性質)。
#[test]
fn japanese_screen_names_come_first() {
    for kind in (0..=0x0080).chain(0x1000..=0x1020) {
        for japanese in [false, true] {
            super::japanese_screen_holds(kind, japanese);
        }
    }
}
