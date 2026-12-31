//! WinVerifyTrust の性質。

use proptest::prelude::*;
use sake_host::HostPath;
use sake_ordered::BTreeSet;
use sake_winapi::alloc::{Blocks, SoleHeap};
use sake_winapi::args::Hwnd;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::Word;
use sake_winfiles::directories::Directories;
use sake_winfiles::directories::sole::SoleDirectories;
use sake_winfiles::whole::{ReadWhole, Unread, Writers};

use super::{GENERIC_VERIFY_V2, Loaded, Verifier, Waiting, WinVerifyTrust, WintrustCase};
use crate::fixture;

const ACTION: u32 = 0x7000;
const DATA: u32 = 0x7100;
const FILE: u32 = 0x7200;
const NAME: u32 = 0x7300;

struct World {
    names: SoleDirectories<SoleHeap>,
    states: BTreeSet<u32>,
    word: Word,
    loaded: Option<Loaded>,
}

/// 構造体の欄。
#[derive(Clone, Copy)]
enum Field {
    Dword(u32),
    Pointer(u32),
}

use Field::{Dword, Pointer};

/// 測った形の WINTRUST_DATA (状態の動作は `action`、ハンドルは `state`)。
fn measured(word: Word, action: u32, state: u32) -> [Field; 12] {
    [
        Dword(super::data_size(word)),
        Pointer(0),
        Pointer(0),
        Dword(2),
        Dword(0),
        Dword(1),
        Pointer(FILE),
        Dword(action),
        Pointer(state),
        Pointer(0),
        Dword(0x1000),
        Dword(0),
    ]
}

impl World {
    fn new(word: Word) -> World {
        let mut world = World { names: SoleDirectories::new(SoleHeap::new()), states: BTreeSet::new(), word, loaded: None };
        world.put(ACTION, &GENERIC_VERIFY_V2.map(Dword));
        world.put(FILE, &[Dword(super::file_size(word)), Pointer(NAME), Pointer(0), Pointer(0)]);
        let name: Vec<u8> = "a.exe\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
        world.names.memory.guest().write(Va::new(NAME), &name).unwrap();
        world
    }

    /// 番地 `at` に、番地の幅で並べた欄 `fields` を書く。
    fn put(&mut self, at: u32, fields: &[Field]) {
        let mut bytes: Vec<u8> = Vec::new();
        for field in fields {
            match (field, self.word) {
                (Dword(value), _) | (Pointer(value), Word::Narrow) => bytes.extend(value.to_le_bytes()),
                (Pointer(value), Word::Wide) => {
                    bytes.resize(bytes.len().next_multiple_of(8), 0);
                    bytes.extend(u64::from(*value).to_le_bytes());
                }
            }
        }
        self.names.memory.guest().write(Va::new(at), &bytes).unwrap();
    }

    fn start(&mut self, fields: &[Field; 12]) -> Result<Step<ReadWhole, Waiting>, Halt> {
        self.put(DATA, fields);
        WinVerifyTrust::<()>::start(self, (Hwnd(0), Va::new(ACTION), Va::new(DATA)))
    }

    /// 測った形で検証を始め、ファイルの中身 `read` で終わりまで進める。
    fn verify(&mut self, action: u32, read: Result<Vec<u8>, Unread>) -> Result<Answer, Halt> {
        let Ok(Step::Ask(ask, next)) = self.start(&measured(self.word, action, 0)) else { panic!("読まない") };
        assert_eq!(ask, ReadWhole { path: HostPath::new(vec!["a.exe".into()]), writers: Writers::Allowed });
        match WinVerifyTrust::<()>::resume(self, next, read)? {
            Step::Done(answer) => Ok(answer),
            Step::Ask(..) => panic!("二度読む"),
        }
    }

    fn state_field(&mut self) -> u32 {
        let at = super::state_at(self.word, DATA).unwrap();
        let [handle] = self.names.memory.guest().words::<1>(Va::new(at)).unwrap();
        handle
    }
}

impl Verifier<()> for World {
    fn blocks(&mut self) -> &mut dyn Blocks {
        &mut self.names.memory
    }

    fn names(&mut self) -> &mut dyn Directories {
        &mut self.names
    }

    fn states(&mut self) -> &mut BTreeSet<u32> {
        &mut self.states
    }

    fn word(&self) -> Word {
        self.word
    }

    fn now(&mut self) -> u64 {
        0
    }

    fn loaded(&mut self, loaded: Loaded) {
        self.loaded = Some(loaded);
    }
}

fn words() -> impl Strategy<Value = Word> {
    prop_oneof![Just(Word::Narrow), Just(Word::Wide)]
}

fn refusal(case: WintrustCase) -> Halt {
    Halt::Refused(case.into())
}

#[test]
fn the_judgement_is_the_answer_and_the_last_error() {
    for (name, error, loaded) in [("SIGNED", WinError::CERT_UNTRUSTEDROOT, Loaded::Signed), ("PLAIN", WinError::TRUST_NOSIGNATURE, Loaded::Unsigned)] {
        let mut world = World::new(Word::Narrow);
        assert_eq!(world.verify(0, Ok(fixture::bytes(name))), Ok(Answer::fail(error, error.number())));
        assert_eq!(world.loaded, Some(loaded));
        assert!(world.states.is_empty());
    }
}

#[test]
fn a_file_that_cannot_be_read_tells_why() {
    for (why, expected) in [
        (Unread::Missing, Ok(WinError::CRYPT_FILE_ERROR)),
        (Unread::Empty, Ok(WinError::TRUST_SUBJECT_FORM_UNKNOWN)),
        (Unread::NoDirectory, Err(refusal(WintrustCase::UnopenableFile))),
        (Unread::Unopenable, Err(refusal(WintrustCase::UnopenableFile))),
        (Unread::Shared, Err(refusal(WintrustCase::UnopenableFile))),
        (Unread::TooLarge, Err(refusal(WintrustCase::UnopenableFile))),
        (Unread::NoResources, Err(refusal(WintrustCase::UnopenableFile))),
        (Unread::Changed, Err(refusal(WintrustCase::UnopenableFile))),
    ] {
        let mut world = World::new(Word::Wide);
        assert_eq!(world.verify(0, Err(why)), expected.map(|error| Answer::fail(error, error.number())));
        assert_eq!(world.loaded, None);
    }
}

proptest! {
    /// 渡した状態のハンドルはどれも別で、閉じるまでヒープのブロックとして残り、一度だけ閉じられる。
    #[test]
    fn a_state_lives_until_it_is_closed(word in words(), steps in proptest::collection::vec(prop_oneof![Just(None), (0_usize..4).prop_map(Some)], 0..24)) {
        let mut world = World::new(word);
        let mut open: Vec<u32> = Vec::new();
        for step in steps {
            let Some(at) = step else {
                world.verify(1, Ok(fixture::bytes("PLAIN"))).unwrap();
                let handle = world.state_field();
                prop_assert!(!open.contains(&handle));
                open.push(handle);
                continue;
            };
            let given = open.get(at).copied();
            let closing = world.start(&measured(word, 2, given.unwrap_or(0x6000)));
            if given.is_some() {
                prop_assert!(matches!(closing, Ok(Step::Done(answer)) if answer == Answer::new(0)));
                prop_assert_eq!(world.state_field(), 0);
                open.remove(at);
            } else {
                prop_assert!(matches!(closing, Err(halt) if halt == refusal(WintrustCase::UnknownState)));
            }
            prop_assert_eq!(world.names.memory.blocks.len(), open.len());
            prop_assert_eq!(world.states.len(), open.len());
        }
    }

    /// 測った形から欄を一つでも変えると、ファイルを読まずに止まる。
    #[test]
    fn a_field_that_was_not_measured_stops(word in words(), at in 0_usize..12, value in 3_u32..0x1000) {
        prop_assume!(!matches!(at, 6 | 8) && value != super::data_size(word));
        let mut world = World::new(word);
        let mut fields = measured(word, 1, 0);
        fields[at] = match fields[at] {
            Dword(_) => Dword(value),
            Pointer(_) => Pointer(value),
        };
        prop_assert!(matches!(world.start(&fields), Err(halt) if halt == refusal(WintrustCase::UnreadData)));
    }
}
