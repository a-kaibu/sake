use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::files::names::{NameKind, NamePage};
use sake_winapi::alloc::SoleHeap;

use super::*;
use crate::search::{sym_cleanup, sym_initialize};
use sake_winapi::guest::Va;

/// 0x1000 から 0x1FFF に一つだけ像がある。
#[derive(Default)]
struct Fake {
    sessions: Sessions,
    heap: SoleHeap,
}

impl Debugging for &mut Fake {
    fn sessions(&mut self) -> &mut Sessions {
        &mut self.sessions
    }

    fn base_at(&mut self, at: u32) -> Option<u32> {
        (0x1000..0x2000).contains(&at).then_some(0x1000)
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
        Ok(None)
    }

    fn module_path(&mut self, _base: u32) -> Option<Vec<u8>> {
        None
    }

    fn file_exists(&mut self, _path: &[u8]) -> Result<bool, Halt> {
        Ok(false)
    }
}

/// 操作。
#[derive(Clone, Copy, Debug)]
enum Step {
    Init(u32),
    Cleanup,
    Set(u32),
    Base(u64),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        (0..2_u32).prop_map(Step::Init),
        Just(Step::Cleanup),
        any::<u32>().prop_map(Step::Set),
        prop_oneof![0x800..0x2800_u64, Just(0x1_0000_1000)].prop_map(Step::Base),
    ]
}

proptest! {
    /// 始めと終わり・options・番地の答えは、開いているかと最後の options を覚えるだけの模型と同じ。
    #[test]
    fn the_sessions_follow_a_set_model(steps in prop::collection::vec(step(), 0..20)) {
        let mut state = Fake::default();
        let me = Handle(CURRENT_PROCESS);
        let (mut open, mut options): (Option<bool>, u32) = (None, FIRST_OPTIONS);
        for step in steps {
            match step {
                Step::Init(invade) => {
                    let answer = sym_initialize(&mut state, (me, Va::new(0), Flags(invade))).unwrap();
                    let first = if invade == 0 { WinError::ENVVAR_NOT_FOUND } else { WinError::SUCCESS };
                    prop_assert_eq!((answer.value, answer.error), if open.is_none() { (1, Some(first)) } else { (0, Some(WinError::INVALID_PARAMETER)) });
                    open.get_or_insert(invade != 0);
                }
                Step::Cleanup => {
                    let answer = sym_cleanup(&mut state, (me,)).unwrap();
                    prop_assert_eq!(answer.value, u32::from(open.take().is_some()));
                }
                Step::Set(value) => {
                    prop_assert_eq!(sym_set_options(&mut state, (Flags(value),)).unwrap().value, value);
                    options = value;
                }
                Step::Base(address) => {
                    let answer = sym_get_module_base(&mut state, (me, LargeInteger(address))).unwrap();
                    let inside = (0x1000..0x2000).contains(&address) && open == Some(true);
                    prop_assert_eq!(answer.value, if inside { 0x1000 } else { 0 });
                }
            }
            prop_assert_eq!(sym_get_options(&mut state, ()).unwrap().value, options);
        }
    }

    /// 他のプロセスのハンドルは断る。
    #[test]
    fn other_processes_are_refused(process in 0..0xFFFF_FFF0_u32) {
        let mut state = Fake::default();
        let refused = sym_cleanup(&mut state, (Handle(process),)).is_err();
        prop_assert!(refused);
    }
}
