use proptest::prelude::*;
use sake_macho::{Fixup, Import, Library, Linking, Source, Value};

use super::{ABSENT, Absentee, Bound, LIBICONV, LIBOBJC, LIBSYSTEM, Unbound, Write, touched, writes};

/// 解ける名前と番地。
const KNOWN: [(&[u8], u64); 3] = [(b"_a", 0x100), (b"_b", 0x200), (b"_c", u64::MAX)];

fn symbol(library: &[u8], name: &[u8]) -> Option<u64> {
    let bias = u64::from(library == LIBOBJC);
    KNOWN.iter().find(|(known, _)| *known == name).map(|(_, at)| at.wrapping_add(bias))
}

fn source() -> impl Strategy<Value = Source> {
    prop_oneof![8 => Just(Source::Library(0)), 1 => Just(Source::Itself), 1 => Just(Source::Flat), 1 => Just(Source::Executable), 1 => Just(Source::Weak)]
}

fn import() -> impl Strategy<Value = Import<'static>> {
    let name = prop_oneof![8 => prop::sample::select(vec![&b"_a"[..], b"_b", b"_c"]), 1 => Just(&b"_printf"[..])];
    (source(), any::<bool>(), name).prop_map(|(source, weak, name)| Import { source, weak, name })
}

fn libraries() -> impl Strategy<Value = Vec<Library<'static>>> {
    let name = prop_oneof![Just(LIBSYSTEM), Just(LIBOBJC), Just(LIBICONV), Just(&b"/usr/lib/libxml2.2.dylib"[..])];
    prop::collection::vec((name, any::<bool>()).prop_map(|(name, weak)| Library { name, weak }), 1..3)
}

fn linking() -> impl Strategy<Value = Linking<'static>> {
    (libraries(), prop::collection::vec(import(), 1..5)).prop_flat_map(|(libraries, imports)| {
        let count = imports.len();
        let value = prop_oneof![any::<u64>().prop_map(Value::Rebase), (0..count, any::<u64>()).prop_map(|(import, addend)| Value::Bind { import, addend })];
        let fixups = prop::collection::vec((any::<u64>(), value).prop_map(|(at, value)| Fixup { at, value }), 0..8);
        fixups.prop_map(move |fixups| Linking { libraries: libraries.clone(), imports: imports.clone(), fixups, thread_local: None })
    })
}

/// 無い名前は、取り込みの順に 0x1000 ずつ離れた番地。
fn slowly(linking: &Linking<'static>, slide: u64) -> Result<Bound, Unbound<'static>> {
    let (mut targets, mut absent) = (Vec::new(), Vec::new());
    for import in &linking.imports {
        let library = match import.source {
            Source::Library(number) => linking.libraries.get(number),
            Source::Itself | Source::Flat | Source::Executable | Source::Weak => None,
        };
        let Some(library) = library else { return Err(Unbound::Source(import.name)) };
        let mut target = symbol(library.name, import.name);
        if target.is_none() {
            let at = ABSENT.wrapping_add(u64::try_from(absent.len()).unwrap().wrapping_mul(0x1000));
            absent.push(Absentee { at, name: import.name.to_vec() });
            target = Some(at);
        }
        targets.push(target.unwrap());
    }
    let writes = linking.fixups.iter().map(|fixup| {
        let value = match fixup.value {
            Value::Rebase(target) => target.wrapping_add(slide),
            Value::Bind { import, addend } => targets.get(import).unwrap().wrapping_add(addend),
        };
        Write { at: fixup.at.wrapping_add(slide), value }
    }).collect();
    Ok(Bound { writes, absent })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 書き込みは書き換えの順で、番地も値も 2^64 で回る。無い名前は断らず、名前ごとの番地を書く。
    #[test]
    fn writes_match_a_slow_count(linking in linking(), slide in any::<u64>()) {
        prop_assert_eq!(writes(&linking, slide, symbol), slowly(&linking, slide));
    }

    #[test]
    fn a_touched_address_names_its_import(count in 1_u64..20, which in 0_u64..20, past in 0_u64..0x1000) {
        let absent: Vec<Absentee> = (0..count).map(|index| Absentee { at: ABSENT.wrapping_add(index.wrapping_mul(0x1000)), name: index.to_string().into_bytes() }).collect();
        let found = touched(&absent, ABSENT.wrapping_add(which.wrapping_mul(0x1000)).wrapping_add(past));
        let expected = (which < count).then(|| which.to_string().into_bytes());
        prop_assert_eq!(found.map(<[u8]>::to_vec), expected);
        prop_assert_eq!(touched(&absent, ABSENT.wrapping_sub(1)), None);
    }
}
