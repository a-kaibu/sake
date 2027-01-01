use proptest::prelude::*;

use super::{Archive, Broken, Built, Reference, Value};

mod interface;
mod record;
mod writing;

use writing::{Model, Thing, number};

fn model() -> impl Strategy<Value = Model> {
    let names = proptest::collection::vec("[A-Za-z.]{1,12}", 1..6);
    let keys = proptest::collection::vec("[A-Za-z]{1,200}", 1..5);
    (names, keys, 1..8u32).prop_flat_map(|(names, keys, objects)| {
        let value = prop_oneof![
            any::<i64>().prop_map(Value::Int),
            any::<bool>().prop_map(Value::Bool),
            any::<u32>().prop_map(Value::Float),
            any::<u64>().prop_map(Value::Double),
            proptest::collection::vec(any::<u8>(), 0..300).prop_map(Value::Data),
            Just(Value::Nil),
            (0..objects).prop_map(|index| Value::Object(Reference(index))),
        ];
        let field = (0..keys.len(), value);
        let thing = (0..names.len(), proptest::collection::vec(field, 0..6)).prop_map(|(class, fields)| Thing { class, fields });
        let count = usize::try_from(objects).expect("short");
        let things = proptest::collection::vec(thing, count);
        (Just(names), Just(keys), things).prop_map(|(classes, keys, things)| Model { classes, keys, things })
    })
}

proptest! {
    #[test]
    fn a_written_archive_reads_back(model in model()) {
        let read = Archive::parse(&model.bytes());
        prop_assert!(read.is_ok());
        let Ok(archive) = read else { return Ok(()) };
        prop_assert_eq!(archive.len(), model.things.len());
        prop_assert!(!archive.is_empty());
        for (index, thing) in (0..).zip(&model.things) {
            let object = archive.object(Reference(index));
            prop_assert!(object.is_some());
            let Some(object) = object else { return Ok(()) };
            prop_assert_eq!(object.class(), model.classes[thing.class].as_bytes());
            prop_assert!(object.fallbacks().is_empty());
            let expected: Vec<(&[u8], &Value)> = thing.fields.iter().map(|(key, value)| (model.keys[*key].as_bytes(), value)).collect();
            prop_assert_eq!(object.fields(), expected);
            if let Some((key, _)) = thing.fields.first() {
                let name = model.keys[*key].as_bytes();
                prop_assert!(object.field(name).is_some());
            }
        }
    }

    #[test]
    fn objects_are_the_same_as_their_file(model in model()) {
        let read = Archive::parse(&model.bytes());
        prop_assert!(read.is_ok());
        let Ok(read) = read else { return Ok(()) };
        let objects = model.things.iter().map(|thing| Built {
            class: model.classes[thing.class].clone().into_bytes(),
            fields: thing.fields.iter().map(|(key, value)| (model.keys[*key].clone().into_bytes(), value.clone())).collect(),
        }).collect();
        let made = Archive::from_objects(objects);
        prop_assert!(made.is_ok());
        let Ok(made) = made else { return Ok(()) };
        prop_assert_eq!(made.len(), read.len());
        for index in 0..model.things.len() {
            let at = Reference(u32::try_from(index).expect("few"));
            let (Some(one), Some(other)) = (made.object(at), read.object(at)) else { panic!("object {index}") };
            prop_assert_eq!(one.class(), other.class());
            prop_assert_eq!(one.fields(), other.fields());
        }
        let past = Built { class: Vec::new(), fields: vec![(Vec::new(), Value::Object(Reference(1)))] };
        prop_assert!(Archive::from_objects(vec![past]).is_err());
    }

    #[test]
    fn a_cut_archive_is_refused(model in model(), cut in any::<prop::sample::Index>()) {
        let bytes = model.bytes();
        let cut = cut.index(bytes.len());
        prop_assert!(Archive::parse(&bytes[..cut]).is_err());
    }

    #[test]
    fn any_bytes_are_answered(tail in proptest::collection::vec(any::<u8>(), 0..200)) {
        let mut bytes = b"NIBArchive\x01\0\0\0\x09\0\0\0".to_vec();
        bytes.extend(tail);
        let read = Archive::parse(&bytes);
        prop_assert!(read.is_ok() || read.is_err());
    }
}

#[test]
fn what_is_not_an_archive_is_named() {
    assert_eq!(Archive::parse(b"bplist00").err(), Some(Broken::Magic));
    assert_eq!(Archive::parse(b"NIBArchive\x02\0\0\0").err(), Some(Broken::Version(2)));
    let mut wide = Vec::new();
    number(&mut wide, u32::MAX);
    assert_eq!(wide, [0x7F, 0x7F, 0x7F, 0x7F, 0x8F]);
}
