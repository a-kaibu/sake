//! システムのイメージ一覧。

use proptest::prelude::*;
use sake_winapi::args::DataLength;

use super::SystemList;
use crate::imagelist::ink::{Cmd, Edit};
use crate::imagelist::world::{HANDLE, World};
use crate::sysart::ALL;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(50))]

    /// 全ての絵とそのマスクを描いた一覧を一度だけ作る。
    #[test]
    fn builds_once(side in 1..64_u32) {
        let mut world = World::default();
        let first = drive(&mut world, side);
        prop_assert_eq!(first, Ok(HANDLE));
        let edits = world.ran.iter().flatten().filter(|command| matches!(command, Cmd::Edit { edit: Edit::Art(..) | Edit::ArtMask(..), .. })).count();
        prop_assert_eq!(edits, ALL.len().saturating_mul(2));
        let runs = world.ran.len();
        prop_assert_eq!(drive(&mut world, side), Ok(HANDLE));
        prop_assert_eq!(world.ran.len(), runs);
    }
}

fn drive(world: &mut World, side: u32) -> Result<u32, sake_winapi::step::Halt> {
    world.drive::<SystemList>((DataLength(side),)).map(|answer| answer.value)
}
