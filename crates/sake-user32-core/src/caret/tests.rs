use proptest::prelude::*;

use super::*;
use crate::testing::thread_of;
use sake_geom::Size;

/// 一つの操作。
#[derive(Clone, Copy, Debug)]
enum Call {
    Create(u32),
    Place(i32, i32),
    Destroy,
    Show(u32, i32, i32),
    Yield,
    Forget(u32),
    Exit,
}

fn calls() -> impl Strategy<Value = (u32, Call)> {
    let call = prop_oneof![
        (1u32..4).prop_map(Call::Create),
        (-9i32..9, -9i32..9).prop_map(|(x, y)| Call::Place(x, y)),
        Just(Call::Destroy),
        (1u32..4, -9i32..9, -9i32..9).prop_map(|(owner, x, y)| Call::Show(owner, x, y)),
        Just(Call::Yield),
        (1u32..4).prop_map(Call::Forget),
        Just(Call::Exit),
    ];
    (1u32..4, call)
}

/// 持つウィンドウと位置だけを覚える写し。
type Model = BTreeMap<u32, (Option<u32>, Option<(i32, i32)>)>;

fn apply(carets: &mut Carets, model: &mut Model, number: u32, call: Call) -> Result<(), TestCaseError> {
    let thread = thread_of(number);
    let fresh = (None, Some((0, 0)));
    match call {
        Call::Create(owner) => {
            carets.create(thread, Hwnd(owner), Size { width: 1, height: 2 });
            model.entry(number).or_insert(fresh).0 = Some(owner);
        }
        Call::Place(x, y) => {
            let has = model.get(&number).is_some_and(|entry| entry.0.is_some());
            let moved = carets.place(thread, Point { x, y });
            prop_assert_eq!(moved, has);
            if has {
                model.entry(number).or_insert(fresh).1 = Some((x, y));
            }
        }
        Call::Destroy => {
            let had = model.get_mut(&number).and_then(|entry| entry.0.take()).is_some();
            let gone = carets.destroy(thread);
            prop_assert_eq!(gone, had);
        }
        Call::Show(owner, x, y) => {
            carets.show(thread, Hwnd(owner), Point { x, y });
            model.insert(number, (Some(owner), Some((x, y))));
        }
        Call::Yield => {
            carets.yield_to_control(thread);
            model.insert(number, (None, None));
        }
        Call::Forget(owner) => {
            carets.forget_window(Hwnd(owner));
            for entry in model.values_mut() {
                if entry.0 == Some(owner) {
                    entry.0 = None;
                }
            }
        }
        Call::Exit => {
            carets.exited(thread);
            model.remove(&number);
        }
    }
    Ok(())
}

fn agree(carets: &Carets, model: &Model) -> Result<(), TestCaseError> {
    for number in 1u32..4 {
        let (owner, at) = model.get(&number).copied().unwrap_or((None, Some((0, 0))));
        let caret = carets.of(thread_of(number));
        prop_assert_eq!(caret.owner(), owner.map(Hwnd));
        prop_assert_eq!(caret.at().map(|at| (at.x, at.y)), at);
    }
    for hwnd in 1u32..4 {
        prop_assert_eq!(carets.owned_by(Hwnd(hwnd)), model.values().any(|entry| entry.0 == Some(hwnd)));
        for number in 1u32..4 {
            let held = model.get(&number).and_then(|entry| entry.0).map(|owner| owner == hwnd);
            prop_assert_eq!(carets.held(thread_of(number), Hwnd(hwnd)), held);
        }
    }
    Ok(())
}

#[test]
fn a_fresh_thread_has_no_caret() {
    let caret = Carets::default().of(thread_of(1));
    assert_eq!(caret, Caret::default());
    assert_eq!((caret.owner(), caret.at()), (None, Some(Point { x: 0, y: 0 })));
}

proptest! {
    #[test]
    fn operations_keep_the_place(steps in prop::collection::vec(calls(), 0..24)) {
        let mut carets = Carets::default();
        let mut model = Model::new();
        for (number, call) in steps {
            apply(&mut carets, &mut model, number, call)?;
            agree(&carets, &model)?;
        }
    }

    #[test]
    fn a_window_takes_its_carets_with_it(owners in prop::collection::vec(1u32..4, 1..4), gone in 1u32..4) {
        let mut carets = Carets::default();
        for (number, owner) in (1u32..).zip(&owners) {
            carets.create(thread_of(number), Hwnd(*owner), Size { width: 1, height: 1 });
        }
        carets.forget_window(Hwnd(gone));
        prop_assert!(!carets.owned_by(Hwnd(gone)));
        for (number, owner) in (1u32..).zip(&owners) {
            let kept = (*owner != gone).then_some(Hwnd(*owner));
            prop_assert_eq!(carets.of(thread_of(number)).owner(), kept);
        }
    }

    #[test]
    fn bounds_start_at_the_place(x in -100i32..100, y in -100i32..100, width in 0u32..50, height in 0u32..50) {
        let thread = thread_of(1);
        let mut carets = Carets::default();
        prop_assert_eq!(carets.of(thread).bounds(), Ok(None));
        carets.create(thread, Hwnd(7), Size { width, height });
        let placed = carets.place(thread, Point { x, y });
        prop_assert!(placed);
        let (left, top) = (x.cast_unsigned(), y.cast_unsigned());
        let expected = [left, top, left.wrapping_add(width.max(1)), top.wrapping_add(height.max(1))];
        prop_assert_eq!(carets.of(thread).bounds(), Ok(Some((Hwnd(7), expected))));
        carets.show(thread, Hwnd(7), Point { x, y });
        prop_assert_eq!(carets.of(thread).bounds(), Err(User32Case::ControlCaret));
    }

    #[test]
    fn the_functions_answer_by_whether_a_caret_exists(x in any::<i32>(), y in any::<i32>(), exists: bool) {
        let thread = thread_of(1);
        let mut carets = Carets::default();
        if exists {
            carets.create(thread, Hwnd(3), Size { width: 1, height: 1 });
        }
        let expected = if exists { Answer::new(TRUE) } else { Answer::fail(WinError::ACCESS_DENIED, FALSE) };
        let moved = set_caret_pos(Own { carets: &mut carets, thread, controlled: false }, (Coord(x), Coord(y)));
        prop_assert_eq!(moved, Ok(expected));
        let destroyed = destroy_caret(Own { carets: &mut carets, thread, controlled: false }, ());
        prop_assert_eq!(destroyed, Ok(expected));
    }

    #[test]
    fn a_control_caret_refuses_the_guest(x in any::<i32>()) {
        let thread = thread_of(1);
        let mut carets = Carets::default();
        carets.create(thread, Hwnd(3), Size { width: 1, height: 1 });
        let before = carets.clone();
        let refused = Err(Halt::Refused(User32Case::ControlCaret.into()));
        let moved = set_caret_pos(Own { carets: &mut carets, thread, controlled: true }, (Coord(x), Coord(x)));
        prop_assert_eq!(moved, refused);
        let destroyed = destroy_caret(Own { carets: &mut carets, thread, controlled: true }, ());
        prop_assert_eq!(destroyed, refused);
        prop_assert_eq!(carets, before);
    }
}
