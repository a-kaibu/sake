use proptest::prelude::{any, prop_assert, prop_assert_eq, proptest};
use sake_winapi::args::{ComObject, Number, ValueType};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Contexts, annotation_begin, annotation_end, annotation_mark, annotation_status, context_word, get_type, ia_get_primitive_topology, ia_set_primitive_topology, mark_with_number};
use crate::object::testing::{OUT, ROOM, THIS, contexts, memory, words};

proptest! {
    /// 頂点のつなぎ方は、決めた語がそのまま返る。
    #[test]
    fn the_topology_reads_back(topology in any::<u32>()) {
        let (mut objects, ..) = contexts(Some(0));
        let mut discarded = None;
        let mut memory = memory(0);
        let set = ia_set_primitive_topology(Contexts { objects: &mut objects, discarded: &mut discarded, guest: Guest::sole(&mut memory) }, (ComObject(ROOM), ValueType(topology)));
        prop_assert_eq!(set, Ok(Answer::new(0)));
        let got = ia_get_primitive_topology(Contexts { objects: &mut objects, discarded: &mut discarded, guest: Guest::sole(&mut memory) }, (ComObject(ROOM), Va::new(OUT)));
        prop_assert_eq!(got, Ok(Answer::new(0)));
        prop_assert_eq!(words(&memory), vec![topology]);
    }

    /// 文脈だけを尋ねる方法は、直ちの文脈が 0 を返し、文脈でない面を扱わない。
    #[test]
    fn a_context_answers_about_itself(number in any::<u32>()) {
        let (mut objects, ..) = contexts(Some(0));
        let mut discarded = None;
        let mut memory = memory(0);
        macro_rules! view {
            () => {
                Contexts { objects: &mut objects, discarded: &mut discarded, guest: Guest::sole(&mut memory) }
            };
        }
        prop_assert_eq!(get_type(view!(), (ComObject(ROOM),)), Ok(Answer::new(0)));
        prop_assert_eq!(context_word(view!(), (ComObject(ROOM),)), Ok(Answer::new(0)));
        prop_assert_eq!(mark_with_number(view!(), (ComObject(ROOM), Va::new(0), Number(number))), Ok(Answer::new(0)));
        prop_assert!(get_type(view!(), (ComObject(THIS),)).is_err());
        prop_assert_eq!(annotation_end(view!(), (ComObject(THIS),)), Ok(Answer::new(u32::MAX)));
        prop_assert_eq!(annotation_begin(view!(), (ComObject(THIS), Va::new(0))), Ok(Answer::new(u32::MAX)));
        prop_assert_eq!(annotation_mark(view!(), (ComObject(THIS), Va::new(0))), Ok(Answer::new(0)));
        prop_assert_eq!(annotation_status(view!(), (ComObject(THIS),)), Ok(Answer::new(0)));
        let unknown: Result<Answer, Halt> = annotation_status(view!(), (ComObject(1),));
        prop_assert!(unknown.is_err());
    }
}
