use proptest::prelude::*;

use super::*;
use super::drawing::painting;
use super::super::Part;

fn facts() -> Facts {
    let client = Rect { left: 0, top: 0, right: 200, bottom: 100 };
    Facts { window: client, client, parent: Some(Parent { hwnd: Hwnd(2), style: 0, client }) }
}

fn bar() -> Status {
    Status { parts: vec![Part { end: -1, text: Vec::new() }], font: 7, lent: false, version6: false, height: 20, gripped: false }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn painting_ends_with_zero_on_each_surface(tall in 1u32..40, block in 1u32..1000) {
        let mut bars = BTreeMap::new();
        bars.insert(1, bar());
        let job = |surface| Painting { hwnd: Hwnd(1), dc: 5, surface };
        for surface in [Surface::Given, Surface::Screen(Hwnd(1), block)] {
            let Step::Ask(Request::Height(7), next) = painting(&mut bars, Next::Facing(job(surface)), Told::Facts(Some(facts()))).unwrap() else { panic!() };
            let Step::Ask(Request::Draw { font: Some(7), .. }, next) = painting(&mut bars, next, Told::Value(tall)).unwrap() else { panic!() };
            let mut step = painting(&mut bars, next, Told::Done).unwrap();
            if let Step::Ask(Request::Call(Function::EndPaint, args), next) = &step {
                prop_assert_eq!(args.clone(), vec![1, block]);
                let Step::Ask(Request::Release(_), next) = painting(&mut bars, next.clone(), Told::Value(1)).unwrap() else { panic!() };
                step = painting(&mut bars, next, Told::Freed(true)).unwrap();
            }
            prop_assert!(matches!(step, Step::Done(answer) if answer == Answer::new(0)));
        }
    }
}
