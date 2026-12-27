//! DPI を指定する寸法の関数の性質。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Bool32, Flags, Index, Number};
use sake_winapi::guest::{Guest, Va};

use super::{is_nonclient, known_index, shares_nonclient, Framing, System, Templates, adjust, parameters, system_metric};

/// RECT と構造の番地。
const AT: u32 = 0x5000;

fn guest(memory: &mut BTreeMap<u32, u8>) -> Guest<'_> {
    Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)))
}

fn memory(words: &[u32]) -> BTreeMap<u32, u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).zip(AT..).map(|(byte, at)| (at, byte)).collect()
}

fn word(memory: &BTreeMap<u32, u8>, at: u32) -> u32 {
    let bytes = [0u32, 1, 2, 3].map(|back| memory.get(&AT.saturating_add(at.saturating_mul(4)).saturating_add(back)).copied().expect("書いた所"));
    u32::from_le_bytes(bytes)
}

proptest! {
    #[test]
    fn a_metric_that_does_not_scale_is_the_screen_value(dpi in 1u32..480) {
        let system = || System { lookup: 1024u32, value: |screen: u32, _| Some(screen) };
        prop_assert_eq!(system_metric(system(), (Index(0), Number(dpi))).expect("測った DPI").value, 1024);
        prop_assert_eq!(system_metric(system(), (Index(97), Number(dpi))).expect("番号の外").value, 0);
    }

    #[test]
    fn the_window_holds_the_client_at_every_dpi(dpi in 1u32..480, menu in any::<bool>()) {
        let mut bytes = memory(&[100, 100, 300, 200]);
        let arguments = (Va::new(AT), Flags(0x00CF_0000), Bool32(u32::from(menu)), Flags(0), Number(dpi));
        let answer = adjust(Framing { subsystem_major: 6, guest: guest(&mut bytes) }, arguments).expect("測った様式");
        prop_assert_eq!(answer.value, 1);
        let (left, top) = (word(&bytes, 0).cast_signed(), word(&bytes, 1).cast_signed());
        let (right, bottom) = (word(&bytes, 2).cast_signed(), word(&bytes, 3).cast_signed());
        prop_assert!(left < 100 && top < left);
        prop_assert_eq!(right.saturating_add(left), 400);
        prop_assert!(bottom > 200);
    }

    #[test]
    fn the_icon_title_font_grows_with_the_dpi(dpi in 1u32..480) {
        let template = [0u32; 23];
        let templates = Templates { nonclient: &template, icon_title: &template, icon: &template };
        let mut bytes = memory(&template);
        let answer = parameters(templates, guest(&mut bytes), (Flags(0x1F), Number(92), Va::new(AT), Number(dpi))).expect("測った大きさ");
        prop_assert_eq!(answer.value, 1);
        let height = word(&bytes, 0).cast_signed();
        prop_assert!((-60..=0).contains(&height));
    }
}

proptest! {
    #[test]
    fn indices_up_to_the_table_end_and_negative_ones_are_known(index in any::<u32>()) {
        let known = known_index(index);
        prop_assert_eq!(known, !(97..=0x7FFF_FFFF).contains(&index));
    }

    #[test]
    fn only_the_caption_button_at_another_dpi_shares_the_nonclient_preparation(index in any::<u32>(), dpi in any::<u32>()) {
        let shares = shares_nonclient(Index(index), Number(dpi));
        prop_assert_eq!(shares, index == 30 && dpi != 0 && dpi != 96);
        let nonclient = is_nonclient(index);
        prop_assert_eq!(nonclient, index == 0x29);
    }
}
