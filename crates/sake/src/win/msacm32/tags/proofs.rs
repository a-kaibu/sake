//! 形式の種類の聞き方の証明。Windows 実機との照合は guest/acmadmin.c の縦断試験。

use super::{Query, full, query};
use crate::win::msacm32::needs::Text;

/// 旗は 0・1・2 だけが聞き方で、ACM_FORMATTAGDETAILSF_QUERYMASK の外にビットがあれば MMSYSERR_INVALFLAG、中の他の値は MMSYSERR_NOTSUPPORTED。
#[kani::proof]
#[kani::unwind(1)]
fn acm_tag_queries() {
    let flags: u32 = kani::any();
    let expected = match flags {
        0 => Ok(Query::Index),
        1 => Ok(Query::Tag),
        2 => Ok(Query::Largest),
        _ => Err(if flags & !0xF == 0 { 8 } else { 10 }),
    };
    assert_eq!(query(flags), expected);
    assert_eq!((full(Text::Ansi), full(Text::Wide)), (72, 120));
}
