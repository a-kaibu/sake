//! セグメントのレジスタへの読み込みの試験。

use proptest::prelude::*;

use super::*;

const ALL: [SegReg; 6] = [SegReg::Es, SegReg::Cs, SegReg::Ss, SegReg::Ds, SegReg::Fs, SegReg::Gs];

proptest! {
    /// CS は実行できるもの、SS は書けるものだけを受け、他はどちらも受ける。何も指さないセレクターは CS と SS の外だけ。
    #[test]
    fn a_register_takes_only_its_kind(reg in prop::sample::select(&ALL[..]), selector: u16, base: u32, last: u32, code: bool) {
        let usage = if code { Usage::Code } else { Usage::Data };
        let taken = loaded(reg, selector, Some(Descriptor { base, last, usage }));
        let fits = match reg {
            SegReg::Cs => code,
            SegReg::Ss => !code,
            SegReg::Es | SegReg::Ds | SegReg::Fs | SegReg::Gs => true,
        };
        prop_assert_eq!(taken.is_ok(), fits);
        if let Ok(segment) = taken {
            prop_assert_eq!((segment.selector, segment.base, segment.limit), (selector, base, last));
        }
        let empty = loaded(reg, selector, None);
        prop_assert_eq!(empty.is_ok(), selector < 4 && !matches!(reg, SegReg::Cs | SegReg::Ss));
        if let Ok(segment) = empty {
            prop_assert_eq!(segment.rights, Rights::Unusable);
        }
    }
}
