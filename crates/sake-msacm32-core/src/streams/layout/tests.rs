//! ACMSTREAMHEADER の配置の性質。

use proptest::prelude::*;
use sake_winapi::word::Word;

use super::{kept, layout};
use crate::state::Buffers;

fn width() -> impl Strategy<Value = Word> {
    prop_oneof![Just(Word::Narrow), Just(Word::Wide)]
}

proptest! {
    #[test]
    fn prop_the_stream_header_fields_fit(width in width()) {
        let layout = layout(width);
        prop_assert!(layout.wrote.saturating_add(4) <= layout.flags);
    }

    #[test]
    fn prop_the_kept_record_fills_the_reserved_words(width in width(), handle in any::<u32>(), words in proptest::array::uniform4(any::<u32>())) {
        let layout = layout(width);
        let [source, given, target, room] = words;
        let bytes = kept(width, Some((handle, Buffers { source, given, target, room })));
        // 覚える欄は予約欄の終わり (構造体の終わり) までを丁度埋める。
        prop_assert_eq!(sake_num::host_len(layout.kept).saturating_add(bytes.len()), sake_num::host_len(layout.size));
        prop_assert_eq!(kept(width, None), vec![0_u8; bytes.len()]);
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
