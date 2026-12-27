use std::fmt::Write as _;
use std::num::NonZeroU32;

use proptest::prelude::*;

use super::{Answer, Call, Change, Done, Face, INVALID_CALL, Leaving, Object, Opened, Step};

const E_INVALIDARG: u32 = 0x8007_0057;

/// 測定に使ったゲストの効果: 面の番地は、番号の 16 倍 (IXAPO) とその次 (IXAPOParameters)。
#[derive(Clone, Copy, Debug)]
struct Effect {
    refs: u32,
    refuses: bool,
    plain: bool,
    lock: u32,
}

/// 面の番地 `object` の効果の番号。
fn number_of(object: Object) -> u32 {
    object.0.get() >> 4
}

fn place(number: u32) -> usize {
    usize::try_from(number).unwrap().checked_sub(1).unwrap()
}

const fn fresh() -> Effect {
    Effect { refs: 1, refuses: false, plain: false, lock: 0 }
}

fn face(value: u32) -> Object {
    Object(NonZeroU32::new(value).unwrap())
}

fn of(number: u32) -> Option<Object> {
    Some(face(number << 4))
}

/// 手順を最後まで進め、ゲストが書くのと同じ行を書く。
fn run(effects: &mut [Effect], mut change: Change) -> (Done, String) {
    let mut log = String::new();
    loop {
        let call = match change.step() {
            Step::Call(call) => call,
            Step::Done(done) => return (done, log),
        };
        let (Call::Query { on, .. } | Call::Properties { on } | Call::Release { on } | Call::Lock { on, .. } | Call::Unlock { on } | Call::Reset { on }) = call;
        let number = number_of(on);
        let effect = &mut effects[place(number)];
        let answer = match call {
            Call::Query { face: asked, .. } => {
                let iid = match asked {
                    Face::Effect => "a410b984",
                    Face::Parameters => "26d95c66",
                };
                writeln!(log, "A {number} query {iid}").unwrap();
                match asked {
                    Face::Effect if !effect.refuses => {
                        effect.refs = effect.refs.saturating_add(1);
                        Answer::Found(face(number << 4))
                    }
                    Face::Parameters if !effect.plain => {
                        effect.refs = effect.refs.saturating_add(1);
                        Answer::Found(face((number << 4) | 1))
                    }
                    Face::Effect | Face::Parameters => Answer::Missing,
                }
            }
            Call::Properties { .. } => {
                writeln!(log, "A {number} properties").unwrap();
                Answer::Status(0)
            }
            Call::Release { .. } => {
                effect.refs = effect.refs.checked_sub(1).unwrap();
                writeln!(log, "A {number} release {:x}", effect.refs).unwrap();
                Answer::Status(effect.refs)
            }
            Call::Lock { .. } => {
                writeln!(log, "A {number} lock").unwrap();
                Answer::Status(effect.lock)
            }
            Call::Unlock { .. } => {
                writeln!(log, "A {number} unlock").unwrap();
                Answer::Status(0)
            }
            Call::Reset { .. } => {
                writeln!(log, "A {number} reset").unwrap();
                Answer::Status(0)
            }
        };
        change.answer(answer).unwrap();
    }
}

fn built(done: Done) -> Vec<Opened> {
    match done {
        Done::Built(chain) => chain,
        other @ (Done::Refused | Done::Failed(_)) => panic!("{other:?}"),
    }
}

/// 列 `numbers` を `old` の代わりに作る。
fn set(effects: &mut [Effect], numbers: &[u32], old: Vec<Opened>) -> (Done, String) {
    run(effects, Change::new(Leaving::Replaced, numbers.iter().map(|number| of(*number)).collect(), old))
}

fn survey(number: u32) -> String {
    format!("A {number} query a410b984\nA {number} properties\nA {number} release 1\n")
}

fn open(number: u32) -> String {
    format!("{}A {number} query a410b984\nA {number} query 26d95c66\nA {number} lock\n", survey(number))
}

fn close(number: u32) -> String {
    format!("A {number} unlock\nA {number} release 2\nA {number} release 1\n")
}

/// Windows の記録の "one" と "three": 全てを調べてから順に開き、壊す時は順に外す。
#[test]
fn builds_and_destroys_in_windows_order() {
    let mut effects = [fresh(); 3];
    let (done, log) = set(&mut effects, &[1, 2, 3], Vec::new());
    assert_eq!(log, [survey(1), survey(2), survey(3), open(1), open(2), open(3)].concat());
    let (done, log) = set(&mut effects, &[], built(done));
    assert_eq!(log, [close(1), close(2), close(3)].concat());
    assert_eq!(built(done), []);
    assert!(effects.iter().all(|effect| effect.refs == 1));
}

/// "lock2" と "swapfail": 失敗した効果から逆に外し、前の列も外す。
#[test]
fn a_failed_lock_drops_both_chains() {
    let mut effects = [fresh(); 3];
    effects[1].lock = E_INVALIDARG;
    let (done, log) = set(&mut effects, &[1, 2, 3], Vec::new());
    assert_eq!(done, Done::Failed(E_INVALIDARG));
    assert_eq!(log, [survey(1), survey(2), survey(3), open(1), open(2), close(2), close(1)].concat());

    let mut effects = [fresh(); 3];
    let old = built(set(&mut effects, &[1], Vec::new()).0);
    effects[2].lock = E_INVALIDARG;
    let (done, log) = set(&mut effects, &[2, 3], old);
    assert_eq!(done, Done::Failed(E_INVALIDARG));
    assert_eq!(log, [survey(2), survey(3), open(2), open(3), close(3), close(2), close(1)].concat());
    assert!(effects.iter().all(|effect| effect.refs == 1));
}

/// "noxapo2"、"null2"、"swaprefused": IXAPO の無い効果と NULL の手前で断り、何も開かず、前の列は呼ばれない。
#[test]
fn a_refused_effect_leaves_the_old_chain() {
    let mut effects = [fresh(); 3];
    effects[1].refuses = true;
    let (done, log) = set(&mut effects, &[1, 2, 3], Vec::new());
    assert_eq!(done, Done::Refused);
    assert_eq!(log, [survey(1), "A 2 query a410b984\n".to_owned()].concat());
    let (done, log) = run(&mut effects, Change::new(Leaving::Replaced, vec![of(1), None], Vec::new()));
    assert_eq!((done, log), (Done::Refused, survey(1)));

    let old = built(set(&mut effects, &[1], Vec::new()).0);
    let (done, log) = set(&mut effects, &[2], old);
    assert_eq!((done, log), (Done::Refused, "A 2 query a410b984\n".to_owned()));
    assert_eq!(effects[0].refs, 3);
    assert_eq!(INVALID_CALL, 0x8896_0001);
}

/// "plain": IXAPOParameters の無い効果は、その分を手放さない。"master2": 主の声は先に全て Reset する。
#[test]
fn plain_effects_and_the_mastering_voice() {
    let mut effects = [fresh(); 2];
    effects[0].plain = true;
    let (done, _) = set(&mut effects, &[1], Vec::new());
    let (_, log) = set(&mut effects, &[], built(done));
    assert_eq!(log, "A 1 unlock\nA 1 release 1\n");

    let mut effects = [fresh(); 2];
    let old = built(set(&mut effects, &[1, 2], Vec::new()).0);
    let (_, log) = run(&mut effects, Change::new(Leaving::MasterDestroyed, Vec::new(), old));
    assert_eq!(log, ["A 1 reset\nA 2 reset\n".to_owned(), close(1), close(2)].concat());
}

fn any_effect() -> impl Strategy<Value = Effect> {
    (prop::bool::weighted(0.1), any::<bool>(), prop::bool::weighted(0.15))
        .prop_map(|(refuses, plain, fails)| Effect { refuses, plain, lock: if fails { E_INVALIDARG } else { 0 }, ..fresh() })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どんな列を何度入れ替えても、持っている参照は今の列のものだけで、最後に外せば全て返る。
    #[test]
    fn references_balance(
        mut effects in prop::collection::vec(any_effect(), 4),
        chains in prop::collection::vec(prop::collection::vec(1u32..=4, 0..4), 1..6),
    ) {
        let mut held: Vec<Opened> = Vec::new();
        for numbers in &chains {
            match set(&mut effects, numbers, held.clone()).0 {
                Done::Built(chain) => {
                    prop_assert_eq!(chain.len(), numbers.len());
                    held = chain;
                }
                Done::Refused => prop_assert!(numbers.iter().any(|number| effects[place(*number)].refuses)),
                Done::Failed(status) => {
                    prop_assert_eq!(status, E_INVALIDARG);
                    held = Vec::new();
                }
            }
            for (at, effect) in effects.iter().enumerate() {
                let number = u32::try_from(at).unwrap().saturating_add(1);
                let refs = held.iter().filter(|opened| number_of(opened.xapo) == number).fold(1u32, |sum, opened| sum.saturating_add(1).saturating_add(u32::from(opened.parameters.is_some())));
                prop_assert_eq!(effect.refs, refs);
            }
        }
        set(&mut effects, &[], held);
        prop_assert!(effects.iter().all(|effect| effect.refs == 1));
    }
}

proptest! {
    #[test]
    fn dissolving_resets_everything_before_it_unlocks(numbers in proptest::collection::vec((1_u32..64, any::<bool>()), 0..6)) {
        let opened: Vec<Opened> = numbers.iter().map(|&(number, plain)| Opened { xapo: face(number << 4), parameters: (!plain).then(|| face((number << 4) | 1)) }).collect();
        let mut change = Change::dissolving(&opened, opened.clone());
        let mut calls = Vec::new();
        while let Step::Call(call) = change.step() {
            calls.push(call);
            prop_assert_eq!(change.answer(Answer::Status(0)), Ok(()));
        }
        let resets: Vec<Call> = opened.iter().map(|one| Call::Reset { on: one.xapo }).collect();
        prop_assert!(calls.starts_with(&resets));
        let late = calls.iter().skip(resets.len()).any(|call| matches!(call, Call::Reset { .. }));
        prop_assert!(!late);
        prop_assert_eq!(calls.iter().filter(|call| matches!(call, Call::Unlock { .. })).count(), opened.len());
        prop_assert_eq!(change.step(), Step::Done(Done::Built(Vec::new())));
    }
}
