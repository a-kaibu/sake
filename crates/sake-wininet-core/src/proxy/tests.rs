use proptest::prelude::*;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{IeProxyOut, Portable};
use sake_winapi::word::{FALSE, TRUE, Word};

use super::ie_proxy_config;

/// 受け取り先の番地。
const OUT: u32 = 0x1000;

proptest! {
    /// 受け取り先の構造体の四つの欄だけを書き、後ろは触らない。
    #[test]
    fn four_fields_are_written(wide in any::<bool>()) {
        let width = if wide { Word::Wide } else { Word::Narrow };
        let size = if wide { 32 } else { 16 };
        let mut memory: sake_ordered::BTreeMap<u32, u8> = (OUT..OUT.saturating_add(40)).map(|at| (at, 0xAA)).collect();
        let answer = ie_proxy_config(Guest::sole(&mut memory), (IeProxyOut::from_slot(u64::from(OUT), width).unwrap(),)).unwrap();
        prop_assert_eq!(answer, sake_winapi::step::Answer::fail(WinError::SUCCESS, TRUE));
        let bytes = Guest::sole(&mut memory).read::<40>(Va::new(OUT)).unwrap();
        let (written, kept) = bytes.split_at(size);
        prop_assert_eq!(written.first(), Some(&1));
        prop_assert!(written.iter().skip(1).all(|byte| *byte == 0));
        prop_assert!(kept.iter().all(|byte| *byte == 0xAA));
    }

    /// NULL の受け取り先は FALSE。
    #[test]
    fn a_null_output_is_refused(wide in any::<bool>()) {
        let width = if wide { Word::Wide } else { Word::Narrow };
        let answer = ie_proxy_config(Guest::sole(&mut sake_ordered::BTreeMap::new()), (IeProxyOut::from_slot(0, width).unwrap(),)).unwrap();
        prop_assert_eq!(answer, sake_winapi::step::Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
}
