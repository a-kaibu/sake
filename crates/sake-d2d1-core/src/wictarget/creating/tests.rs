use sake_ordered::BTreeMap;

use super::*;
use crate::tests::{put, shaper, words};
use crate::wic::Source;

/// 0x100 は出力先、0x200 は記述、0x300 は WIC のビットマップで、表は 0x400。
fn memory() -> BTreeMap<u32, u8> {
    let mut memory = (0x100..0x500).map(|at| (at, 0)).collect();
    put(&mut memory, 0x300, &[0x400]);
    put(&mut memory, 0x404, &[0x11, 0x22, 0x33, 0x44]);
    memory
}

fn returned(value: u32, blocks: Vec<Vec<u8>>) -> Returned {
    Returned { value, blocks }
}

/// 頼んだ呼び出しの先と、続き。
fn call(stepped: Stepped) -> (u32, Wicked) {
    match stepped.unwrap() {
        Step::Ask(Wicking::Call(invoke), next) => (invoke.target, next),
        other @ (Step::Done(_) | Step::Ask(Wicking::Make(_), _)) => panic!("方法を呼ぶ: {other:?}"),
    }
}

#[test]
fn a_target_is_made_after_the_calls() {
    let mut memory = memory();
    let args = (ComObject(1), ComObject(0x300), Va::new(0x200), Va::new(0x100));
    let (target, next) = call(CreateWicRenderTarget::start(shaper(&mut memory), args));
    assert_eq!(target, 0x11);
    let (target, next) = call(CreateWicRenderTarget::resume(shaper(&mut memory), next, returned(1, vec![])));
    assert_eq!(target, 0x44);
    let guid = Source::PremultipliedBgra.guid().to_vec();
    let (target, next) = call(CreateWicRenderTarget::resume(shaper(&mut memory), next, returned(0, vec![guid])));
    assert_eq!(target, 0x33);
    let size = || returned(0, [8u32, 4].map(|side| side.to_le_bytes().to_vec()).to_vec());
    let (_, next) = call(CreateWicRenderTarget::resume(shaper(&mut memory), next, size()));
    let Step::Ask(Wicking::Make(drawn), next) = CreateWicRenderTarget::resume(shaper(&mut memory), next, size()).unwrap() else { panic!("描画先を作る") };
    assert_eq!((drawn.pixels, drawn.dots), ([8, 4], [DPI; 2]));
    let done = CreateWicRenderTarget::resume(shaper(&mut memory), next, returned(0x2000, vec![]));
    assert_eq!(done, Ok(Step::Done(Answer::new(S_OK))));
    assert_eq!(words(&mut memory, 0x100, 1), [0x2000]);
}

#[test]
fn hardware_is_turned_down() {
    let mut memory = memory();
    put(&mut memory, 0x200, &[HARDWARE]);
    put(&mut memory, 0x100, &[5]);
    let args = (ComObject(1), ComObject(0x300), Va::new(0x200), Va::new(0x100));
    assert_eq!(CreateWicRenderTarget::start(shaper(&mut memory), args), Ok(Step::Done(Answer::new(E_INVALIDARG))));
    assert_eq!(words(&mut memory, 0x100, 1), [0]);
}
