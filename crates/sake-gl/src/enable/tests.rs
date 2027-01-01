//! 決まった入力と性質で確かめる。

use super::{Cap, Enables, Group, Mask};

#[test]
fn caps_have_one_group() {
    for cap in Cap::ALL {
        assert_eq!(Cap::new(cap.word()), Some(*cap));
        let Some(group) = cap.group() else {
            assert_eq!(*cap, Cap::VertexProgramTwoSide);
            continue;
        };
        assert_eq!((0..32).filter(|bit| Mask(1 << bit).has(group)).count(), 1);
        assert!(!Mask(0).has(group) && group != Group::Enable);
    }
    assert_eq!(Cap::new(0x8074), None);
    assert_eq!([false, true].map(|exact| Cap::offered(0x8643, exact)), [None, Some(Cap::VertexProgramTwoSide)]);
    assert_eq!(Cap::offered(0xb50, false), Some(Cap::Lighting));
    assert_eq!([false, true].map(|exact| Cap::offered(0x809d, exact)), [None, Some(Cap::Multisample)]);
}

#[test]
fn the_last_evaluator_stays() {
    for (first, second) in [(Cap::Map1Color4, Cap::Map1Vertex4), (Cap::Map2Color4, Cap::Map2Vertex4)] {
        let mut enables = Enables(0);
        enables.switch(first, true);
        enables.switch(first, false);
        assert!(enables.has(first));
        enables.switch(second, true);
        enables.switch(first, false);
        enables.switch(second, false);
        assert_eq!([first, second].map(|cap| enables.has(cap)), [false, true]);
        // 戻すときは全て切れる。
        enables.restore(Enables(0), Enables::restored(Mask(0x1_0000)));
        assert_eq!(enables, Enables(0));
    }
}

#[test]
fn each_cap_is_its_own_switch() {
    assert!(Cap::ALL.iter().all(|cap| Enables::default().has(*cap) == matches!(*cap, Cap::Dither | Cap::Multisample)));
    for cap in Cap::ALL {
        let mut enables = Enables(0);
        enables.set(*cap, true);
        assert!(Cap::ALL.iter().all(|other| enables.has(*other) == (other == cap)));
        enables.set(*cap, false);
        assert_eq!(enables, Enables(0));
    }
}

#[test]
fn pops_restore_the_caps_of_the_mask() {
    let mut saved = Enables(0);
    saved.set(Cap::Fog, true);
    saved.set(Cap::Blend, true);
    let mut now = Enables::default();
    now.restore(saved, Enables::restored(Mask(0x80)));
    assert!(now.has(Cap::Fog) && now.has(Cap::Dither) && !now.has(Cap::Blend));
    now.restore(saved, Enables::restored(Mask(0x2000)));
    assert_eq!(now, saved);
    for (mask, on) in [(0x8, true), (0x10, true), (0x4, false)] {
        saved.set(Cap::PolygonStipple, true);
        now.set(Cap::PolygonStipple, false);
        now.restore(saved, Enables::restored(Mask(mask)));
        assert_eq!(now.has(Cap::PolygonStipple), on);
    }
}
