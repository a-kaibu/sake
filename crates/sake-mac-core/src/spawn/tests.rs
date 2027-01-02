use crate::usage::Usage;
use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn actions_keep_what_they_put(pairs: Vec<(i32, i32)>, asked in 0i32..8) {
        let actions = FileActions(pairs.iter().map(|&(from, to)| Duplicate { from, to: to % 8 }).collect());
        prop_assert_eq!(actions.puts(asked), pairs.iter().any(|&(_, to)| to % 8 == asked));
    }

    #[test]
    fn objects_are_kept_by_address(steps in prop::collection::vec((0u64..4, prop::option::of(0u16..3)), 0..30)) {
        let mut objects = Objects::default();
        let mut model: Vec<(u64, u16)> = Vec::new();
        for (at, step) in steps {
            let known = model.iter().position(|(known, _)| *known == at);
            if let Some(flags) = step {
                objects.put(at, Object::Attributes(Attributes { flags, ..Attributes::default() }));
                if let Some(found) = known {
                    model.remove(found);
                }
                model.push((at, flags));
            } else {
                prop_assert_eq!(objects.remove(at), known.is_some());
                if let Some(found) = known {
                    model.remove(found);
                }
            }
            let held = objects.get_mut(at).map(|object| object.clone());
            let expected = model.iter().find(|(known, _)| *known == at).map(|&(_, flags)| Object::Attributes(Attributes { flags, ..Attributes::default() }));
            prop_assert_eq!(held, expected);
        }
    }

    #[test]
    fn statuses_are_written_as_on_macos(code: u8, number in 1u8..32) {
        prop_assert_eq!(Status::Exited(code).word(), u32::from(code) * 256);
        prop_assert_eq!(Status::Signaled(number).word(), u32::from(number));
    }

    #[test]
    fn children_are_reaped_once(made in 1u32..6, ended in prop::collection::vec((1u32..8, any::<u8>()), 0..8), asked in prop::option::of(1u32..8)) {
        let mut children = Children::default();
        for child in 1..=made {
            children.add(child);
        }
        for &(child, code) in &ended {
            children.end(child, Status::Exited(code), Usage { user: u64::from(code), ..Usage::default() });
        }
        let over = |child: u32| ended.iter().rev().find(|(known, _)| *known == child).map(|&(_, code)| (Status::Exited(code), Usage { user: u64::from(code), ..Usage::default() }));
        let matching: Vec<u32> = (1..=made).filter(|child| asked.is_none_or(|asked| asked == *child)).collect();
        let first = matching.iter().copied().find_map(|child| over(child).map(|(status, usage)| Waited::Reaped { child, status, usage }));
        let expected = first.unwrap_or(if matching.is_empty() { Waited::NoChild } else { Waited::Running });
        for child in 0..8 {
            prop_assert_eq!(children.holds(child), (1..=made).contains(&child));
        }
        let got = children.reap(asked);
        prop_assert_eq!(got, expected);
        if let Waited::Reaped { child, .. } = got {
            prop_assert_eq!(children.reap(Some(child)), Waited::NoChild);
        }
    }
}
