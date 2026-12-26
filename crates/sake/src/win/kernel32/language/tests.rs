use sake_kernel32_core::codepage::Encoded;
use sake_kernel32_core::language::japanese;

use super::ansi;
use crate::run::CodePage;

/// 日本語の言語パックを入れた CI の Windows (windows-2025) が返した、名前のある言語 ID ごとの名前と、その CP932 のバイト
/// (`WideCharToMultiByte`)。
const MEASURED: &str = include_str!("japanese.measured");

#[test]
fn every_japanese_name_and_its_bytes_match_windows() {
    let mut rows = 0_u32;
    for line in MEASURED.lines() {
        let mut fields = line.split('\t');
        let id = u16::from_str_radix(fields.next().unwrap(), 16).unwrap();
        let name = fields.next().unwrap();
        let bytes = fields.next().unwrap();
        assert_eq!(japanese(id), name, "{id:04x}");
        let units: Vec<u16> = name.encode_utf16().collect();
        let encoded: String = ansi(CodePage::Japanese, &units)
            .into_iter()
            .map(|one| match one {
                Encoded::One(byte) => format!("{byte:02x}"),
                Encoded::Two(lead, trail) => format!("{lead:02x}{trail:02x}"),
                Encoded::Default => String::from("3f"),
            })
            .collect();
        assert_eq!(encoded, bytes, "{id:04x}");
        rows = rows.saturating_add(1);
    }
    assert_eq!(rows, 937);
}
