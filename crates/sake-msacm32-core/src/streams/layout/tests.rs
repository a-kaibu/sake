//! ACMSTREAMHEADER の配置の性質。

use proptest::prelude::*;
use sake_winapi::word::Word;

use super::layout;

fn width() -> impl Strategy<Value = Word> {
    prop_oneof![Just(Word::Narrow), Just(Word::Wide)]
}

proptest! {
    #[test]
    fn prop_the_stream_header_fields_fit(width in width()) {
        let layout = layout(width);
        prop_assert!(layout.wrote.saturating_add(4) <= layout.flags);
        prop_assert!(layout.kept.saturating_add(20) <= layout.size);
    }

    #[test]
    fn prop_the_stream_header_reads_its_fields(width in width(), words in proptest::array::uniform4(any::<u32>())) {
        let layout = layout(width);
        let mut bytes = vec![0_u8; sake_num::host_len(layout.size)];
        for (at, value) in [layout.source, layout.given, layout.target, layout.room].into_iter().zip(words) {
            for (slot, byte) in bytes.iter_mut().skip(sake_num::host_len(at)).zip(value.to_le_bytes()) {
                *slot = byte;
            }
        }
        let [source, given, target, room] = words;
        let read = layout.read(width, &bytes).map(|(_, _, buffers)| (buffers.source, buffers.given, buffers.target, buffers.room));
        prop_assert_eq!(read, Some((source, given, target, room)));
    }
}
