use super::{Bytes, Feed, Reach, Strided, Tail, Vertex, inputs, joined, strided, vertex_end, vertex_words, words};
use crate::common::shader::input::Format;
use crate::d3d8::shading::Element;
use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, any, prop_assert, prop_assert_eq, proptest};
use sake_ordered::BTreeMap;

/// 浮動小数点 1 個から 4 個の形。
const FORMATS: [Format; 4] = [Format::Float1, Format::Float2, Format::Float3, Format::Float4];

fn element(register: u32, format: Format, offset: u32) -> Element {
    Element { stream: 0, register, format, offset }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn a_reach_ends_at_the_last_vertex(from in any::<u32>(), count in 0u32..100, stride in 0u32..256, size in 0u32..256, length in any::<u32>(), most in 0u32..200) {
        let reach = Reach { from, count, stride, size };
        let skip = u64::from(from).wrapping_mul(u64::from(stride));
        let len = match count.checked_sub(1) {
            Some(more) => u64::from(more).wrapping_mul(u64::from(stride)).wrapping_add(u64::from(size)),
            None => 0,
        };
        let end = skip.wrapping_add(len);
        let fits = u32::try_from(skip).is_ok() && end <= u64::from(length);
        let made = reach.within(Some(length));
        prop_assert_eq!(made.is_some(), fits);
        if let Some(Bytes { skip: at, len: long }) = made {
            prop_assert_eq!((u64::from(at), u64::from(long)), (skip, len));
            prop_assert_eq!(Bytes { skip: at, len: long }.address(most), most.wrapping_add(at));
            let total = Bytes { skip: at, len: long }.with_tail(Tail { length, most });
            prop_assert!(total >= long && u64::from(total.saturating_sub(long)) == u64::from(most).min(u64::from(length).saturating_sub(end)));
        }
    }

    #[test]
    fn the_vertex_end_is_the_furthest_element(offsets in vec((0u32..2, 0u32..64), 0..8)) {
        let elements: Vec<_> = offsets.iter().map(|&(stream, offset)| Element { stream, ..element(0, Format::Float2, offset) }).collect();
        let furthest = offsets.iter().filter(|(stream, _)| *stream == 0).map(|(_, offset)| offset.saturating_add(8)).max();
        prop_assert_eq!(Some(vertex_end(&elements, 0)).filter(|end| *end != 0), furthest);
    }

    #[test]
    fn inputs_and_joined_bytes_read_the_same_vertex(kind in 0usize..4, values in vec(-1000.0f32..1000.0, 16), index in 0u32..4) {
        let format = FORMATS[kind & 3];
        let elements = [element(3, format, 0)];
        let bytes: Vec<u8> = values.iter().flat_map(|value| value.to_le_bytes()).collect();
        let mut feeds = BTreeMap::new();
        feeds.insert(0, Feed { stride: 16, bytes });
        let whole = joined(&elements, &feeds, index);
        let registers = inputs(&elements, &feeds, index);
        prop_assert!(whole.is_some() && registers.is_some());
        if let (Some(whole), Some(registers)) = (whole, registers) {
            let read = registers.get(3).map(|value| value.iter().take(whole.len() >> 2).map(|lane| lane.to_bits()).collect::<Vec<_>>());
            prop_assert_eq!(read, Some(words(&whole)));
        }
        prop_assert_eq!(joined(&elements, &feeds, 4), None);
    }

    #[test]
    fn bytes_make_words(values in vec(any::<u32>(), 0..16), extra in 0usize..4) {
        let mut bytes: Vec<u8> = values.iter().flat_map(|value| value.to_le_bytes()).collect();
        prop_assert_eq!(vertex_words(u32::try_from(bytes.len()).unwrap_or_default()), values.len());
        bytes.extend(core::iter::repeat_n(1, extra));
        prop_assert_eq!(words(&bytes), values);
    }

    #[test]
    fn strided_vertices_start_a_stride_apart(count in 0u32..8, stride in 1u32..5, stray in 0u32..3) {
        let bytes: Vec<u8> = (0..160).collect();
        let size = Vertex { layout: stride.wrapping_mul(4), stray: stray.wrapping_mul(4) }.size();
        prop_assert_eq!(size, stride.wrapping_add(stray).wrapping_mul(4));
        let made = strided(&bytes, Strided { count, stride: stride.wrapping_mul(4), size });
        prop_assert_eq!(made.as_ref().map(Vec::len), usize::try_from(count).ok());
        for (index, vertex) in (0u32..).zip(made.into_iter().flatten()) {
            let first = index.wrapping_mul(stride).wrapping_mul(4);
            prop_assert_eq!(vertex.first().map(|word| word & 0xFF), Some(first));
            prop_assert_eq!(vertex.len(), usize::try_from(stride.wrapping_add(stray)).unwrap_or_default());
        }
    }
}
