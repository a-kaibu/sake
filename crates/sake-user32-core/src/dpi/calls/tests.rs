//! 意識の文脈の関数の呼び出しの列の性質。

use core::num::NonZeroU32;

use kome::{InstanceId, ThreadId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Handle, Hwnd, Number};
use sake_winapi::guest::{Guest, Va};

use super::{Aware, Awareness, DeclaredManifest, IsAware, Handles, View, awareness_of, dpi_of, enable_scaling, equal, get_thread, get_window, is_aware, set_aware, set_awareness, get_awareness, Report, set_process, set_thread, system_dpi_for_process, valid};
use sake_winapi::step::{Operation, Step};

use crate::send::Windows;

/// 番号からスレッドへの表。
struct Owned(BTreeMap<Hwnd, ThreadId>);

impl Windows for Owned {
    fn thread_of(&self, hwnd: Hwnd) -> Option<ThreadId> {
        self.0.get(&hwnd).copied()
    }
}

fn thread() -> ThreadId {
    ThreadId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

/// デスクトップ。
const DESKTOP: Hwnd = Hwnd(0x0001_0010);

fn view<'a>(awareness: &'a mut Awareness, windows: &'a Owned, next_window: u32) -> View<'a> {
    View { awareness, thread: thread(), next_window, desktop: DESKTOP, windows, input_windows: windows }
}

/// スレッドの文脈に渡す値。疑似ハンドルと、受けない値。
const ARGUMENTS: [u32; 8] = [0xFFFF_FFFF, 0xFFFF_FFFE, 0xFFFF_FFFD, 0xFFFF_FFFC, 0xFFFF_FFFB, 0x8000_6010, 0x9011, 0x1234];

proptest! {
    #[test]
    fn the_manifest_is_asked_once(aware in any::<bool>()) {
        let (mut awareness, windows) = (Awareness::default(), Owned(BTreeMap::new()));
        let asked = Aware::<IsAware>::start(view(&mut awareness, &windows, 2), ()).expect("止まらない");
        prop_assert!(matches!(asked, Step::Ask(DeclaredManifest, 0)));
        let text = aware.then(|| "<dpiAware>true</dpiAware>".to_owned());
        let Step::Done(answer) = Aware::<IsAware>::resume(view(&mut awareness, &windows, 2), 0, text).expect("測った文") else { panic!("答える") };
        let again = Aware::<IsAware>::start(view(&mut awareness, &windows, 2), ()).expect("止まらない");
        prop_assert!(matches!(again, Step::Done(second) if second.value == answer.value));
    }

    #[test]
    fn a_returned_context_restores_the_thread(first in 0..ARGUMENTS.len(), second in 0..ARGUMENTS.len()) {
        let (mut awareness, windows) = (Awareness::default(), Owned(BTreeMap::new()));
        let mut call = |raw: u32| set_thread(view(&mut awareness, &windows, 2), (Handle(raw),)).expect("止まらない").value;
        call(ARGUMENTS.get(first).copied().expect("表の中"));
        let second = ARGUMENTS.get(second).copied().expect("表の中");
        let before = get_thread(view(&mut awareness, &windows, 2), ()).expect("止まらない").value;
        let previous = set_thread(view(&mut awareness, &windows, 2), (Handle(second),)).expect("止まらない").value;
        if previous != 0 {
            set_thread(view(&mut awareness, &windows, 2), (Handle(previous),)).expect("止まらない");
        }
        let after = get_thread(view(&mut awareness, &windows, 2), ()).expect("止まらない").value;
        prop_assert_eq!(after, before);
    }

    #[test]
    fn a_window_keeps_the_context_of_its_creation(made in 0..4usize, later in 0..4usize) {
        let windows = Owned(std::iter::once((Hwnd(10), thread())).collect());
        let mut awareness = Awareness::default();
        let pick = |at: usize| ARGUMENTS.get(at).copied().expect("表の中");
        set_thread(view(&mut awareness, &windows, 10), (Handle(pick(made)),)).expect("止まらない");
        let created = get_thread(view(&mut awareness, &windows, 12), ()).expect("止まらない").value;
        set_thread(view(&mut awareness, &windows, 12), (Handle(pick(later)),)).expect("止まらない");
        let window = get_window(view(&mut awareness, &windows, 12), (Hwnd(10),)).expect("止まらない").value;
        prop_assert_eq!(window, created);
        let scaling = enable_scaling(view(&mut awareness, &windows, 12), (Hwnd(10),)).expect("止まらない");
        prop_assert_eq!(scaling.value, 0);
        prop_assert!(scaling.error.is_none());
        prop_assert!(enable_scaling(view(&mut awareness, &windows, 12), (Hwnd(99),)).expect("止まらない").error.is_some());
    }

    #[test]
    fn the_process_is_decided_once(first in 0..5u32, second in any::<u32>()) {
        let (mut awareness, windows) = (Awareness::default(), Owned(BTreeMap::new()));
        prop_assert!(awareness.unread());
        awareness.declare(None);
        prop_assert!(!awareness.unread());
        let pseudo = 0u32.wrapping_sub(first.saturating_add(1));
        let decided = set_process(view(&mut awareness, &windows, 2), (Handle(pseudo),)).expect("測った値");
        prop_assert_eq!(decided.value, 1);
        let again = set_process(view(&mut awareness, &windows, 2), (Handle(second),)).expect("止まらない");
        prop_assert_eq!(again.value, 0);
        let context = get_thread(view(&mut awareness, &windows, 2), ()).expect("止まらない").value;
        prop_assert_eq!(set_aware(view(&mut awareness, &windows, 2), ()).expect("止まらない").value, 1);
        prop_assert_eq!(get_thread(view(&mut awareness, &windows, 2), ()).expect("止まらない").value, context);
        let aware = is_aware(view(&mut awareness, &windows, 2), ()).expect("止まらない").value;
        let level = awareness_of((), (Handle(context),)).expect("止まらない").value;
        prop_assert_eq!(aware != 0, level != 0);
    }

    #[test]
    fn invalid_values_are_refused_alike(raw in any::<u32>()) {
        let valid = valid((), (Handle(raw),)).expect("止まらない").value;
        let dpi = dpi_of((), (Handle(raw),)).expect("止まらない");
        let same = equal((), (Handle(raw), Handle(raw))).expect("止まらない");
        prop_assert_eq!(same.value, valid);
        prop_assert_eq!(dpi.error.is_some(), valid == 0);
        let process = system_dpi_for_process(Handles { process: false }, (Handle(raw),)).expect("止まらない");
        let own = raw == 0 || raw == u32::MAX;
        prop_assert_eq!(process.value != 0, own);
    }
}

proptest! {
    /// shcore の意識は最初の有効な値で決まり、その段を書いて返す。
    #[test]
    fn the_first_awareness_stays(values in proptest::collection::vec(0_u32..5, 1..6)) {
        let (mut awareness, windows) = (Awareness::default(), Owned(BTreeMap::new()));
        let mut chosen = None;
        for value in values {
            let answer = set_awareness(view(&mut awareness, &windows, 2), (Number(value),)).expect("止まらない").value;
            let expected = if value > 2 { 0x8007_0057 } else if chosen.is_some() { 0x8007_0005 } else { chosen = Some(value); 0 };
            prop_assert_eq!(answer, expected);
        }
        let level = view(&mut awareness, &windows, 2).process_level();
        let mut memory: BTreeMap<u32, u8> = (0x100_u32..0x104).map(|at| (at, 0xee)).collect();
        let report = Report { guest: Guest::sole(&mut memory), process: false, level };
        let got = get_awareness(report, (Handle(0), Va::new(0x100))).expect("止まらない").value;
        prop_assert_eq!(got, 0);
        prop_assert_eq!(Guest::sole(&mut memory).words(Va::new(0x100)).ok(), Some([chosen.absent(Absent::Omitted, 0)]));
    }
}
