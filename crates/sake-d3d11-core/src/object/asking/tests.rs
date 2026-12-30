use proptest::collection::vec;
use proptest::prelude::{prop_assert, prop_assert_eq, proptest};
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{instance_desc, instance_name, instance_type_name, query_desc, query_desc1, get_data_size, view_desc, view_desc1};
use crate::describe::buffer;
use crate::linkage::{Instance, copied};
use crate::lives::Objects;
use crate::object::Kind;
use crate::object::child::Child;
use crate::object::describing::Described;
use crate::object::testing::{OUT, ROOM, THIS, memory, table, words};
use crate::query::{Asked, Query, size};
use crate::resource::{BIND_SHADER, MISC_STRUCTURED};
use crate::view::{Role, check};

/// 出力先の一つある方法を呼び、答えと書かれた語を返す。
fn ask(objects: &Objects<Kind>, call: fn(Described<'_>, (ComObject, Va)) -> Result<Answer, Halt>) -> Result<(Answer, Vec<u32>), Halt> {
    let mut memory = memory(0);
    let answer = call(Described { objects, guest: Guest::sole(&mut memory) }, (ComObject(THIS), Va::new(OUT)))?;
    Ok((answer, words(&memory)))
}

proptest! {
    /// 問い合わせの説明は作ったときの種類・旗・文脈の種類で、答えのバイト数は種類で決まる。
    #[test]
    fn a_query_describes_how_it_was_made(kind in 0u32..8, misc in 0u32..2, context in 0u32..4) {
        let objects = table(Kind::Child(Child::Query(Query::new(Asked { kind, misc }).on(context))));
        prop_assert_eq!(ask(&objects, query_desc), Ok((Answer::new(0), vec![kind, misc])));
        prop_assert_eq!(ask(&objects, query_desc1), Ok((Answer::new(0), vec![kind, misc, context])));
        let mut memory = memory(0);
        let answer = get_data_size(Described { objects: &objects, guest: Guest::sole(&mut memory) }, (ComObject(THIS),));
        prop_assert_eq!(answer.ok(), size(kind).map(Answer::new));
    }

    /// 見え方の説明は、確かめた見え方の語をそのまま書く。
    #[test]
    fn a_view_writes_its_own_words(elements in 1u32..64) {
        let stride = 16;
        let bytes = elements.checked_mul(stride).expect("大きさ");
        let resource = buffer([bytes, 0, BIND_SHADER, 0, MISC_STRUCTURED, stride]).expect("構造の並びのバッファ");
        let mut placed = Objects::default();
        let id = placed.place(Kind::Output, Vec::new(), Vec::new()).expect("資源の代わり");
        let view = check(Role::Shader, id, &resource, None).expect("全体の見え方");
        let objects = table(Kind::Child(Child::View(view)));
        let described = view.described().expect("次元").clone();
        let later = view.described_later().expect("次元").clone();
        prop_assert_eq!(ask(&objects, view_desc), Ok((Answer::new(0), described)));
        prop_assert_eq!(ask(&objects, view_desc1), Ok((Answer::new(0), later)));
    }

    /// クラスのインスタンスは、説明の 8 語と、二つの名前を入る分だけ写し、終わりの 0 を含む長さを返す。
    #[test]
    fn an_instance_tells_its_names(name in vec(1u8..0x7F, 0..12), kind in vec(1u8..0x7F, 0..12), desc in vec(0u32..100, 8), room in 0u32..20) {
        let desc: [u32; 8] = desc.try_into().expect("8 語");
        let mut placed = Objects::default();
        let linkage = placed.place(Kind::Output, Vec::new(), Vec::new()).expect("結び付きの代わり");
        let instance = Instance { name: name.clone(), kind: kind.clone(), desc };
        let objects = table(Kind::Child(Child::Instance(linkage, Box::new(instance))));
        prop_assert_eq!(ask(&objects, instance_desc), Ok((Answer::new(0), desc.to_vec())));
        type Named = fn(Described<'_>, (ComObject, Va, Va)) -> Result<Answer, Halt>;
        let calls: [(Named, &Vec<u8>); 2] = [(instance_name, &name), (instance_type_name, &kind)];
        for (call, text) in calls {
            let mut memory = memory(room);
            let answer = call(Described { objects: &objects, guest: Guest::sole(&mut memory) }, (ComObject(THIS), Va::new(OUT), Va::new(ROOM)));
            prop_assert_eq!(answer, Ok(Answer::new(0)));
            let expected = copied(text, room);
            let written: Vec<u8> = memory.range(OUT..ROOM).map(|(_, byte)| *byte).take(expected.len()).collect();
            prop_assert_eq!(written, expected);
            let length: Vec<u8> = memory.range(ROOM..).map(|(_, byte)| *byte).collect();
            prop_assert_eq!(length, u32::try_from(text.len().checked_add(1).expect("長さ")).expect("長さ").to_le_bytes().to_vec());
        }
    }

    /// 違う種類のオブジェクトと、知らないポインタは扱わない。
    #[test]
    fn another_kind_of_object_is_refused(at in 1u32..0x800) {
        let objects = table(Kind::Output);
        prop_assert!(ask(&objects, query_desc).is_err());
        prop_assert!(ask(&objects, view_desc).is_err());
        prop_assert!(ask(&objects, instance_desc).is_err());
        let mut memory = memory(0);
        let unknown = get_data_size(Described { objects: &objects, guest: Guest::sole(&mut memory) }, (ComObject(at),));
        prop_assert!(unknown.is_err());
    }
}
