//! シーンの出入りの証明。

use super::{Turn, scene};

/// シーンの出入り: 四つの組で、答えが DD_OK なのは中と外が変わるときだけで、断っても状態は変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_scenes_open_and_close() {
    let (inside, begin): (bool, bool) = kani::any();
    let (after, answer) = scene(inside, if begin { Turn::Begin } else { Turn::End });
    assert_eq!(after, begin);
    assert_eq!(answer, if inside != begin { 0 } else if begin { 0x8876_02f8 } else { 0x8876_02f9 });
}
