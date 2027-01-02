use proptest::prelude::*;

use super::parse::extents;
use super::places::{Asker, Place};
use super::table::{Credentials, Fork, Side, Touching, Users};
use super::*;

const OWN: Touching = Touching { actor: 10, target: 10 };
const SOMEONE: Credentials = Credentials { user: Global::new(1000), group: Global::new(1000) };

/// 利用者 1000 がプロセス 10 で作った名前空間。
fn created() -> Users {
    let mut users = Users::default();
    assert_eq!(users.create(10, SOMEONE), Ok(()));
    users
}

/// 名前空間を作って、番号 `inside` に利用者とグループを写したもの。
fn mapped(inside: u32) -> Users {
    let mut users = created();
    let line = format!("{inside} 1000 1\n");
    assert_eq!(users.write_setgroups(OWN, SOMEONE, b"deny"), Ok(()));
    assert_eq!(users.write_map(OWN, SOMEONE, Side::User, line.as_bytes()), Ok(()));
    assert_eq!(users.write_map(OWN, SOMEONE, Side::Group, line.as_bytes()), Ok(()));
    users
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn accepted_extents_never_overlap(rows in proptest::collection::vec((0_u32..40, 0_u32..40, 1_u32..6), 1..5)) {
        let lines: Vec<String> = rows.iter().map(|(first, lower, count)| format!("{first} {lower} {count}\n")).collect();
        let text = lines.concat();
        let disjoint = |pick: fn(&(u32, u32, u32)) -> u32| {
            rows.iter().enumerate().all(|(index, one)| rows.iter().skip(index.saturating_add(1)).all(|other| pick(one).saturating_add(one.2) <= pick(other) || pick(other).saturating_add(other.2) <= pick(one)))
        };
        let apart = disjoint(|row| row.0) && disjoint(|row| row.1);
        prop_assert_eq!(extents(text.as_bytes()).map(|found| found.len()), if apart { Ok(rows.len()) } else { Err(Errno::Invalid) });
    }

    #[test]
    fn an_accepted_map_points_into_the_parent(first in 0_u32..5000, lower in 998_u32..1003, count in 1_u32..3) {
        let mut users = created();
        let line = format!("{first} {lower} {count}\n");
        let answer = users.write_map(OWN, SOMEONE, Side::User, line.as_bytes());
        let wanted = if lower == 1000 && count == 1 { Ok(()) } else { Err(Errno::NotPermitted) };
        prop_assert_eq!(answer, wanted);
        let seen = users.ids(10, Side::User).seen(SOMEONE.user);
        prop_assert_eq!(seen, if wanted.is_ok() { first } else { OVERFLOW });
        // (二度は書けない)
        if wanted.is_ok() {
            prop_assert_eq!(users.write_map(OWN, SOMEONE, Side::User, line.as_bytes()), Err(Errno::NotPermitted));
        }
    }

    #[test]
    fn setgroups_only_closes_before_the_group_map(now: bool, wanted: bool, written: bool) {
        let answer = setgroups_change(Setgroups { allowed: now, groups_written: written }, wanted);
        let allowed = if wanted { now } else { !written };
        prop_assert_eq!(answer, if allowed { Ok(wanted) } else { Err(Errno::NotPermitted) });
    }

    #[test]
    fn setgroups_words(allow: bool, tail in "[ \n]{0,2}") {
        let word = if allow { "allow" } else { "deny" };
        let text = format!("{word}{tail}");
        let answer = setgroups_word(text.as_bytes());
        prop_assert_eq!(answer, if text.len() < 8 { Ok(allow) } else { Err(Errno::Invalid) });
        prop_assert_eq!(setgroups_word(b"x"), Err(Errno::Invalid));
    }

    #[test]
    fn a_joined_space_is_capable(process in 20_u32..100) {
        let mut users = created();
        let place = users.place(10);
        users.join(process, place);
        prop_assert!(users.capable(process));
        prop_assert_eq!(users.number(process), users.number(10));
        users.join(process, Place::INITIAL);
        prop_assert_eq!(users.number(process), None);
    }

    #[test]
    fn a_new_space_is_empty_and_capable(process in 2_u32..100) {
        let mut users = Users::default();
        prop_assert_eq!(users.create(process, SOMEONE), Ok(()));
        prop_assert!(users.capable(process));
        prop_assert_eq!(users.ids(process, Side::User), Ids::Mapped(None));
        prop_assert_eq!(users.ids(process, Side::User).seen(SOMEONE.user), OVERFLOW);
        // (対応の無い利用者は、さらに中へは作れない)
        prop_assert_eq!(users.create(process, SOMEONE), Err(Errno::NotPermitted));
        prop_assert_eq!(users.ids(process.saturating_add(1), Side::User), Ids::Initial);
    }

    #[test]
    fn only_mapped_owners_are_overridden(inside in 0_u32..3) {
        prop_assert_eq!(created().overridden(10), None);
        prop_assert_eq!(mapped(inside).overridden(10), Some(SOMEONE));
    }

    #[test]
    fn execution_keeps_capabilities_only_for_root(inside in 0_u32..3, child in 11_u32..20) {
        let mut users = mapped(inside);
        users.fork(Fork { parent: 10, child });
        users.execute(child, SOMEONE.user);
        prop_assert_eq!(users.capable(child), inside == 0);
        prop_assert!(users.capable(10));
    }

    #[test]
    fn a_map_is_read_from_the_parent_side(inside in 0_u32..100_000) {
        let users = mapped(inside);
        let line = format!("{inside:>10}       1000          1\n");
        prop_assert_eq!(users.read_map(OWN, Side::User), line.clone().into_bytes());
        prop_assert_eq!(users.read_map(Touching { actor: 1, target: 10 }, Side::User), line.into_bytes());
        prop_assert_eq!(users.read_map(Touching { actor: 10, target: 1 }, Side::User), INITIAL_MAP.to_vec());
    }

    #[test]
    fn a_number_comes_back_through_its_mapping(inside in 0_u32..100_000, asked in 0_u32..100_000) {
        let ids = Ids::Mapped(Some(Mapping { inside, outside: SOMEONE.user }));
        prop_assert_eq!(ids.global(asked), (asked == inside).then_some(SOMEONE.user));
        prop_assert_eq!(ids.global(inside).map(|global| ids.seen(global)), Some(inside));
        prop_assert_eq!(Ids::Initial.global(u32::MAX), None);
        prop_assert_eq!(map_line(None, ids), Vec::<u8>::new());
        let line = format!("{inside:>10} {inside:>10}          1\n");
        prop_assert_eq!(map_line(Some(Mapping { inside, outside: SOMEONE.user }), ids), line.into_bytes());
    }

    #[test]
    fn tracing_reaches_only_downwards(user in 999_u32..1003) {
        let mut users = Users::default();
        users.fork(Fork { parent: 1, child: 10 });
        users.create(10, SOMEONE).unwrap();
        let user = Global::new(user);
        let owner = user == SOMEONE.user;
        // (外の者は、持ち主なら名前空間の中へ届く)
        let down = users.reach(Asker { process: 1, user }, 10);
        prop_assert_eq!((down.peer, down.capable, down.covers()), (false, owner, owner));
        // (中の者は、外へ届かない)
        let up = users.reach(Asker { process: 10, user }, 1);
        prop_assert_eq!((up.peer, up.capable, up.covers()), (false, false, false));
        // (同じ名前空間の仲間には届く)
        users.fork(Fork { parent: 10, child: 11 });
        let sibling = users.reach(Asker { process: 10, user }, 11).covers();
        let outsiders = users.reach(Asker { process: 1, user }, 2).peer;
        prop_assert_eq!((sibling, outsiders), (true, true));
    }

    #[test]
    fn capability_reaches_only_downwards(depth in 1_u32..6) {
        let mut users = Users::default();
        let outer = Asker { process: 1, user: SOMEONE.user };
        let mut places = vec![Place::INITIAL];
        for level in 0..depth {
            let (parent, child) = (level.saturating_add(10), level.saturating_add(11));
            users.fork(Fork { parent, child });
            if level > 0 {
                users.write_setgroups(Touching { actor: parent, target: parent }, SOMEONE, b"deny").unwrap();
                for side in [Side::User, Side::Group] {
                    users.write_map(Touching { actor: parent, target: parent }, SOMEONE, side, b"1000 1000 1").unwrap();
                }
            }
            users.create(child, SOMEONE).unwrap();
            places.push(users.place(child));
        }
        let last = depth.saturating_add(10);
        let deepest = users.place(last);
        for &place in &places {
            prop_assert!(users.within(deepest, place));
            prop_assert_eq!(users.within(place, deepest), place == deepest);
            let inside = Asker { process: last, user: SOMEONE.user };
            prop_assert_eq!(users.capable_in(inside, place), place == deepest);
        }
        let stranger = Asker { process: 2, user: Global::new(1001) };
        prop_assert!(!users.capable_in(stranger, deepest));
        let root = Asker { process: 2, user: Global::new(0) };
        prop_assert!(users.capable_in(root, deepest));
        prop_assert!(users.capable_in(outer, places[1]));
        prop_assert_eq!(users.parent(deepest), places.iter().rev().nth(1).copied());
        prop_assert_eq!(users.parent(Place::INITIAL), None);
        prop_assert_eq!(users.owner_of(Place::INITIAL), Global::new(0));
        prop_assert_eq!(users.owner_of(deepest), SOMEONE.user);
        prop_assert_eq!(users.number_of(deepest).and_then(|number| users.numbered(number)), Some(deepest));
        prop_assert_eq!(users.may_create(last, SOMEONE), Err(Errno::NotPermitted));
        prop_assert_eq!(users.may_create(2, SOMEONE), Ok(()));
    }
}
