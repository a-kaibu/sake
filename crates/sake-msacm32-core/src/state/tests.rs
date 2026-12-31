//! 状態の型の性質。

use sake_winapi::word::Word;
use proptest::prelude::*;

use super::handles::{Handles, Head, Pair, Pick, Want, id};
use super::{Added, Begun, Buffers, Candidate, OpenOwn, OwnFlow, Tag};
use crate::builtin::{AcmDriver, Place};
use crate::host::Object;
use crate::metrics::Subject;
use crate::script::Whom;

proptest! {
    #[test]
    fn prop_the_largest_size_of_a_known_tag(sizes in proptest::collection::vec((0_u32..4, 0_u32..100), 0..6), asked in 0_u32..4) {
        let tags: Vec<Tag> = sizes.iter().map(|&(tag, size)| Tag { tag, size }).collect();
        let added = Added { whom: Whom { procedure: 0, module: 0, owner: 0, instance: 0, width: Word::Narrow }, global: false, support: 0, tags };
        let known = sizes.iter().filter(|(tag, _)| *tag == asked).map(|(_, size)| *size).max();
        prop_assert_eq!(added.handles(asked), known.is_some());
        prop_assert_eq!(added.size(Some(asked)), known);
        prop_assert_eq!(added.size(None), sizes.iter().map(|(_, size)| *size).max());
    }
}

/// 足した駆動部の模型: 番号と、全てのプロセスのものかと、種類。
type Model = Vec<(u32, bool, u32)>;

fn whom_of(serial: u32) -> Whom {
    Whom { procedure: serial, module: serial, owner: 0, instance: serial, width: Word::Narrow }
}

fn serials(model: &Model, global: bool) -> Vec<u32> {
    let mut found: Vec<u32> = model.iter().filter(|(_, one, _)| *one == global).map(|(serial, ..)| *serial).collect();
    if !global {
        found.reverse();
    }
    found
}

proptest! {
    #[test]
    fn prop_the_registry_follows_its_model(steps in proptest::collection::vec((any::<bool>(), 0_u32..4, any::<bool>()), 0..8), tag in 0_u32..4, pick in any::<prop::sample::Index>()) {
        let mut handles = Handles::default();
        let mut model = Model::new();
        for (serial, &(global, kind, gone)) in (0_u32..).zip(&steps) {
            handles.enlist(serial, Added { whom: whom_of(serial), global, support: kind, tags: vec![Tag { tag: kind, size: serial }] });
            model.push((serial, global, kind));
            if gone {
                let dropped = model.remove(pick.index(model.len())).0;
                handles.dismiss(dropped);
            }
        }
        prop_assert_eq!(handles.keeps_drivers(), !model.is_empty());
        for global in [false, true] {
            let listed: Vec<u32> = handles.roster(global).iter().map(|(serial, _)| *serial).collect();
            prop_assert_eq!(&listed, &serials(&model, global));
            let ids: Vec<u32> = listed.iter().filter_map(|&serial| id(serial)).collect();
            let own_ids: Vec<u32> = handles.own_ids(global).iter().map(|(id, _)| *id).collect();
            prop_assert_eq!(own_ids, ids);
            let both = handles.both(global, Pair { from: tag, to: Some(tag) });
            let open = handles.openers(global, Want { tag, kind: u32::MAX });
            let expected: Vec<u32> = listed.iter().copied().filter(|serial| model.iter().any(|one| one.0 == *serial && one.2 == tag)).collect();
            prop_assert_eq!(both.iter().map(|(serial, _)| *serial).collect::<Vec<_>>(), expected.clone());
            let built: Vec<Candidate> = expected.iter().filter(|_| tag != 0).map(|&serial| Candidate::Own { serial, whom: whom_of(serial) }).collect();
            prop_assert_eq!(open, built);
        }
        prop_assert_eq!(handles.everyone().len(), model.len());
        let largest = model.iter().filter(|one| one.2 == tag).map(|one| one.0).max();
        prop_assert_eq!(handles.own_largest(Some(tag)), largest);
        let known = model.iter().any(|one| one.2 == tag);
        match handles.describer(tag) {
            Pick::Own(whom) => prop_assert!(model.iter().any(|one| one.0 == whom.procedure && one.2 == tag)),
            Pick::Other => prop_assert!(!model.iter().any(|one| one.1 && one.2 == tag) && (Place::handled(tag) || !known)),
        }
        if let Pick::Own(whom) = handles.largest_describer(tag) {
            prop_assert!(model.iter().any(|one| one.0 == whom.procedure));
        }
        if let Some(&(serial, global, _)) = model.first() {
            let listed = id(serial).unwrap();
            let opened = handles.issue_open().unwrap();
            let flow = handles.issue_stream().unwrap();
            prop_assert_ne!(handles.issue_open().unwrap(), opened);
            handles.opened_own.insert(opened, OpenOwn { serial, whom: whom_of(serial) });
            let mut own = OwnFlow::new(Begun { serial, whom: whom_of(serial), at: 0, owned: false });
            let buffers = Buffers { source: 1, given: 2, target: 3, room: 4 };
            own.prepared.insert(8, buffers);
            handles.flows.insert(flow, own);
            for object in [listed, opened, flow] {
                prop_assert_eq!(handles.own_behind(object), Some(serial));
                prop_assert_eq!(handles.own_id(object), Some(listed));
                let facts = handles.own_facts(object).unwrap();
                prop_assert_eq!(facts.priority > Place::count(), global);
                prop_assert_eq!(facts.largest, serial);
            }
            prop_assert_eq!(handles.own_listed(listed), Some(serial));
            prop_assert_eq!(handles.own_listed(opened), None);
            prop_assert!(handles.own_named(opened).is_some());
            prop_assert_eq!(handles.own_opened(opened), Some(whom_of(serial)));
            prop_assert_eq!(handles.own_subject(listed), Some(Subject::Listed));
            prop_assert_eq!(handles.own_subject(opened), Some(Subject::Opened));
            prop_assert_eq!(handles.own_subject(flow), Some(Subject::Stream));
            prop_assert!(handles.streaming(flow) && handles.holds_header(flow));
            prop_assert_eq!(handles.prepared(Head { handle: flow, at: 8 }), Some(buffers));
            prop_assert_eq!(handles.prepared(Head { handle: flow, at: 9 }), None);
        }
        let built_in = Object::Driver.handle(0).unwrap();
        let driver = Object::Open.handle(100).unwrap();
        prop_assert!(handles.named(built_in).is_some());
        prop_assert!(handles.opened(driver).is_none());
        handles.open.insert(driver, Place(0));
        prop_assert_eq!(handles.behind(driver), Some(Place(0)));
        prop_assert_eq!(handles.opened(driver).map(AcmDriver::support), Place(0).driver().map(AcmDriver::support));
        prop_assert_eq!(handles.subject(driver), Some((Subject::Opened, Some(Place(0)))));
        prop_assert_eq!(handles.subject(0), Some((Subject::All, None)));
        prop_assert!(!handles.streaming(driver));
    }
}
