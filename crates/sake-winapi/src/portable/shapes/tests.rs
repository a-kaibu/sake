use proptest::prelude::*;
use sake_win64::types::{Kind, widen_word};

use super::{HandlesIn, IconInfoIn, IconInfoOut, PaintStructAt, SecurityIn, WndClassIn};
use crate::portable::Portable;
use crate::word::Word;

proptest! {
    /// 並べて書いたハンドルは、どちらの幅でも元の並びに読める。
    #[test]
    fn written_handles_are_read_back(handles in prop::collection::vec(any::<u32>(), 0..70), at in any::<u32>()) {
        for (width, stride) in [(Word::Narrow, 4), (Word::Wide, 8)] {
            let list = HandlesIn::from_slot(u64::from(at), width).expect("32 ビットに収まる番地");
            prop_assert_eq!(list.stride(), stride);
            let written: Vec<u8> = handles.iter().flat_map(|handle| widen_word(Kind::Handle, *handle).to_le_bytes().into_iter().take(stride)).collect();
            prop_assert_eq!(list.handles(&written), handles.clone());
        }
    }

    /// NULL は 0 番地だけ。
    #[test]
    fn only_address_zero_is_null(at in prop_oneof![Just(0u32), any::<u32>()]) {
        let security = SecurityIn::from_slot(u64::from(at), Word::Wide).expect("32 ビットに収まる番地");
        prop_assert_eq!(security.is_null(), at == 0);
    }

    /// クラスの構造体は、呼んだ幅の大きさで読み、32 ビットの呼び出しのものはそのまま、64 ビットのものは 32 ビットの大きさになる。
    #[test]
    fn a_window_class_is_read_at_its_width(
        (name, narrow, wide) in prop::sample::select(vec![("WNDCLASSA", 40, 72), ("WNDCLASSW", 40, 72), ("WNDCLASSEXA", 48, 80), ("WNDCLASSEXW", 48, 80)]),
        bytes in prop::collection::vec(any::<u8>(), 40..=48),
        at in any::<u32>(),
    ) {
        let low = WndClassIn::from_slot(u64::from(at), Word::Narrow).expect("32 ビットに収まる番地");
        prop_assert_eq!(low.size(name), Some(narrow));
        prop_assert_eq!(low.narrowed(name, bytes.clone()), Ok(bytes));
        let high = WndClassIn::from_slot(u64::from(at), Word::Wide).expect("32 ビットに収まる番地");
        prop_assert_eq!(high.size(name), Some(wide));
        prop_assert_eq!(high.narrowed(name, vec![0; wide]).map(|bytes| bytes.len()), Ok(narrow));
        let mut far = vec![0; wide];
        // 名前の番地の欄 (64 番地目からの 8 バイト) の上の語を立てる。
        far[68] = 1;
        prop_assert!(high.narrowed(name, far).is_err());
    }

    /// ICONINFO は呼んだ幅の大きさで読み、64 ビットのものは 32 ビットの並びになる。
    #[test]
    fn icon_info_is_read_at_its_width(words in any::<[u32; 5]>(), at in any::<u32>()) {
        let low = IconInfoIn::from_slot(u64::from(at), Word::Narrow).expect("32 ビットに収まる番地");
        let narrow: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        prop_assert_eq!(low.size(), Some(narrow.len()));
        prop_assert_eq!(low.narrowed(narrow.clone()), Ok(narrow.clone()));
        let high = IconInfoIn::from_slot(u64::from(at), Word::Wide).expect("32 ビットに収まる番地");
        let [icon, x, y, mask, color] = words.map(u32::to_le_bytes);
        let wide = [icon, x, y, [0; 4], mask, [0; 4], color, [0; 4]].concat();
        prop_assert_eq!(high.size(), Some(wide.len()));
        prop_assert_eq!(high.narrowed(wide), Ok(narrow));
    }

    /// PAINTSTRUCT の先頭は、32 ビットへはそのまま、64 ビットへは HDC の欄を広げて書く。
    #[test]
    fn a_paint_struct_is_written_at_its_width(head in any::<[u8; 32]>(), at in any::<u32>()) {
        let low = PaintStructAt::from_slot(u64::from(at), Word::Narrow).expect("32 ビットに収まる番地");
        prop_assert_eq!(low.encoded(&head), Ok(head.to_vec()));
        let high = PaintStructAt::from_slot(u64::from(at), Word::Wide).expect("32 ビットに収まる番地");
        let wide = high.encoded(&head).expect("表にある構造体");
        prop_assert_eq!(wide.len(), 72);
        prop_assert_eq!(wide.get(8..36), head.get(4..32));
        prop_assert_eq!(wide.first_chunk::<4>(), head.first_chunk::<4>());
        prop_assert!(low.encoded(&head).is_ok() && high.encoded(&[0; 65]).is_err());
    }
}

#[test]
fn icon_info_is_written_at_its_width() {
    let narrow: Vec<u8> = [1u32, 8, 9, 0x1234, 0x5678].iter().flat_map(|word| word.to_le_bytes()).collect();
    let low = IconInfoOut::from_slot(0x1000, Word::Narrow).expect("32 ビットに収まる番地");
    let high = IconInfoOut::from_slot(0x1000, Word::Wide).expect("32 ビットに収まる番地");
    assert_eq!(low.encoded(&narrow).expect("32 ビット"), narrow);
    let wide = high.encoded(&narrow).expect("64 ビット");
    assert_eq!((wide.len(), &wide[16..20], &wide[24..28]), (32, &0x1234u32.to_le_bytes()[..], &0x5678u32.to_le_bytes()[..]));
}
