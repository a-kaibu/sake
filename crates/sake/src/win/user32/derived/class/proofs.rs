//! システムのクラスの情報と、版 6 のクラスを初めて問うた最後のエラーの Kani の検証。

use super::{Known, Queries, Shape};
use crate::win::error::WinError;

const ALL: [Known; 6] = [Known::Edit, Known::ListBox, Known::Button, Known::Static, Known::ComboBox, Known::ScrollBar];

fn any() -> Known {
    let at: usize = kani::any();
    kani::assume(at < ALL.len());
    ALL[at]
}

#[kani::proof]
#[kani::unwind(1)]
fn user_known_class_bits() {
    let (left, right) = (any(), any());
    assert_eq!(left.bit().count_ones(), 1);
    assert_eq!(left.bit() == right.bit(), left == right);
}

#[kani::proof]
#[kani::unwind(1)]
fn user_known_class_shapes() {
    let class = any();
    let Shape { style, window_extra, background } = class.shape(false);
    let themed = class.shape(true);
    assert!(style & 0x4000 == 0 && themed.style & 0x4000 != 0 && background == 0);
    assert_eq!(themed.background, if class == Known::ListBox { 6 } else { 0 });
    assert_eq!((window_extra, themed.window_extra), if class == Known::ScrollBar { (0x50, 0x160) } else { (8, 4) });
}

#[kani::proof]
#[kani::unwind(1)]
fn user_class_query_errors() {
    let queries = Queries { asked: kani::any(), begun: kani::any(), focused: kani::any(), dressed: kani::any() };
    let class = any();
    let rich: bool = kani::any();
    let (after, error) = queries.ask(class.bit(), rich);
    assert_eq!(after, Queries { asked: queries.asked | class.bit(), begun: true, ..queries });
    assert_eq!(error, match (queries.asked & class.bit() != 0, queries.begun, rich || queries.focused) {
        (true, _, _) => None,
        (false, true, _) => Some(WinError::CLASS_DOES_NOT_EXIST),
        (false, false, true) => Some(WinError::MOD_NOT_FOUND),
        (false, false, false) => Some(WinError::SUCCESS),
    });
}

#[kani::proof]
#[kani::unwind(1)]
fn user_class_query_begun() {
    let queries = Queries { asked: kani::any(), begun: kani::any(), focused: kani::any(), dressed: kani::any() };
    assert_eq!(queries.begin(), Queries { begun: true, ..queries });
    assert_eq!(queries.focus(), Queries { focused: true, ..queries });
    assert_eq!(queries.dress(), (Queries { dressed: true, ..queries }, !queries.dressed));
}
