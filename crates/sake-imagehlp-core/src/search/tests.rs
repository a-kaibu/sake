use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::files::names::{NameKind, NamePage};
use sake_winapi::alloc::{Blocks, SoleHeap};
use sake_winapi::word::Word;

use super::*;
use crate::symbols::Sessions;

const ME: Handle = Handle(0xFFFF_FFFF);
/// 道を置く番地と、読み出す番地。
const IN: u32 = 0x100;
const OUT: u32 = 0x400;

#[derive(Default)]
struct Fake {
    sessions: Sessions,
    heap: SoleHeap,
    /// `_NT_SYMBOL_PATH`。
    variable: Option<Vec<u8>>,
}

impl Debugging for &mut Fake {
    fn sessions(&mut self) -> &mut Sessions {
        &mut self.sessions
    }

    fn base_at(&mut self, _at: u32) -> Option<u32> {
        None
    }

    fn memory(&mut self) -> &mut dyn Blocks {
        &mut self.heap
    }

    fn word(&mut self) -> Word {
        Word::Narrow
    }

    fn symbol_file(&mut self, _base: u32, _pdb: &[u8], _search: &[u8]) -> Result<bool, Halt> {
        Ok(false)
    }

    fn names(&mut self) -> NamePage {
        NamePage { region: CodePage::Western, kind: NameKind::default() }
    }

    fn environment(&mut self, _name: &[u8]) -> Result<Option<Vec<u8>>, Halt> {
        Ok(self.variable.clone())
    }

    fn module_path(&mut self, _base: u32) -> Option<Vec<u8>> {
        None
    }

    fn file_exists(&mut self, _path: &[u8]) -> Result<bool, Halt> {
        Ok(false)
    }
}

/// 道を置く。
fn put(fake: &mut Fake, path: &str) {
    let mut bytes = path.as_bytes().to_vec();
    bytes.push(0);
    fake.heap.guest().write(Va::new(IN), &bytes).unwrap();
}

/// 二度目の始めと終わりの操作。
#[derive(Clone, Copy, Debug)]
enum Step {
    Init(Encoding),
    Cleanup,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![Just(Step::Init(Encoding::Ansi)), Just(Step::Init(Encoding::Wide)), Just(Step::Cleanup)]
}

proptest! {
    /// 始めと終わりは、数と W 版が混じったかだけを覚える模型と同じ。
    #[test]
    fn the_references_follow_a_model(steps in prop::collection::vec(step(), 0..12)) {
        let mut fake = Fake::default();
        let (mut count, mut wide) = (0_u32, false);
        for step in steps {
            match step {
                Step::Init(chars) => {
                    let args = (ME, Va::new(0), Flags(0));
                    let answer = match chars {
                        Encoding::Ansi => sym_initialize(&mut fake, args),
                        Encoding::Wide => sym_initialize_w(&mut fake, args),
                    }.unwrap();
                    let (expected, error) = if count == 0 {
                        (1, WinError::ENVVAR_NOT_FOUND)
                    } else if chars == Encoding::Ansi && !wide {
                        (0, WinError::INVALID_PARAMETER)
                    } else {
                        (1, WinError::INVALID_HANDLE)
                    };
                    prop_assert_eq!((answer.value, answer.error), (expected, Some(error)));
                    if expected == 1 {
                        count = count.wrapping_add(1);
                        wide |= chars == Encoding::Wide;
                    }
                }
                Step::Cleanup => {
                    let answer = sym_cleanup(&mut fake, (ME,)).unwrap();
                    prop_assert_eq!(answer.value, u32::from(count > 0));
                    count = count.saturating_sub(1);
                    wide &= count > 0;
                }
            }
        }
    }

    /// 道は長さより短ければそのまま、そうでなければ空で読める。始めの道は `.` と変数の道。
    #[test]
    fn the_path_fits_or_is_emptied(path in "[a-z;\\\\:]{0,20}", length in 1_u32..30, variable in prop::option::of("[a-z]{1,8}")) {
        let mut fake = Fake { variable: variable.clone().map(String::into_bytes), ..Fake::default() };
        sym_initialize(&mut fake, (ME, Va::new(0), Flags(0))).unwrap();
        let first = variable.map_or_else(|| ".".to_owned(), |value| format!(".;{value}"));
        for expected in [first.as_str(), path.as_str()] {
            let read = |fake: &mut Fake, wide: bool| {
                let args = (ME, Va::new(OUT), Flags(length));
                let answer = if wide { sym_get_search_path_w(&mut *fake, args) } else { sym_get_search_path(&mut *fake, args) }.unwrap();
                assert_eq!(answer.value, 1);
                let mut guest = fake.heap.guest();
                if wide {
                    String::from_utf8(sake_text::Wtf8::from_units(&guest.wide_string(Va::new(OUT), 64).unwrap().unwrap()).as_bytes().to_vec()).unwrap()
                } else {
                    String::from_utf8(guest.c_string(Va::new(OUT), 64).unwrap().unwrap()).unwrap()
                }
            };
            let fits = expected.len() < sake_num::host_len(length);
            let shown = if fits { expected } else { "" };
            prop_assert_eq!(read(&mut fake, false), shown);
            prop_assert_eq!(read(&mut fake, true), shown);
            put(&mut fake, &path);
            prop_assert_eq!(sym_set_search_path(&mut fake, (ME, Va::new(IN))).unwrap().value, 1);
        }
        let wide: Vec<u8> = path.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        fake.heap.guest().write(Va::new(IN), &wide).unwrap();
        prop_assert_eq!(sym_set_search_path_w(&mut fake, (ME, Va::new(IN))).unwrap().error, Some(WinError::SUCCESS));
        sym_cleanup(&mut fake, (ME,)).unwrap();
        prop_assert_eq!(sym_set_search_path(&mut fake, (ME, Va::new(IN))).unwrap().value, 0);
    }
}
