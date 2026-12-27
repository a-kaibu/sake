//! 列を足すときの LVCOLUMN の欄。
//!
//! Windows 実機 (guest/dlglist.golden): LVCF_FMT の無い列は左寄せで、書式の欄は読まない。LVCF_SUBITEM で足す位置と同じ
//! 副項目を指すと、LVCF_SUBITEM の無いときと同じに足し、副項目の文字はその列のもの。

/// LVCF_WIDTH・LVCF_TEXT。
const BASIC: u32 = 0x0006;
/// LVCF_FMT。
const FORMAT: u32 = 0x0001;
/// LVCF_SUBITEM。
const SUBITEM: u32 = 0x0008;

/// LVCOLUMN の読んだ欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 有効な欄の旗。
    pub mask: u32,
    /// 書式。
    pub format: u32,
    /// 副項目の番号。
    pub subitem: u32,
}

/// 番号 `at` に足す列の書式。測っていない旗の組と、足す位置と違う副項目は `None`。
#[must_use]
pub fn inserted_format(asked: Asked, at: u32) -> Option<u32> {
    let Asked { mask, format, subitem } = asked;
    if mask & SUBITEM != 0 && subitem != at {
        return None;
    }
    match mask & !SUBITEM {
        BASIC => Some(0),
        fields if fields == BASIC | FORMAT => Some(format),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Asked, BASIC, FORMAT, SUBITEM, inserted_format};
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn the_subitem_flag_changes_nothing_at_its_own_position(with_format: bool, format: u32, at: u32, subitem: u32) {
            let mask = if with_format { BASIC | FORMAT } else { BASIC };
            let plain = inserted_format(Asked { mask, format, subitem }, at);
            prop_assert_eq!(plain, Some(if with_format { format } else { 0 }));
            prop_assert_eq!(inserted_format(Asked { mask: mask | SUBITEM, format, subitem: at }, at), plain);
            let other = inserted_format(Asked { mask: mask | SUBITEM, format, subitem }, at);
            prop_assert_eq!(other, plain.filter(|_| subitem == at));
        }
    }
}
