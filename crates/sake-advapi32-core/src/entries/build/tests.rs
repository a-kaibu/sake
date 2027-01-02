//! 組み立てる関数の性質。書いたものを、SetEntriesInAcl の読み手で読み返す。

use proptest::prelude::*;
use sake_winapi::args::{Handle, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{ExplicitAccessAt, Portable, TrusteeAt};
use sake_winapi::word::Word;

use super::super::Explicit;
use super::*;
use crate::fixture::{OUT, World};

/// 幅。
fn widths() -> impl Strategy<Value = Word> {
    prop_oneof![Just(Word::Narrow), Just(Word::Wide)]
}

/// `OUT` からの EXPLICIT_ACCESS を読む。
fn read(world: &mut World<()>, width: Word) -> Explicit {
    let mut guest = Guest::sole(&mut world.memory);
    let bytes: Vec<u8> = (0..Explicit::bytes(width)).map(|at| guest.read::<1>(Va::new(OUT.wrapping_add(at))).expect("書いてある")[0]).collect();
    Explicit::read(&bytes, width)
}

proptest! {
    #[test]
    fn prop_a_built_entry_reads_back(width in widths(), name in any::<u32>(), mask in any::<u32>(), mode in any::<u32>(), inheritance in any::<u32>()) {
        let mut world = World::<()>::new();
        world.put(OUT, &[0xCC; 48]);
        let args = (ExplicitAccessAt::from_slot(u64::from(OUT), width).expect("番地"), Va::new(name), Number(mask), Number(mode), Number(inheritance));
        build_explicit_access_with_name(Guest::sole(&mut world.memory), args).expect("書ける");
        let entry = read(&mut world, width);
        prop_assert_eq!((entry.mask, entry.mode, entry.inheritance), (mask, mode, inheritance));
        prop_assert_eq!((entry.operation, entry.form, entry.name), (0, 1, u64::from(name)));
    }

    #[test]
    fn prop_a_built_trustee_reads_back(width in widths(), value in any::<u32>(), named in any::<bool>()) {
        let mut world = World::<()>::new();
        world.put(OUT, &[0xCC; 48]);
        // EXPLICIT_ACCESS の中の TRUSTEE の場所に書けば、項目の読み手で読める。
        let at = TrusteeAt::from_slot(u64::from(OUT.wrapping_add(if width.is_wide() { 16 } else { 12 })), width).expect("番地");
        let guest = Guest::sole(&mut world.memory);
        let built = if named { build_trustee_with_name(guest, (at, Va::new(value))) } else { build_trustee_with_sid(guest, (at, Handle(value))) };
        built.expect("書ける");
        let entry = read(&mut world, width);
        prop_assert_eq!((entry.operation, entry.form, entry.name), (0, u32::from(named), u64::from(value)));
        let fields = trustee_fields(if named { Form::Name } else { Form::Sid }, Va::new(value), width);
        prop_assert_eq!(fields.len(), 3);
    }
}
