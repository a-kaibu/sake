//! 全ての旗の頭の形の証明 (`volume_of`)。

use super::{ManyForms, Volume, volume_of};

/// 形は 1・2・4 の旗だけで決まり、二つ以上は拒む。
#[kani::proof]
#[kani::unwind(1)]
fn final_path_forms() {
    let flags: u32 = kani::any();
    let expected = match flags & 7 {
        0 => Ok(Some(Volume::Dos)),
        1 | 2 => Ok(None),
        4 => Ok(Some(Volume::None)),
        _ => Err(ManyForms),
    };
    assert_eq!(volume_of(flags), expected);
}
