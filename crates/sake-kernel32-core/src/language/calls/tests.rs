use proptest::prelude::*;
use sake_winapi::args::Number;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::{CodePage, Encoded, Languages, ansi, japanese, ver_language_name_a, ver_language_name_w};
use crate::testing::Bytes;

const BASE: u32 = 0x1_0000;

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

#[derive(Default)]
struct State {
    japanese: bool,
    loads: u32,
    memory: Bytes,
}

impl Languages for State {
    fn code_page(&self) -> CodePage {
        if self.japanese { CodePage::Japanese } else { CodePage::Western }
    }

    fn load_names(&mut self) -> Result<(), Halt> {
        self.loads = self.loads.saturating_add(1);
        Ok(())
    }

    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }
}

proptest! {
    #[test]
    fn a_name_is_written_in_either_form(id: u16, size in 0_u32..80, japanese in any::<bool>(), form_is_wide in any::<bool>()) {
        let mut state = State { japanese, ..State::default() };
        let call = if form_is_wide { ver_language_name_w } else { ver_language_name_a };
        let count = call(&mut state, (Number(u32::from(id)), Va::new(BASE), Number(size))).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?.value;
        prop_assert_eq!(state.loads, 1);
        let width = if form_is_wide { 2 } else { 1 };
        prop_assert!(count < size.max(1));
        let written = size > u32::from(form_is_wide);
        let end = BASE.checked_add(count.checked_mul(width).ok_or_else(|| TestCaseError::fail("長さ"))?).ok_or_else(|| TestCaseError::fail("番地"))?;
        prop_assert_eq!(state.memory.byte(end), written.then_some(0));
    }
}
