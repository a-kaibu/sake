//! オブジェクトの表に、乱数で作った呼び出しの列を当て、参照を一つずつ並べて持つ小さなモデルと比べる。

use proptest::collection::vec;
use proptest::prelude::*;
use sake_winapi::adapters::DisplayAdapter;
use sake_winapi::step::Halt;

use super::{Body, Described, Device, Edition, Kind, Plain, Released, Remains, Runtime};
use crate::root::Version;

/// 一つの呼び出し。番号は、これまでに作ったポインタを頭から数えたもの。
#[derive(Clone, Copy, Debug)]
enum Call {
    Adopt(Body),
    Retain(usize),
    Release(usize),
    Switch(bool),
}

/// モデルのオブジェクト。
struct Known {
    faces: [u32; 3],
    body: Body,
    holds: usize,
}

fn device() -> impl Strategy<Value = Body> {
    prop_oneof![Just(DisplayAdapter::Screen), Just(DisplayAdapter::Software)].prop_map(|adapter| Body::Device(Device { adapter, removed: false }))
}

fn call() -> impl Strategy<Value = Call> {
    let plain = prop_oneof![Just(Plain::Debug), Just(Plain::Tools), Just(Plain::Factory)].prop_map(Body::Plain);
    let reader = any::<[u32; 3]>().prop_map(|at| Body::Reader(Edition::Versioned, Described { own: Version::V11, block: at[0], at }));
    prop_oneof![
        prop_oneof![plain, device(), reader].prop_map(Call::Adopt),
        (0_usize..24).prop_map(Call::Retain),
        (0_usize..24).prop_map(Call::Release),
        (0_usize..24).prop_map(Call::Release),
        any::<bool>().prop_map(Call::Switch),
    ]
}

/// 種類の持つ数だけの、まだ使っていない番地。
fn fresh(kind: Kind, made: &mut Vec<u32>) -> [u32; 3] {
    let mut faces = [0; 3];
    for (at, _) in faces.iter_mut().zip(kind.faces()) {
        *at = made.last().map_or(0x1000, |last| last.saturating_add(4));
        made.push(*at);
    }
    faces
}

/// ポインタ `this` のオブジェクトの、モデルの中の位置。
fn place(known: &[Known], this: u32) -> Option<usize> {
    known.iter().position(|object| object.faces.contains(&this))
}

const fn on(body: Body) -> Option<Device> {
    match body {
        Body::Device(device) => Some(device),
        Body::Plain(_) | Body::Reader(..) => None,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 参照の数・消えるときに返すもの・最後の装置か・外れた装置が、モデルと同じ。消えたオブジェクトのポインタは全て拒まれる。
    #[test]
    fn the_table_counts_like_a_list_of_holds(calls in vec(call(), 0..40)) {
        let mut runtime = Runtime::default();
        let (mut known, mut made, mut tiled): (Vec<Known>, Vec<u32>, bool) = (Vec::new(), Vec::new(), false);
        for call in calls {
            match call {
                Call::Adopt(body) => {
                    let faces = fresh(body.kind(), &mut made);
                    prop_assert_eq!(runtime.adopt(faces, body).map(|object| object.body()), Ok(body));
                    known.push(Known { faces, body, holds: 1 });
                }
                Call::Retain(index) => {
                    let this = made.get(index).copied().unwrap_or(1);
                    let answer = runtime.object(this).and_then(super::Object::retain);
                    match place(&known, this) {
                        Some(at) => {
                            known[at].holds = known[at].holds.saturating_add(1);
                            prop_assert_eq!(answer, Ok(u32::try_from(known[at].holds)?));
                        }
                        None => prop_assert!(matches!(answer, Err(Halt::Refused(_)))),
                    }
                }
                Call::Release(index) => {
                    let this = made.get(index).copied().unwrap_or(1);
                    let answer = runtime.release(this);
                    match place(&known, this) {
                        Some(at) if known[at].holds > 1 => {
                            known[at].holds = known[at].holds.saturating_sub(1);
                            prop_assert_eq!(answer, Ok(Released::Left(u32::try_from(known[at].holds)?)));
                        }
                        Some(at) => {
                            let gone = known.remove(at);
                            let block = if let Body::Reader(_, described) = gone.body { Some(described.block) } else { None };
                            let last_device = on(gone.body).is_some() && known.iter().all(|object| on(object.body).is_none());
                            prop_assert_eq!(answer, Ok(Released::Gone { remains: Remains { faces: gone.faces, block }, last_device }));
                        }
                        None => prop_assert!(matches!(answer, Err(Halt::Refused(_)))),
                    }
                }
                Call::Switch(on) => {
                    runtime.switch(on);
                    for object in known.iter_mut().filter(|_| on != tiled) {
                        if let Body::Device(device) = &mut object.body {
                            device.removed = true;
                        }
                    }
                    tiled = on;
                }
            }
            prop_assert_eq!(runtime.has_device(), known.iter().any(|object| on(object.body).is_some()));
            for adapter in DisplayAdapter::ALL {
                let first = known.iter().filter_map(|object| on(object.body)).find(|device| device.adapter == adapter);
                prop_assert_eq!(runtime.device_on(adapter).map(|(_, device)| device), first);
            }
            for this in &made {
                let body = place(&known, *this).map(|at| known[at].body);
                prop_assert_eq!(runtime.object(*this).map(|object| object.body()).ok(), body);
                prop_assert_eq!(runtime.as_device(*this).ok(), body.and_then(on));
                let described = body.and_then(|body| if let Body::Reader(_, described) = body { Some(described) } else { None });
                prop_assert_eq!(runtime.as_reader(*this).ok(), described);
            }
        }
    }

    /// 始めて呼んだときだけ、前には呼んでいない。
    #[test]
    fn only_the_first_visit_is_new(times in 1_usize..6) {
        let mut runtime = Runtime::default();
        let visits: Vec<bool> = (0..times).map(|_| runtime.visit()).collect();
        prop_assert_eq!(visits.iter().position(|visited| !visited), Some(0));
        prop_assert_eq!(visits.iter().filter(|visited| !**visited).count(), 1);
    }
}
