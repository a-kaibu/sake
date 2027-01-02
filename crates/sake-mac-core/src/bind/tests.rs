use proptest::prelude::*;
use sake_macho::{Fixup, Import, Library, Linking, Source, Value};

use super::{CORESERVICES, LIBICONV, LIBOBJC, LIBSYSTEM, LIBZ, NAMELESS, QUARTZ, SECURITY, Unbound, Write, writes};
use crate::appkit::library::APPKIT;
use crate::foundation::library::{COREFOUNDATION, FOUNDATION};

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
    let name = prop_oneof![8 => Just(LIBSYSTEM), 8 => Just(LIBOBJC), 4 => Just(FOUNDATION), 4 => Just(COREFOUNDATION), 4 => Just(APPKIT), 4 => Just(SECURITY), 2 => Just(CORESERVICES), 2 => Just(QUARTZ), 2 => Just(LIBZ), 2 => Just(LIBICONV), 4 => prop::sample::select(NAMELESS.to_vec()), 1 => Just(&b"/usr/lib/libxml2.2.dylib"[..])];
    prop::collection::vec((name, any::<bool>()).prop_map(|(name, weak)| Library { name, weak }), 0..3)
}

fn linking() -> impl Strategy<Value = Linking<'static>> {
    (libraries(), prop::collection::vec(import(), 1..5)).prop_flat_map(|(libraries, imports)| {
        let count = imports.len();
        let value = prop_oneof![any::<u64>().prop_map(Value::Rebase), (0..count, any::<u64>()).prop_map(|(import, addend)| Value::Bind { import, addend })];
        let fixups = prop::collection::vec((any::<u64>(), value).prop_map(|(at, value)| Fixup { at, value }), 0..8);
        fixups.prop_map(move |fixups| Linking { libraries: libraries.clone(), imports: imports.clone(), fixups, thread_local: None })
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 断る理由はライブラリが先、次に取り込みの順。書き込みは書き換えの順で、番地も値も 2^64 で回る。
    #[test]
    fn writes_match_a_slow_count(linking in linking(), slide in any::<u64>()) {
        let other = linking.libraries.iter().map(|library| library.name).find(|name| ![LIBSYSTEM, LIBOBJC, FOUNDATION, COREFOUNDATION, APPKIT, CORESERVICES, QUARTZ, SECURITY, LIBZ, LIBICONV].contains(name) && !NAMELESS.contains(name));
        let unresolved = linking.imports.iter().find_map(|import| {
            if let Source::Library(number) = import.source
                && let Some(library) = linking.libraries.get(number)
            {
                (NAMELESS.contains(&library.name) || symbol(library.name, import.name).is_none()).then_some(Unbound::Symbol(import.name))
            } else {
                Some(Unbound::Source(import.name))
            }
        });
        let expected = match other.map(Unbound::Library).or(unresolved) {
            Some(refused) => Err(refused),
            None => Ok(linking.fixups.iter().map(|fixup| {
                let value = match fixup.value {
                    Value::Rebase(target) => target.wrapping_add(slide),
                    Value::Bind { import, addend } => {
                        let import = linking.imports.get(import).unwrap();
                        // (ライブラリでない所の名前があれば、ここへ来ない)
                        let library = match import.source {
                            Source::Library(number) => linking.libraries.get(number),
                            Source::Itself | Source::Flat | Source::Executable | Source::Weak => None,
                        };
                        symbol(library.unwrap().name, import.name).unwrap().wrapping_add(addend)
                    }
                };
                Write { at: fixup.at.wrapping_add(slide), value }
            }).collect::<Vec<_>>()),
        };
        prop_assert_eq!(writes(&linking, slide, symbol), expected);
    }
}
