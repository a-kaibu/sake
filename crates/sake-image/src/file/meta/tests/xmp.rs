//! XMP の塊の読み方の試験。Windows の記録は guest/wicxmpfile.golden。

use proptest::prelude::*;
use sake_ordered::BTreeSet;

use super::super::{Entry, Found, Kind, Meta, Miss, Name, Place, Property, Value};
use crate::{Container, Fault};

/// 中身 `packet` の XMP の APP1 を持つ JPEG の塊。
fn read(packet: &str) -> Meta {
    let body = [b"http://ns.adobe.com/xap/1.0/\0".as_slice(), packet.as_bytes()].concat();
    let length = u16::try_from(body.len().saturating_add(2)).unwrap().to_be_bytes();
    let data = [[0xff, 0xd8, 0xff, 0xe1].as_slice(), &length, &body].concat();
    Meta::read(&data, Container::Jpeg, Some(0)).unwrap()
}

/// 中身が `body` の Description を一つ持つ XMP。
fn described(body: &str) -> String {
    format!("<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\">{body}</rdf:Description></rdf:RDF>")
}

/// 問い合わせ `path` の答え。文字列の値は文字列、塊は種類の名前。
fn asked(meta: &Meta, path: &str) -> Result<String, Miss> {
    let units: Vec<u16> = path.encode_utf16().collect();
    match meta.find(Place::Whole, &units, &BTreeSet::new(), |_| None).result? {
        Found::Block(place) => Ok(meta.block(place).unwrap().kind.name().to_owned()),
        Found::Value(Value::Wide(units)) => Ok(units.iter().map(|&unit| char::from(u8::try_from(unit).unwrap())).collect()),
        Found::Value(other) => Ok(format!("{other:?}")),
    }
}

#[test]
fn xmp_properties_are_listed_as_windows() {
    let meta = read(&described(
        "<xmp:a> x </xmp:a><u:b xmlns:u=\"http://e.com/z/\">v</u:b><xmp:c><rdf:Seq><rdf:li>s0</rdf:li></rdf:Seq></xmp:c><xmp:d><rdf:Alt><rdf:li xml:lang=\"x-default\">t</rdf:li><rdf:li>u</rdf:li></rdf:Alt></xmp:d>",
    ));
    let names = |path: &str| {
        let units: Vec<u16> = path.encode_utf16().collect();
        let Ok(Found::Block(place)) = meta.find(Place::Whole, &units, &BTreeSet::new(), |_| None).result else { panic!("{path}") };
        meta.block(place).unwrap().items.iter().map(|item| String::from_utf8(item.name.spelled()).unwrap()).collect::<Vec<_>>()
    };
    assert_eq!(names("/xmp"), ["/xmp:a", "/http\\:\\/\\/e.com\\/z\\/:b", "/xmp:c", "/xmp:d"]);
    assert_eq!(names("/xmp/xmp:c"), ["/{ulong=0}"]);
    assert_eq!(names("/xmp/xmp:d"), ["/x-default", "/{}"]);
    assert_eq!(asked(&meta, "/xmp/xmp:a"), Ok("x".to_owned()));
}

#[test]
fn names_in_xmp_are_read_as_windows() {
    let meta = read(&described("<xmp:Ab>1</xmp:Ab><u:only xmlns:u=\"http://e.com/z/\">3</u:only><xmp:s><rdf:Seq><rdf:li>s0</rdf:li><rdf:li>s1</rdf:li></rdf:Seq></xmp:s>"));
    for (path, expected) in [
        ("/xmp/xmp:Ab", Ok("1")),
        ("/xmp/XMP:Ab", Ok("1")),
        ("/xmp/Ab", Ok("1")),
        ("/xmp/xmp:ab", Err(Miss::Absent)),
        ("/xmp/only", Ok("3")),
        ("/xmp/{wstr=http://e.com/z/}:only", Ok("3")),
        ("/xmp/xmp:s", Ok("xmpseq")),
        ("/xmp/xmp:s/{ulonglong=1}", Ok("s1")),
        ("/xmp/xmp:s/{}", Ok("s0")),
        ("/xmp/xmp:s/{ulong=2}", Err(Miss::Absent)),
        ("/xmp/xmp:s/s0", Err(Miss::Argument)),
        ("/xmp/[1]xmp:Ab", Err(Miss::Argument)),
        ("/xmp/{ushort=1}", Err(Miss::Argument)),
    ] {
        assert_eq!(asked(&meta, path), expected.map(str::to_owned), "{path}");
    }
}

#[test]
fn a_broken_xmp_is_a_broken_entry() {
    let broken = |packet: &str| match read(packet).entries.first() {
        Some(Entry::Broken(fault)) => *fault,
        other => panic!("{packet}: {other:?}"),
    };
    assert_eq!(broken("<x:xmpmeta"), Fault::Argument);
    assert_eq!(broken("<?xml version=\"1.0\"?><a/>"), Fault::MetadataHeader);
    assert_eq!(broken(&described("<d xmlns=\"urn:d\">1</d>")), Fault::Failed);
    assert_eq!(read(&described("<xmp:a>1</xmp:a>")).entries.len(), 1);
    assert_eq!(Kind::Xmp.name(), "xmp");
}

proptest! {
    #[test]
    fn a_name_is_written_from_a_slash(uri in "[ -~]{0,20}", local in "[a-z]{1,8}", at in any::<u32>()) {
        let property = Name::Property(Property { uri, local: local.clone() });
        for name in [property.clone(), Name::Index(at), Name::Nothing, Name::Number(3)] {
            let first = name.spelled().first().copied();
            prop_assert_eq!(first, Some(b'/'), "{:?}", name);
        }
        prop_assert!(property.spelled().ends_with(local.as_bytes()));
    }
}
