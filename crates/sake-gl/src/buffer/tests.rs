//! バッファ オブジェクトの決まり (guest/gl2buffer.golden) の性質試験。

use proptest::prelude::*;

use super::{Access, Bindings, Buffer, Buffers, Filling, Listing, MOST_BYTES, Part, Source, Target, is_binding_name};
use crate::error::GlError;

#[test]
fn words_name_targets_and_usages() {
    assert_eq!(Target::new(0x8892), Ok(Target::Array));
    assert_eq!(Target::new(0x8893), Ok(Target::Element));
    assert_eq!(Target::new(0x1234), Err(GlError::InvalidEnum));
    for access in [Access::ReadOnly, Access::WriteOnly, Access::ReadWrite] {
        assert_eq!(Access::new(access.word()), Ok(access));
    }
    assert_eq!(Access::new(0x1234), Err(GlError::InvalidEnum));
    assert!(is_binding_name(0x8894) && is_binding_name(0x889b) && !is_binding_name(0x8893) && !is_binding_name(0x889c));
}

#[test]
fn fillings_are_checked() {
    let bytes = |size, usage| Filling { size, usage }.bytes();
    assert_eq!(bytes(16, 0x88e4), Ok(16));
    assert_eq!(bytes(-1, 0x88e4), Err(GlError::InvalidValue));
    assert_eq!(bytes(8, 0x1234), Err(GlError::InvalidEnum));
    assert_eq!(bytes(MOST_BYTES.cast_signed().saturating_add(1), 0x88e8), Err(GlError::OutOfMemory));
}

#[test]
fn filling_drops_the_mapping() {
    let mut buffer = Buffer::default();
    assert_eq!(buffer.fill(vec![1, 2], 0x88e8), None);
    buffer.map(Access::WriteOnly, 100);
    assert_eq!(buffer.fill(vec![0; 8], 0x88e8), Some(100));
    assert_eq!((buffer.parameter(0x8764), buffer.parameter(0x88bb), buffer.parameter(0x88bc)), (Ok(8), Ok(0x88ba), Ok(0)));
}

#[test]
fn a_buffer_is_mapped_once() {
    let mut buffer = Buffer::default();
    buffer.fill(vec![1, 2, 3], 0x88e4);
    assert_eq!(buffer.mapping(), Err(GlError::InvalidOperation));
    assert_eq!(buffer.mappable(0x1234), Err(GlError::InvalidEnum));
    assert_eq!(buffer.mappable(0x88b9), Ok(Access::WriteOnly));
    buffer.map(Access::WriteOnly, 100);
    assert_eq!(buffer.mappable(0x88b8), Err(GlError::InvalidOperation));
    assert_eq!(buffer.mapping(), Ok(100));
    assert_eq!(buffer.span(Part { offset: 0, size: 1 }), Err(GlError::InvalidOperation));
    buffer.unmap(&[9, 8, 7]);
    assert_eq!((buffer.data(), buffer.mapping()), (&[9, 8, 7][..], Err(GlError::InvalidOperation)));
}

#[test]
fn parameters_follow_the_buffer() {
    let mut buffer = Buffer::default();
    assert_eq!((buffer.parameter(0x8764), buffer.parameter(0x8765), buffer.parameter(0x88bb), buffer.parameter(0x88bc)), (Ok(0), Ok(0x88e4), Ok(0x88ba), Ok(0)));
    assert_eq!(buffer.parameter(0x1234), Err(GlError::InvalidEnum));
    assert_eq!(buffer.pointer(0x88bd), Ok(0));
    buffer.map(Access::ReadOnly, 64);
    assert_eq!((buffer.pointer(0x88bd), buffer.pointer(0x1234)), (Ok(64), Err(GlError::InvalidEnum)));
}

#[test]
fn deleting_unbinds() {
    let mut bound = Bindings::default();
    bound.bind(Target::Array, 3);
    bound.bind(Target::Element, 4);
    bound.forget(3);
    assert_eq!((bound.get(Target::Array), bound.get(Target::Element)), (0, 4));
    let mut buffers = Buffers::default();
    buffers.create(4);
    buffers.named(4).unwrap().map(Access::ReadWrite, 40);
    assert_eq!(buffers.delete(4), Some(40));
    assert!(!buffers.holds(4));
}

proptest! {
    #[test]
    fn made_names_are_new(bound in proptest::collection::vec(1u32..20, 0..8), count in -2i32..20) {
        let mut buffers = Buffers::default();
        for &name in &bound {
            buffers.create(name);
        }
        match buffers.make(count) {
            Ok(made) => {
                prop_assert_eq!(made.len(), usize::try_from(count).unwrap());
                for (at, &name) in made.iter().enumerate() {
                    prop_assert!(name != 0 && !bound.contains(&name) && !made[..at].contains(&name));
                    prop_assert!(!buffers.holds(name));
                    prop_assert!(buffers.named(name).is_err());
                    buffers.create(name);
                    prop_assert!(buffers.holds(name));
                }
            }
            Err(error) => prop_assert_eq!((count < 0, error), (true, GlError::InvalidValue)),
        }
        buffers.create(0);
        prop_assert!(!buffers.holds(0));
    }

    #[test]
    fn parts_stay_inside(data in proptest::collection::vec(any::<u8>(), 0..32), offset in -4i32..36, size in -4i32..36) {
        let mut buffer = Buffer::default();
        buffer.fill(data.clone(), 0x88e4);
        let inside = offset >= 0 && size >= 0 && usize::try_from(offset.saturating_add(size)).unwrap() <= data.len();
        match buffer.span(Part { offset, size }) {
            Ok(at) => {
                prop_assert!(inside);
                let bytes = vec![0xaa; at.len()];
                buffer.write(at.clone(), &bytes);
                prop_assert_eq!(&buffer.data()[at.clone()], &bytes[..]);
                prop_assert_eq!(&buffer.data()[..at.start], &data[..at.start]);
                prop_assert_eq!(&buffer.data()[at.end..], &data[at.end..]);
            }
            Err(error) => prop_assert_eq!((inside, error), (false, GlError::InvalidValue)),
        }
    }

    #[test]
    fn reading_stays_inside(data in proptest::collection::vec(any::<u8>(), 0..32), at in 0u32..40, len in 0usize..16) {
        let mut buffers = Buffers::default();
        buffers.create(1);
        buffers.named(1).unwrap().fill(data.clone(), 0x88e4);
        let mut out = vec![0x55; len];
        let start = usize::try_from(at).unwrap();
        let inside = start.saturating_add(len) <= data.len();
        prop_assert_eq!(buffers.read(Source { buffer: 1, at }, &mut out), inside);
        prop_assert_eq!(&out[..], if inside { &data[start..start.saturating_add(len)] } else { &vec![0x55; len][..] });
        let other = buffers.read(Source { buffer: 2, at }, &mut out);
        prop_assert!(!other);
        let listed = buffers.list(Source { buffer: 1, at }, Listing { count: u32::try_from(len).unwrap(), size: 1 });
        prop_assert_eq!(listed, inside.then(|| data[start..start.saturating_add(len)].to_vec()));
    }

    #[test]
    fn the_answers_follow_the_mapping(length in 0usize..64, word in 0x88b0u32..0x88c0, at in 1u32..1000) {
        let mut buffer = Buffer::default();
        buffer.fill(vec![0; length], 0x88e4);
        prop_assert_eq!(buffer.mappable(word).map(Access::word), if (0x88b8..=0x88ba).contains(&word) { Ok(word) } else { Err(GlError::InvalidEnum) });
        prop_assert_eq!((buffer.parameter(0x8764), buffer.parameter(0x88bc), buffer.pointer(0x88bd)), (Ok(i32::try_from(length).unwrap()), Ok(0), Ok(0)));
        buffer.map(Access::ReadOnly, at);
        prop_assert_eq!((buffer.parameter(0x88bc), buffer.pointer(0x88bd), buffer.parameter(word).is_ok()), (Ok(1), Ok(at), matches!(word, 0x88bb | 0x88bc)));
    }

    #[test]
    fn only_the_deleted_name_is_unbound(array in 0u32..4, element in 0u32..4, deleted in 1u32..4, word in 0x8890u32..0x88a0) {
        let mut bound = Bindings { array, element };
        bound.forget(deleted);
        let kept = |name| if name == deleted { 0 } else { name };
        prop_assert_eq!((bound.get(Target::Array), bound.get(Target::Element)), (kept(array), kept(element)));
        prop_assert_eq!(is_binding_name(word), (0x8894..=0x889b).contains(&word));
    }
}
