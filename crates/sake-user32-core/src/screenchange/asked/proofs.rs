//! 画面の切り替えの試し (`available`) の性質。

use sake_geom::Point;
use super::{Asked, Now, available};
use crate::cases::User32Case;

/// 求めた設定があるかの答え: 任意の DEVMODEA の欄と今の画面で、測った形だけに答える。届かない dmSize は真、途中までの dmSize は偽、
/// 真のときは求めた周波数が 1 か 64、求めた深さが 8・16・24・32 のどれか。
#[kani::proof]
#[kani::unwind(15)]
fn user_display_asked() {
    let asked = Asked {
        size: kani::any(),
        fields: kani::any(),
        bits: kani::any(),
        place: Point { x: kani::any(), y: kani::any() },
        flags: kani::any(),
        frequency: kani::any(),
    };
    let place = asked.fields & 0x0018_0000;
    match available(asked, Now((kani::any(), kani::any()))) {
        Ok(true) if asked.size <= 0x26 => {}
        Ok(true) => {
            assert!((0x7C..=0xF000).contains(&asked.size));
            assert!(asked.fields & 0x0040_0000 == 0 || matches!(asked.frequency, 1 | 64));
            assert!(asked.fields & 0x0004_0000 == 0 || matches!(asked.bits, 8 | 16 | 24 | 32));
            assert!(place != 0x0018_0000 || (asked.place.x >= 640 && asked.place.y >= 480));
        }
        Ok(false) => assert!(asked.size > 0x26 && asked.size <= 0xF000 && (asked.size >= 0x7C || place == 0x0018_0000)),
        Err(User32Case::DevModeOverMeasured) => assert!(asked.size > 0xF000),
        Err(User32Case::DevModeCutShort) => assert!(asked.size > 0x26 && asked.size < 0x7C && place != 0x0018_0000),
        Err(User32Case::OtherDevModeFields) => assert!(asked.size >= 0x7C && asked.fields & 0x7F83_FFFE != 0 || asked.flags != 0),
        Err(_) => unreachable!(),
    }
}
