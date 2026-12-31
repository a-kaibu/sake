//! ファイルを読む CryptQueryObject の性質。

use proptest::prelude::*;
use sake_host::HostPath;
use sake_ordered::BTreeMap;
use sake_winapi::args::Flags;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::Word;
use sake_winfiles::directories::Directories;
use sake_winfiles::directories::sole::SoleDirectories;
use sake_winfiles::whole::{ReadWhole, Unread};

use super::{Inquirer, QueryObject, Waiting};
use crate::fixture;
use crate::query::EMBEDDED_CONTENT;
use crate::store::{Crypt32Case, Opening, Store};

const NAME: u32 = 0x100;
const OUTPUTS: [u32; 6] = [0x200, 0x210, 0x220, 0x230, 0x240, 0x250];
const BEFORE: u32 = 0xCCCC_CCCC;

struct World {
    memory: BTreeMap<u32, u8>,
    store: Store,
}

impl Inquirer for &mut World {
    fn names(&mut self) -> Box<dyn Directories + '_> {
        Box::new(SoleDirectories::new(&mut self.memory))
    }

    fn store(&mut self) -> &mut Store {
        &mut self.store
    }
}

impl World {
    fn new() -> World {
        let mut memory: BTreeMap<u32, u8> = (0x100..0x300).map(|at| (at, 0xCC)).collect();
        let name: Vec<u8> = "a.exe\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
        Guest::sole(&mut memory).write(Va::new(NAME), &name).unwrap();
        World { memory, store: Store::default() }
    }

    fn start(&mut self, (kind, contents, formats, flags): (u32, u32, u32, u32), [encoding, content, format, store, message, context]: [Va; 6], word: Word) -> Result<Step<ReadWhole, Waiting>, Halt> {
        let handle = |at| HandleOut::field(word, at);
        QueryObject::start(Box::new(self), (Flags(kind), Va::new(NAME), Flags(contents), Flags(formats), Flags(flags), encoding, content, format, handle(store), handle(message), handle(context)))
    }

    /// 出力 `outputs` (NULL もある) で、ファイルの中身 `read` に求めた種類 `contents` を聞く。
    fn ask(&mut self, contents: u32, outputs: [Va; 6], word: Word, read: Result<Vec<u8>, Unread>) -> Result<Answer, Halt> {
        let Ok(Step::Ask(ask, next)) = self.start((1, contents, 2, 0), outputs, word) else { panic!("読まない") };
        assert_eq!(ask.path, HostPath::new(vec!["a.exe".into()]));
        match QueryObject::resume(Box::new(self), next, read)? {
            Step::Done(answer) => Ok(answer),
            Step::Ask(..) => panic!("二度読む"),
        }
    }

    fn outputs(&mut self) -> [u32; 6] {
        OUTPUTS.map(|at| {
            let [value] = Guest::sole(&mut self.memory).words::<1>(Va::new(at)).unwrap();
            value
        })
    }
}

#[test]
fn a_file_that_cannot_be_read_tells_why() {
    let missing = Ok(Answer::fail(WinError::CRYPT_NO_MATCH, 0));
    let refused = Err(Halt::Refused(Crypt32Case::UnopenableFile.into()));
    for (why, expected, outputs) in [
        (Unread::Missing, &missing, 0),
        (Unread::Empty, &missing, 0),
        (Unread::NoDirectory, &refused, BEFORE),
        (Unread::Unopenable, &refused, BEFORE),
        (Unread::Shared, &refused, BEFORE),
        (Unread::TooLarge, &refused, BEFORE),
        (Unread::NoResources, &refused, BEFORE),
        (Unread::Changed, &refused, BEFORE),
    ] {
        let mut world = World::new();
        assert_eq!(&world.ask(EMBEDDED_CONTENT, OUTPUTS.map(Va::new), Word::Narrow, Err(why)), expected);
        assert_eq!(world.outputs(), [outputs; 6]);
    }
}

proptest! {
    /// 署名のあるファイルは、NULL でない出力だけを書き、NULL でないハンドルだけを開く。
    #[test]
    fn only_wanted_outputs_are_opened_and_written(wanted in any::<[bool; 6]>(), wide in any::<bool>()) {
        let mut world = World::new();
        let mut outputs = OUTPUTS.map(Va::new);
        for (output, wanted) in outputs.iter_mut().zip(wanted) {
            if !wanted {
                *output = Va::new(0);
            }
        }
        let word = if wide { Word::Wide } else { Word::Narrow };
        prop_assert_eq!(world.ask(EMBEDDED_CONTENT, outputs, word, Ok(fixture::bytes("SIGNED"))), Ok(Answer::fail(WinError::SUCCESS, 1)));
        // 模型: 同じ順に開いた入れ物とメッセージのハンドル。
        let mut model = Store::default();
        let mut open = |wanted, what| if wanted { model.open(what, &[]).unwrap() } else { BEFORE };
        let handles = [open(wanted[3], Opening::Store), open(wanted[4], Opening::Message)];
        let mut expected = [0x0001_0001, 10, 1, handles[0], handles[1], 0];
        for (value, wanted) in expected.iter_mut().zip(wanted) {
            if !wanted {
                *value = BEFORE;
            }
        }
        prop_assert_eq!(world.outputs(), expected);
    }

    /// ファイルでない対象と指定のあるものは止まり、二進を求めない形は読まずに見つからない。
    #[test]
    fn what_is_asked_is_checked_before_the_file_is_read(kind in 0_u32..4, formats in 0_u32..8, flags in 0_u32..2) {
        let mut world = World::new();
        let answer = world.start((kind, EMBEDDED_CONTENT, formats, flags), OUTPUTS.map(Va::new), Word::Narrow);
        if kind != 1 || flags != 0 {
            prop_assert!(matches!(answer, Err(halt) if halt == Halt::Refused(Crypt32Case::UnreadObject.into())));
        } else if formats & 2 == 0 {
            prop_assert!(matches!(answer, Ok(Step::Done(answer)) if answer == Answer::fail(WinError::CRYPT_NO_MATCH, 0)));
        } else {
            prop_assert!(matches!(answer, Ok(Step::Ask(..))));
        }
    }
}
