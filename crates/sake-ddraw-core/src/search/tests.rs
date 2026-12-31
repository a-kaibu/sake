use proptest::prelude::*;
use sake_save::{read, write};

use super::creatable::{Creatable, FORMAT_ROUNDS, TRIED};
use super::{Search, request::answers};
use crate::cover::calls::handlers::MODES;
use crate::creation::{DDSD_PIXELFORMAT, SIZED};
use crate::faces::DrawVersion;
use crate::planning::formats::DDPF_RGB;
use crate::wire::SurfaceDesc;

fn start(flags: u32) -> Creatable {
    let mut asked = SurfaceDesc { flags, ..SurfaceDesc::default() };
    asked.format.flags = DDPF_RGB;
    Creatable::new(asked, 1, DrawVersion::Seventh, false)
}

/// 大きさも形式も無い記述は、表示モードの大きさごとに、四つの形式を決まった回数ずつ試す。途中のどこで書いて読んでも
/// 続きは同じで、書いたものの長さは残りの数によらない。
#[test]
fn the_walk_is_a_position() {
    let mut walk = start(DDSD_PIXELFORMAT);
    let long = write(&walk).len() + 8;
    for (width, height, _) in MODES {
        for _ in 0..FORMAT_ROUNDS {
            for format in &TRIED {
                let bytes = write(&walk);
                assert!(bytes.len() <= long);
                walk = read(&bytes).unwrap();
                let desc = walk.tried().unwrap();
                assert_eq!((desc.width, desc.height, desc.format.bits), (*width, *height, format.bits));
                walk.step();
            }
        }
    }
    assert_eq!(walk.tried(), None);
}

/// 大きさのある記述で、形式を替えないものは、その記述だけを一回試す。
#[test]
fn a_sized_desc_is_tried_once() {
    let mut walk = start(SIZED);
    assert_eq!(walk.tried(), Some(walk.asked));
    walk.step();
    assert_eq!(walk.tried(), None);
}

proptest! {
    /// 受ける旗の組は四つで、どの記述も自分に合う (転送先のキーとオーバレイのキーの旗が無ければ)。
    #[test]
    fn searches_and_answers(flags in any::<u32>(), held in 0_u32..0x2000, width in any::<u32>()) {
        let known = matches!(flags, 0x11 | 0x12 | 0x14 | 0x0a);
        let found = Search::of_flags(flags);
        prop_assert_eq!(found.is_some(), known);
        let desc = SurfaceDesc { flags: held, width, ..SurfaceDesc::default() };
        prop_assert!(answers(&desc, &desc));
        let refused = Search::Match.accepts(&desc);
        prop_assert_eq!(refused.is_err(), held & 0x800 != 0 || crate::creation::half_sized(held));
    }
}
