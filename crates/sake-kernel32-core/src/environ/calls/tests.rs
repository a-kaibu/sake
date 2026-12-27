use kome::ProcessId;
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::DataLength;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Variables, expand_environment_strings_a, expand_environment_strings_w, get_environment_variable_a, get_environment_variable_w, set_environment_variable_a, set_environment_variable_w};
use crate::codepage::CodePage;
use crate::environ::Environment;

const NAME: Va = Va::new(0x1000);
const VALUE: Va = Va::new(0x1100);
const OUT: Va = Va::new(0x1200);

struct World {
    memory: BTreeMap<u32, u8>,
    environment: Environment,
    process: ProcessId,
}

impl World {
    fn new() -> Self {
        let (_, process) = crate::testing::process();
        Self { memory: (0x1000..0x1400).map(|at| (at, 0xff)).collect(), environment: Environment::default(), process }
    }

    fn put(&mut self, at: Va, bytes: &[u8]) {
        for (byte, addr) in bytes.iter().chain([&0, &0]).zip(at.get()..) {
            self.memory.insert(addr, *byte);
        }
    }

    fn put_wide(&mut self, at: Va, text: &str) {
        let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        self.put(at, &bytes);
    }

    fn got(&self, len: usize) -> Vec<u8> {
        self.memory.range(OUT.get()..).take(len).map(|(_, byte)| *byte).collect()
    }

    fn call(&mut self, run: impl FnOnce(Variables<'_>) -> Result<Answer, Halt>) -> Result<Answer, Halt> {
        run(Variables { environment: &mut self.environment, code_page: CodePage::Western, guest: Guest::new(&mut self.memory, self.process) })
    }
}

proptest! {
    #[test]
    fn a_variable_comes_back_as_set(name in "[A-C]{1,3}", value in "[x-z]{0,4}", size in 0u32..8) {
        let mut world = World::new();
        world.put(NAME, name.as_bytes());
        world.put(VALUE, value.as_bytes());
        let missing = world.call(|state| get_environment_variable_a(state, (NAME, OUT, DataLength(size))));
        prop_assert_eq!(missing, Ok(Answer::fail(WinError::ENVVAR_NOT_FOUND, 0)));
        prop_assert_eq!(world.call(|state| set_environment_variable_a(state, (NAME, VALUE))), Ok(Answer::new(1)));
        let got = world.call(|state| get_environment_variable_a(state, (NAME, OUT, DataLength(size))));
        let len = u32::try_from(value.len()).unwrap();
        if len < size {
            prop_assert_eq!(got, Ok(Answer::new(len)));
            prop_assert_eq!(world.got(value.len().saturating_add(1)), [value.as_bytes(), &[0]].concat());
        } else {
            prop_assert_eq!(got, Ok(Answer::new(len.saturating_add(1))));
            prop_assert_eq!(world.got(1), vec![0xff]);
        }
        prop_assert_eq!(world.call(|state| set_environment_variable_a(state, (NAME, Va::new(0)))), Ok(Answer::new(1)));
        prop_assert!(world.call(|state| get_environment_variable_a(state, (NAME, OUT, DataLength(size)))).unwrap().error.is_some());
    }

    #[test]
    fn a_wide_variable_comes_back_as_set(name in "[A-C]{1,3}", value in "[x-z]{0,4}", size in 0u32..8) {
        let mut world = World::new();
        world.put_wide(NAME, &name);
        world.put_wide(VALUE, &value);
        prop_assert_eq!(world.call(|state| set_environment_variable_w(state, (NAME, VALUE))), Ok(Answer::new(1)));
        let got = world.call(|state| get_environment_variable_w(state, (NAME, OUT, DataLength(size))));
        let whole = u32::try_from(value.len()).unwrap().saturating_add(1);
        if whole <= size {
            prop_assert_eq!(got, Ok(Answer::new(whole.saturating_sub(1))));
        } else {
            prop_assert_eq!(got, Ok(Answer::new(whole)));
            prop_assert_eq!(world.got(2), if size == 0 { vec![0xff, 0xff] } else { vec![0, 0] });
        }
    }

    #[test]
    fn a_string_expands_into_a_large_enough_buffer(value in "[x-z]{0,4}", size in 1u32..12) {
        let mut world = World::new();
        world.put(NAME, b"A");
        world.put(VALUE, value.as_bytes());
        world.call(|state| set_environment_variable_a(state, (NAME, VALUE))).unwrap();
        world.put(NAME, b"<%a%>");
        let got = world.call(|state| expand_environment_strings_a(state, (NAME, OUT, DataLength(size))));
        let bytes = u32::try_from(value.len()).unwrap().saturating_add(3);
        if size > bytes {
            prop_assert_eq!(got, Ok(Answer::new(bytes)));
            prop_assert_eq!(world.got(value.len().saturating_add(3)), format!("<{value}>\0").into_bytes());
        } else if size == bytes {
            prop_assert_eq!(got, Ok(Answer::new(bytes.saturating_add(1))));
        }
        prop_assert!(world.call(|state| expand_environment_strings_a(state, (NAME, Va::new(0), DataLength(size)))).is_err());
    }

    #[test]
    fn a_wide_string_expands_whole_values(value in "[x-z]{1,4}", size in 0u32..12) {
        let mut world = World::new();
        world.put_wide(NAME, "A");
        world.put_wide(VALUE, &value);
        world.call(|state| set_environment_variable_w(state, (NAME, VALUE))).unwrap();
        world.put_wide(NAME, "<%A%");
        let got = world.call(|state| expand_environment_strings_w(state, (NAME, OUT, DataLength(size))));
        let needed = u32::try_from(value.len()).unwrap().saturating_add(2);
        prop_assert_eq!(got, Ok(Answer::new(needed)));
        if size >= needed {
            let whole: Vec<u8> = format!("<{value}\0").encode_utf16().flat_map(u16::to_le_bytes).collect();
            prop_assert_eq!(world.got(whole.len()), whole);
        } else if size >= 2 {
            prop_assert_eq!(world.got(4), vec![b'<', 0, 0, 0]);
        }
    }
}
