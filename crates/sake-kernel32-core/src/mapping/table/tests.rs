//! 写像の表の性質。

use kome::{BackingId, InstanceId};
use proptest::prelude::*;
use sake_winapi::guest::sole_process;
use std::num::NonZeroU32;

use super::Mappings;
use crate::mapping::New;
use crate::sync::SectionProtect;

/// 写像への一手。
#[derive(Clone, Copy, Debug)]
enum Act {
    Add,
    Remove,
    Close,
}

proptest! {
    /// 写像は、ハンドルが開いているか見え方が残る間だけ表にあり、最後の一つが無くなった一手が実体を返す。ファイルの
    /// 写像の大きさは、表に残るものの最も大きいもの。
    #[test]
    fn a_section_lives_while_it_is_used(lens in prop::collection::vec((1u32..100, 0u8..3), 1..5), acts in prop::collection::vec((0usize..5, prop::sample::select(vec![Act::Add, Act::Remove, Act::Close])), 0..40)) {
        let mut table = Mappings::default();
        let mut model = Vec::new();
        for (number, &(len, file)) in (0u32..).zip(&lens) {
            let backing = BackingId::saved(number, NonZeroU32::MIN, InstanceId::new(1));
            let new = New { backing, len, protect: SectionProtect::ReadWrite, reserve: false };
            let key = table.insert(new, sole_process(), Some(file)).map_err(TestCaseError::fail)?;
            model.push((key, backing, 0u32, true));
        }
        for (at, act) in acts {
            let Some((key, backing, views, open)) = model.get_mut(at) else { continue };
            let alive = *open || *views > 0;
            let answer = match act {
                Act::Add => table.view_added(*key).map(|()| None),
                Act::Remove => table.view_removed(*key),
                Act::Close => table.handles_closed(*key),
            };
            let possible = alive && (!matches!(act, Act::Remove) || *views > 0);
            prop_assert_eq!(answer.is_ok(), possible);
            if possible {
                match act {
                    Act::Add => *views = views.saturating_add(1),
                    Act::Remove => *views = views.saturating_sub(1),
                    Act::Close => *open = false,
                }
                let gone = !*open && *views == 0;
                let released = answer.ok().flatten().map(|unused| unused.backing);
                prop_assert_eq!(released, gone.then_some(*backing));
            }
            prop_assert_eq!(table.get(*key).map(|section| section.views), (*open || *views > 0).then_some(*views));
        }
        for file in 0u8..3 {
            let living = lens.iter().zip(&model).filter(|((_, on), (_, _, views, open))| *on == file && (*open || *views > 0));
            prop_assert_eq!(table.largest_on(&file), living.map(|((len, _), _)| *len).max());
        }
    }
}

proptest! {
    /// 道筋ごとに、最後に覚えた像の基底を返す。
    #[test]
    fn the_last_image_base_of_a_path_is_kept(bases in prop::collection::vec((0u8..4, any::<u32>()), 0..12), asked in 0u8..4) {
        let mut table: Mappings<u8> = Mappings::default();
        for (path, base) in &bases {
            table.remember_base(*path, *base);
        }
        prop_assert_eq!(table.image_base(&asked), bases.iter().rev().find(|(path, _)| *path == asked).map(|(_, base)| *base));
    }
}
