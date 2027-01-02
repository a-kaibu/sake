use proptest::prelude::*;
use sake_winapi::alloc::Blocks;
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;

use super::{Asked, Plan, planned};
use crate::rework::sole::{FILE, SoleFile};

proptest! {
    /// 読み書きできるバッファがあれば、今の位置から始める。
    #[test]
    fn starts_at_the_position(len in 1_u32..256, position in 0_u64..4096, reading in any::<bool>()) {
        let mut sole = SoleFile::new(vec![0; 16]);
        let key = sole.key;
        sole.files.seek(key, position);
        let buffer = sole.take(len, true).unwrap().unwrap();
        let plan = planned(&mut sole, Asked { handle: FILE, buffer: Va::new(buffer), len }, reading);
        prop_assert_eq!(plan, Ok(Plan::File { file: key, offset: position }));
    }

    /// 長さ 0 はバッファを見ない。長さがあって読み込み先に触れなければ断る。
    #[test]
    fn looks_at_the_buffer_only_with_a_length(len in 1_u32..256) {
        let mut sole = SoleFile::new(vec![0; 16]);
        let asked = Asked { handle: FILE, buffer: Va::new(0), len: 0 };
        prop_assert_eq!(planned(&mut sole, asked, true), Ok(Plan::Empty));
        let plan = planned(&mut sole, Asked { len, ..asked }, true).unwrap();
        prop_assert!(matches!(plan, Plan::Refused(_)));
    }

    /// 無いハンドルは断る。
    #[test]
    fn refuses_a_wrong_handle(handle in 8_u32..0x1000, len in 0_u32..64, reading in any::<bool>()) {
        let mut sole = SoleFile::new(Vec::new());
        let asked = Asked { handle: Handle(handle), buffer: Va::new(0), len };
        prop_assert_eq!(planned(&mut sole, asked, reading), Ok(Plan::Refused(WinError::INVALID_HANDLE)));
    }
}
