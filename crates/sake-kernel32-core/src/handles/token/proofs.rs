//! トークンの権利と水準の、全ての求めた値についての性質。

use super::{Level, Rights};

/// 番号は 0 から 3 だけが水準で、番号と水準は一対一。
#[kani::proof]
#[kani::unwind(1)]
fn handle_token_levels() {
    let number: u32 = kani::any();
    let level = Level::from_number(number);
    assert_eq!(level.is_some(), number < 4);
    if let Some(level) = level {
        assert_eq!(level.number(), number);
    }
}

/// 読み替えた権利に総称の権利は残らず、問う・複製する・特権を変える権利は、求めた旗か総称の権利から出る。
#[kani::proof]
#[kani::unwind(1)]
fn handle_token_rights() {
    let asked: u32 = kani::any();
    let rights = Rights::granted(asked);
    assert_eq!(Rights::granted(rights.bits()), rights);
    assert_eq!(rights.query(), asked & 0x9200_0008 != 0);
    assert_eq!(rights.duplicate(), asked & 0x9200_0002 != 0);
    assert_eq!(rights.adjust_privileges(), asked & 0x5200_0020 != 0);
}
