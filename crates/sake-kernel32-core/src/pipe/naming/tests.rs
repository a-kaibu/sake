//! 名前のパイプを作り開く性質: 偽のハンドル・メモリ・パイプの表で、作った名前は開け、同じ名前の二つ目は前からあると答える。

use proptest::prelude::*;
use sake_winapi::args::{AccessMask, DataLength, Flags, Millis, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{HandleOut, Portable as _, SecurityIn};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::open::{PipeOpen, look, open};
use super::*;
use crate::codepage::CodePage;
use crate::handles::Object;
use crate::pipe::calls::tests::Desk;

pub(super) const NAME: u32 = 0x2000;
pub(super) const WIDE: u32 = 0x3000;
const OUTS: u32 = 0x4000;
const BOTH: u32 = 0xC000_0000;
const DUPLEX: u32 = 3;

impl Naming<u8> for Desk {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.text)
    }

    fn name_page(&self) -> NamePage {
        NamePage::ansi(CodePage::default())
    }

    fn decoded(&self, bytes: &[u8]) -> Result<Vec<u16>, Halt> {
        Ok(bytes.iter().copied().map(u16::from).collect())
    }

    fn key(&self, parts: &Parts) -> u8 {
        parts.first().and_then(|part| part.first()).map_or(0, |unit| unit.to_le_bytes()[0])
    }

    fn lamp(&mut self, overlapped: bool) -> Result<Lamp, Halt> {
        Ok(self.flow.lamp(overlapped))
    }

    fn own_pid(&self) -> u32 {
        1
    }

    fn hand(&mut self, end: EndKey, _: bool) -> Result<Handle, Halt> {
        let handle = u32::try_from(self.handles.len()).unwrap().saturating_mul(4).saturating_add(0x100);
        self.handles.insert(handle, Object::Pipe(end));
        Ok(Handle(handle))
    }
}

/// `text` を両方の形で置いた机。
pub(super) fn desk(text: &str) -> Desk {
    let (mut desk, ..) = Desk::new(Word::Narrow);
    let bytes: Vec<u8> = text.bytes().chain([0]).collect();
    let wide: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    desk.text.put(NAME, &bytes);
    desk.text.put(WIDE, &wide);
    desk
}

pub(super) fn created(at: u32) -> NewPipe {
    (Va::new(at), Flags(DUPLEX), Flags(0), Number(255), DataLength(16), DataLength(16), Millis(0), SecurityIn::narrow(Va::new(0)))
}

pub(super) fn asked(at: u32, how: u32) -> PipeOpen {
    PipeOpen { name: Va::new(at), access: AccessMask(BOTH), inherit: false, how: Number(how), flags: Flags(0) }
}

proptest! {
    #[test]
    fn a_name_is_read_in_both_forms(letter in b'a'..=b'z') {
        let name = format!(r"\\.\pipe\{}", char::from(letter));
        let mut desk = desk(&name);
        prop_assert_eq!(read_units(&mut desk, Va::new(NAME), Encoding::Ansi), read_units(&mut desk, Va::new(WIDE), Encoding::Wide));
        let first = create_named_pipe_a(&mut desk, created(NAME)).unwrap();
        prop_assert_eq!(first.error, Some(WinError::SUCCESS));
        let second = create_named_pipe_w(&mut desk, created(WIDE)).unwrap();
        prop_assert_eq!(second.error, Some(WinError::ALREADY_EXISTS));
        prop_assert!(second.value != first.value);
    }

    #[test]
    fn a_pipe_name_opens_a_waiting_server(letter in b'a'..=b'z', how in 3u32..5) {
        let name = format!(r"\\.\pipe\{}", char::from(letter));
        let mut desk = desk(&name);
        create_named_pipe_a(&mut desk, created(NAME)).unwrap();
        let opened = open(&mut desk, Encoding::Ansi, asked(NAME, how)).unwrap().unwrap();
        prop_assert!(opened.value != INVALID_HANDLE_VALUE);
        let again = open(&mut desk, Encoding::Ansi, asked(NAME, how)).unwrap().unwrap();
        prop_assert_eq!(again.value, INVALID_HANDLE_VALUE);
        prop_assert!(look(&mut desk, Va::new(WIDE), Encoding::Wide).unwrap().unwrap().is_err());
    }

    #[test]
    fn a_name_that_is_no_pipe_is_left_to_files(name in "[a-z]{1,8}") {
        let mut desk = desk(&name);
        prop_assert_eq!(open(&mut desk, Encoding::Ansi, asked(NAME, 3)), Ok(None));
        prop_assert_eq!(look(&mut desk, Va::new(NAME), Encoding::Ansi), Ok(None));
    }

    #[test]
    fn a_nameless_pipe_hands_out_two_ends(size in 0u32..100_000) {
        let mut desk = desk("");
        let read_at = HandleOut::from_slot(u64::from(OUTS), Word::Narrow).unwrap();
        let write_at = HandleOut::from_slot(u64::from(OUTS + 4), Word::Narrow).unwrap();
        let before = desk.handles.len();
        prop_assert_eq!(create_pipe(&mut desk, (read_at, write_at, SecurityIn::narrow(Va::new(0)), DataLength(size))), Ok(Answer::new(TRUE)));
        prop_assert_eq!(desk.handles.len(), before.wrapping_add(2));
    }
}
