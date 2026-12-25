use proptest::prelude::*;
use sake_macho::{Fixup, Import, Library, Linking, Source, Value};

use super::{LIBSYSTEM, Unbound, Write, writes};

/// 解ける名前と番地。
const KNOWN: [(&[u8], u64); 3] = [(b"_a", 0x100), (b"_b", 0x200), (b"_c", u64::MAX)];

fn symbol(name: &[u8]) -> Option<u64> {
    KNOWN.iter().find(|(known, _)| *known == name).map(|(_, at)| *at)
}

fn source() -> impl Strategy<Value = Source> {
    prop_oneof![8 => Just(Source::Library(0)), 1 => Just(Source::Itself), 1 => Just(Source::Flat), 1 => Just(Source::Executable), 1 => Just(Source::Weak)]
}

fn import() -> impl Strategy<Value = Import<'static>> {
    let name = prop_oneof![8 => prop::sample::select(vec![&b"_a"[..], b"_b", b"_c"]), 1 => Just(&b"_printf"[..])];
    (source(), any::<bool>(), name).prop_map(|(source, weak, name)| Import { source, weak, name })
}

fn libraries() -> impl Strategy<Value = Vec<Library<'static>>> {
    let name = prop_oneof![8 => Just(LIBSYSTEM), 1 => Just(&b"/usr/lib/libz.1.dylib"[..])];
    prop::collection::vec((name, any::<bool>()).prop_map(|(name, weak)| Library { name, weak }), 0..3)
}

fn linking() -> impl Strategy<Value = Linking<'static>> {
    (libraries(), prop::collection::vec(import(), 1..5)).prop_flat_map(|(libraries, imports)| {
        let count = imports.len();
        let value = prop_oneof![any::<u64>().prop_map(Value::Rebase), (0..count, any::<u64>()).prop_map(|(import, addend)| Value::Bind { import, addend })];
        let fixups = prop::collection::vec((any::<u64>(), value).prop_map(|(at, value)| Fixup { at, value }), 0..8);
        fixups.prop_map(move |fixups| Linking { libraries: libraries.clone(), imports: imports.clone(), fixups })
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 断る理由はライブラリが先、次に取り込みの順。書き込みは書き換えの順で、番地も値も 2^64 で回る。
    #[test]
    fn writes_match_a_slow_count(linking in linking(), slide in any::<u64>()) {
        let other = linking.libraries.iter().map(|library| library.name).find(|name| *name != LIBSYSTEM);
        let unresolved = linking.imports.iter().find_map(|import| {
            if matches!(import.source, Source::Library(_)) {
                symbol(import.name).is_none().then_some(Unbound::Symbol(import.name))
            } else {
                Some(Unbound::Source(import.name))
            }
        });
        let expected = match other.map(Unbound::Library).or(unresolved) {
            Some(refused) => Err(refused),
            None => Ok(linking.fixups.iter().map(|fixup| {
                let value = match fixup.value {
                    Value::Rebase(target) => target.wrapping_add(slide),
                    Value::Bind { import, addend } => symbol(linking.imports.get(import).unwrap().name).unwrap().wrapping_add(addend),
                };
                Write { at: fixup.at.wrapping_add(slide), value }
            }).collect::<Vec<_>>()),
        };
        prop_assert_eq!(writes(&linking, slide, symbol), expected);
    }
}
