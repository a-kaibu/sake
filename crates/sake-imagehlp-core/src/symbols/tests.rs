use proptest::prelude::*;

use super::*;

/// 0x1000 から 0x1FFF に一つだけ像がある。
struct One;

impl Images for One {
    fn base_at(&self, at: u32) -> Option<u32> {
        (0x1000..0x2000).contains(&at).then_some(0x1000)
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
        let mut sessions = Sessions::default();
        let me = Handle(CURRENT_PROCESS);
        let (mut open, mut options): (Option<bool>, u32) = (None, FIRST_OPTIONS);
        for step in steps {
            let state = Symbols { sessions: &mut sessions, images: One };
            match step {
                Step::Init(invade) => {
                    let answer = sym_initialize(state, (me, Va::new(0), Flags(invade))).unwrap();
                    prop_assert_eq!((answer.value, answer.error), if open.is_none() { (1, Some(WinError::SUCCESS)) } else { (0, Some(WinError::INVALID_PARAMETER)) });
                    open.get_or_insert(invade != 0);
                }
                Step::Cleanup => {
                    let answer = sym_cleanup(state, (me,)).unwrap();
                    prop_assert_eq!(answer.value, u32::from(open.take().is_some()));
                }
                Step::Set(value) => {
                    prop_assert_eq!(sym_set_options(state, (Flags(value),)).unwrap().value, value);
                    options = value;
                }
                Step::Base(address) => {
                    let answer = sym_get_module_base(state, (me, LargeInteger(address))).unwrap();
                    let inside = (0x1000..0x2000).contains(&address) && open == Some(true);
                    prop_assert_eq!(answer.value, if inside { 0x1000 } else { 0 });
                }
            }
            prop_assert_eq!(sym_get_options(Symbols { sessions: &mut sessions, images: One }, ()).unwrap().value, options);
        }
    }

    /// 他のプロセスのハンドルは断る。
    #[test]
    fn other_processes_are_refused(process in 0..0xFFFF_FFF0_u32) {
        let mut sessions = Sessions::default();
        let refused = sym_cleanup(Symbols { sessions: &mut sessions, images: One }, (Handle(process),)).is_err();
        prop_assert!(refused);
    }
}
