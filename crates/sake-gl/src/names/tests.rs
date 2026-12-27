//! 決まった入力と性質で確かめる。

use super::*;

macro_rules! round_trips {
    ($($name:ident),+) => {
        $(
            assert!($name::ALL.iter().all(|value| $name::new(value.word()) == Some(*value)));
            let words = (0..=0x2000).filter(|word| $name::new(*word).is_some()).count();
            assert_eq!(words, $name::ALL.len(), stringify!($name));
        )+
    };
}

#[test]
fn words_name_their_values() {
    round_trips!(Primitive, Compare, StencilOp, SourceFactor, DestFactor, LogicOp, Face, Winding, PolygonMode, Shade, MatrixMode, HintTarget, HintMode, Side);
    assert_eq!(Compare::new(u32::MAX), None);
}
