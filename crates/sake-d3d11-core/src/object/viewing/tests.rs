//! 見え方を作る方法の性質の試験。

use proptest::prelude::*;
use sake_winapi::args::ComObject;

use super::super::testing::{OUT, THIS, a_device, memory, table, words as written};
use super::*;
use crate::describe::buffer;
use crate::resource::BIND_SHADER;
use crate::object::parts::State;
use crate::states::Class;
use sake_winapi::guest::Guest;

proptest! {
    #[test]
    fn a_null_resource_is_declined(desc in any::<u32>()) {
        let objects = table(a_device());
        let mut memory = memory(0);
        let creating = Creating { objects: &objects, guest: Guest::sole(&mut memory) };
        let args = (ComObject(THIS), ComObject(0), Va::new(desc), Va::new(OUT));
        let done = CreateRenderTargetView::start(creating, args);
        let refused = matches!(done, Ok(Step::Done(_)));
        prop_assert!(refused);
        prop_assert_eq!(written(&memory), vec![0]);
    }

    #[test]
    fn a_view_hands_out_what_it_sees(width in 1u32..64) {
        let mut objects = Objects::default();
        let seen = objects.place(Kind::Output, Vec::new(), Vec::new()).expect("資源");
        let bytes = width.checked_mul(16).expect("大きさ");
        let holds = buffer([bytes, 0, BIND_SHADER, 0, MISC_STRUCTURED, 16]).expect("構造の並びのバッファ");
        let made = check(Role::Shader, seen, &holds, None).expect("全体の見え方");
        let id = objects.place(Kind::Child(Child::View(made)), Vec::new(), vec![seen]).expect("見え方");
        objects.show(id, Face::Main, THIS).expect("面");
        let mut memory = memory(0);
        let creating = Creating { objects: &objects, guest: Guest::sole(&mut memory) };
        let asked = GetResource::start(creating, (ComObject(THIS), Va::new(OUT)));
        let handed = matches!(asked, Ok(Step::Ask(Making { which: Which::Known(known), face: Face::Main, then: None }, _)) if known == seen);
        prop_assert!(handed);
        let state = Kind::Child(Child::State(State { class: Class::Blend, device: seen, desc: Vec::new() }));
        let other = table(state);
        let creating = Creating { objects: &other, guest: Guest::sole(&mut memory) };
        let stopped = GetResource10::start(creating, (ComObject(THIS), Va::new(OUT))).is_err();
        prop_assert!(stopped);
    }
}
