use proptest::prelude::*;

use super::*;
use crate::userns::Global;
use crate::userns::table::{Credentials, Users};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 名前空間を `depth` 重ね、それぞれに `born` 個のプロセスを作る。各名前空間の番号は、その中と子孫で生まれた順の 1 始まり。
    #[test]
    fn numbers_are_counted_in_every_ancestor(depth in 1_usize..5, born in 1_usize..5) {
        let mut spaces = Spaces::default();
        let (mut parent, mut next) = (2_u32, 3_u32);
        // 小さなモデル: 名前空間ごとの、生まれた順の番号の並び。
        let mut model: Vec<(u32, Vec<u32>)> = Vec::new();
        for _ in 0..depth {
            prop_assert_eq!(spaces.create(parent, Place::INITIAL), Ok(()));
            prop_assert_eq!(spaces.create(parent, Place::INITIAL), Err(Errno::Invalid));
            prop_assert_eq!(spaces.number_for_children(parent), Err(Errno::NoEntry));
            prop_assert_eq!(spaces.may_spawn_thread(parent), Err(Errno::Invalid));
            let first = next;
            model.push((first, Vec::new()));
            for at in 0..born {
                prop_assert_eq!(spaces.may_fork(parent), Ok(()));
                spaces.fork(Fork { parent: if at == 0 { parent } else { first }, child: next });
                for (_, held) in &mut model {
                    held.push(next);
                }
                next = next.saturating_add(1);
            }
            prop_assert_eq!(spaces.number_for_children(parent), Ok(spaces.number(first)));
            prop_assert_eq!(spaces.leads(first), spaces.number(first));
            parent = first;
        }
        for (reader, held) in &model {
            prop_assert_eq!(spaces.reaper(*reader), Some(*reader));
            for global in 2..next {
                let local = held.iter().position(|&each| each == global).map_or(0, |at| at.saturating_add(1));
                let local = u32::try_from(local).map_err(|error| TestCaseError::fail(error.to_string()))?;
                prop_assert_eq!(spaces.view(*reader).shown(global).number(), local);
                prop_assert_eq!(spaces.view(*reader).sees(global), local != 0);
                if local != 0 {
                    prop_assert_eq!(spaces.view(*reader).global(Named::new(local)), Some(global));
                }
            }
            prop_assert_eq!(spaces.view(2).shown(*reader).number(), *reader);
            prop_assert_eq!(spaces.view(2).global(Named::new(*reader)), Some(*reader));
        }
    }

    /// 番号 1 が終わると、中と子孫の全てを返し、もう何も生まれない。
    #[test]
    fn a_space_closes_with_its_first_process(extra in 0_u32..5, nested: bool) {
        let mut spaces = Spaces::default();
        prop_assert_eq!(spaces.create(2, Place::INITIAL), Ok(()));
        spaces.fork(Fork { parent: 2, child: 3 });
        let mut inside = Vec::new();
        for child in 4..4_u32.saturating_add(extra) {
            spaces.spawn_thread(Fork { parent: 3, child });
            inside.push(child);
        }
        if nested {
            prop_assert_eq!(spaces.create(3, Place::INITIAL), Ok(()));
            spaces.fork(Fork { parent: 3, child: 20 });
            inside.push(20);
        }
        prop_assert_eq!(spaces.close(3), inside);
        prop_assert_eq!(spaces.may_fork(2), Err(Errno::NoMemory));
    }

    /// `setns` は子孫にだけ入れる。番号の替わりと終わりは所属を移す。
    #[test]
    fn only_descendants_can_be_joined(child in 3_u32..100) {
        let mut spaces = Spaces::default();
        prop_assert_eq!(spaces.create(2, Place::INITIAL), Ok(()));
        spaces.fork(Fork { parent: 2, child });
        let number = spaces.number(child);
        prop_assert_eq!(spaces.number_for_children(2), Ok(number));
        prop_assert_eq!(number.and_then(|number| spaces.owner_numbered(number)), Some(Place::INITIAL));
        prop_assert_eq!(spaces.join(child, None), Err(Errno::Invalid));
        prop_assert_eq!(spaces.join(2, None), Ok(()));
        prop_assert_eq!(spaces.number_for_children(2), Ok(None));
        prop_assert_eq!(spaces.join(2, number), Ok(()));
        prop_assert_eq!(spaces.join(2, Some(1)), Err(Errno::Invalid));
        spaces.renumber(Renumbering { from: child, to: 200 });
        prop_assert_eq!(spaces.number(200), number);
        spaces.forget(200);
        prop_assert_eq!(spaces.number(200), None);
    }

    /// 0 と負が番号でない引数は、正の番号だけを訳す。
    #[test]
    fn special_numbers_pass_through(special in i32::MIN..=0_i32, child in 3_u32..100) {
        let mut spaces = Spaces::default();
        prop_assert_eq!(spaces.create(2, Place::INITIAL), Ok(()));
        spaces.fork(Fork { parent: 2, child });
        let view = spaces.view(child);
        let special = special.cast_unsigned();
        prop_assert_eq!(view.global_or_special(Named::new(special)), Some(special));
        prop_assert_eq!(view.global_or_special(Named::new(1)), Some(child));
        prop_assert_eq!(view.global_or_special(Named::new(2)), None);
    }

    /// `clone` の作る名前空間は子だけを入れる。親は子の親の名前空間を見られるが、子からは見えない。
    #[test]
    fn a_cloned_namespace_leaves_the_parent_alone(after in 0_u32..4) {
        let mut spaces = Spaces::default();
        prop_assert_eq!(spaces.fork_apart(Fork { parent: 2, child: 3 }, Place::INITIAL), Ok(()));
        prop_assert_eq!(spaces.number_for_children(2), Ok(None));
        prop_assert_eq!((spaces.view(3).shown(3).number(), spaces.leads(3)), (1, spaces.number(3)));
        for child in 4..4_u32.saturating_add(after) {
            spaces.fork(Fork { parent: 2, child });
            prop_assert_eq!(spaces.view(3).sees(child), false);
        }
        let made = spaces.number(3).ok_or_else(|| TestCaseError::fail("名前空間が無い"))?;
        let asked = |reader| ParentAsked { reader, number: made };
        prop_assert_eq!((spaces.parent_seen(asked(2)), spaces.parent_seen(asked(3))), (Some(crate::namespace::PidSpace::Initial), None));
        let mut users = Users::default();
        prop_assert_eq!(users.create(3, Credentials { user: Global::new(1000), group: Global::new(1000) }), Ok(()));
        let owner = users.place(3);
        prop_assert_ne!(owner, Place::INITIAL);
        spaces.adopt_owner(3, owner);
        prop_assert_eq!(spaces.owner_numbered(made), Some(owner));
        prop_assert_eq!((spaces.may_join(2, Some(made)), spaces.may_join(3, None)), (Ok(()), Err(Errno::Invalid)));
    }
}
