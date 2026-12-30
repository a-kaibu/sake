use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::{CLSID_WEB_BROWSER, CO_E_CLASSSTRING, Classes, clsid_from_prog_id, clsid_from_string};

const TEXT: u32 = 0x100;
const OUT: u32 = 0x300;

/// 引く文字列。
#[derive(Clone, Copy, Debug)]
enum Text {
    Empty,
    Braced,
    Known,
    Unknown,
}

impl Text {
    const fn chars(self) -> &'static str {
        match self {
            Self::Empty => "",
            Self::Braced => "{nonsense}",
            Self::Known => "sHeLl.explorer.2",
            Self::Unknown => "No.Such",
        }
    }
}

fn text() -> impl Strategy<Value = Text> {
    prop_oneof![Just(Text::Empty), Just(Text::Braced), Just(Text::Known), Just(Text::Unknown)]
}

#[derive(Default)]
struct Seen {
    opened: bool,
    found: bool,
    missed: bool,
}

fn memory(text: Text) -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (TEXT..0x400).map(|at| (at, 0)).collect();
    for (at, byte) in (TEXT..).zip(text.chars().encode_utf16().flat_map(u16::to_le_bytes)) {
        memory.insert(at, byte);
    }
    memory
}

proptest! {
    /// ProgID の最後のエラーは、引き方ごとにプロセスで最初の一度だけ違う。
    #[test]
    fn last_errors_follow_what_was_asked_before(calls in prop::collection::vec((any::<bool>(), text()), 0..12)) {
        let mut seen = Seen::default();
        let mut model = Seen::default();
        for (from_string, text) in calls {
            let mut memory = memory(text);
            let classes = Classes { guest: Guest::sole(&mut memory), opened: &mut seen.opened, found: &mut seen.found, missed: &mut seen.missed };
            let at = (Va::new(TEXT), Va::new(OUT));
            let answer = if from_string { clsid_from_string(classes, at) } else { clsid_from_prog_id(classes, at) };
            if matches!(text, Text::Unknown) {
                prop_assert!(matches!(answer, Err(Halt::Refused(_))));
                continue;
            }
            let answer = answer.unwrap();
            let value = match text {
                Text::Empty | Text::Braced => CO_E_CLASSSTRING,
                Text::Known | Text::Unknown => 0,
            };
            prop_assert_eq!(answer.value, value);
            let error = match (from_string, text) {
                (true, Text::Known) if !core::mem::replace(&mut model.opened, true) => Some(WinError::NO_TOKEN),
                (true, _) | (false, Text::Empty) => None,
                (false, _) => {
                    let flag = if value == 0 { &mut model.found } else { &mut model.missed };
                    Some(if core::mem::replace(flag, true) { WinError::SXS_KEY_NOT_FOUND } else { WinError::SUCCESS })
                }
            };
            prop_assert_eq!(answer.error, error);
            if matches!(text, Text::Known) {
                prop_assert_eq!(Guest::sole(&mut memory).read::<16>(Va::new(OUT)).unwrap(), CLSID_WEB_BROWSER);
            }
        }
    }
}
