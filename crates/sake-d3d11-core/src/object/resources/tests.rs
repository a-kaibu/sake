use proptest::prelude::{any, prop_assert, prop_assert_eq, proptest};
use sake_winapi::args::{ComObject, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{backed, get_eviction_priority, get_usage, resource_desc, resource_desc1, resource_desc10, resource_type, set_eviction_priority, write_eviction_priority};
use crate::describe::buffer;
use crate::faces::Face;
use crate::lives::Objects;
use crate::object::Kind;
use crate::object::child::Child;
use crate::object::describing::Described;
use crate::object::parts::Memory;
use crate::object::testing::{OUT, THIS, memory, words};
use crate::resource::{BIND_SHADER, Resource, purpose};
use crate::ten;
use sake_raster::shading::contents::Contents;

/// 長さ `bytes` のバッファを、見せる持ち主の下の面 [`THIS`] に持つ表。
fn table(bytes: u32) -> (Objects<Kind>, Resource<Memory>) {
    let described = || buffer([bytes, 0, BIND_SHADER, 0, 0, 0]).expect("バッファ");
    let shaped = |resource: Resource<()>| resource.holding(Memory::Host(Contents::default()));
    let mut objects = Objects::default();
    let owner = objects.place(Kind::Output, Vec::new(), Vec::new()).expect("持ち主");
    let id = objects.place(Kind::Child(Child::Resource(Box::new(shaped(described())))), vec![owner], Vec::new()).expect("資源");
    objects.show(id, Face::Main, THIS).expect("面");
    (objects, shaped(described()))
}

fn ask(objects: &Objects<Kind>, call: fn(Described<'_>, (ComObject, Va)) -> Result<Answer, Halt>) -> Result<Vec<u32>, Halt> {
    let mut memory = memory(0);
    call(Described { objects, guest: Guest::sole(&mut memory) }, (ComObject(THIS), Va::new(OUT)))?;
    Ok(words(&memory))
}

fn priority(objects: &Objects<Kind>) -> Result<Answer, Halt> {
    let mut memory = memory(0);
    get_eviction_priority(Described { objects, guest: Guest::sole(&mut memory) }, (ComObject(THIS),))
}

proptest! {
    /// 資源の説明は作ったときのもので、版ごとの並びで書く。
    #[test]
    fn a_resource_tells_how_it_was_made(bytes in 1u32..4096) {
        let (objects, made) = table(bytes);
        prop_assert_eq!(ask(&objects, resource_type), Ok(vec![1]));
        prop_assert_eq!(ask(&objects, resource_desc), Ok(made.desc.clone()));
        let mut later = made.desc.clone();
        later.push(made.layout);
        prop_assert_eq!(ask(&objects, resource_desc1), Ok(later));
        prop_assert_eq!(ask(&objects, resource_desc10), Ok(ten::described(&made)));
        prop_assert_eq!(ask(&objects, get_usage), Ok(vec![purpose(made.usage, made.bind)]));
    }

    /// 決めた追い出しの順は、二つの尋ね方で返る。
    #[test]
    fn the_eviction_priority_is_the_last_one_set(bytes in 1u32..4096, wanted in any::<u32>()) {
        let (mut objects, _) = table(bytes);
        prop_assert_eq!(set_eviction_priority(&mut objects, (ComObject(THIS), Number(wanted))), Ok(Answer::new(0)));
        prop_assert_eq!(priority(&objects), Ok(Answer::new(wanted)));
        prop_assert_eq!(ask(&objects, write_eviction_priority), Ok(vec![wanted]));
    }

    /// 資源でないオブジェクトと、知らないポインタは扱わない。
    #[test]
    fn only_a_resource_is_answered(at in 1u32..0x800) {
        let mut objects = Objects::default();
        let id = objects.place(Kind::Output, Vec::new(), Vec::new()).expect("出力");
        objects.show(id, Face::Main, THIS).expect("面");
        prop_assert!(ask(&objects, resource_desc).is_err());
        prop_assert!(ask(&objects, get_usage).is_err());
        prop_assert!(priority(&objects).is_err());
        prop_assert!(set_eviction_priority(&mut objects, (ComObject(THIS), Number(1))).is_err());
        prop_assert!(set_eviction_priority(&mut objects, (ComObject(at), Number(1))).is_err());
    }
}

proptest! {
    /// 中身を持つのは資源だけで、他の物の面は拒む。
    #[test]
    fn only_a_resource_has_backing(bytes in 1u32..4096) {
        let (objects, _) = table(bytes);
        let made = backed(&objects, ComObject(THIS)).map(|(id, root)| id == root);
        prop_assert_eq!(made, Ok(true));
        let none = backed(&objects, ComObject(OUT));
        prop_assert!(none.is_err());
    }
}
