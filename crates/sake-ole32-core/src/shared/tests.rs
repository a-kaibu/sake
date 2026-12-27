use proptest::prelude::*;
use sake_winapi::args::ComObject;
use super::{Dropped, SharedObjects};

/// 面は別のポインタで、参照の数は一つ。最後の参照で全ての面を空ける。
#[test]
fn faces_share_one_reference_count() {
    let mut objects: SharedObjects<u8, char> = SharedObjects::default();
    objects.insert(0, 0x100, 'a');
    objects.insert(0, 0x200, 'b');
    assert_eq!(objects.kinds(), ['a', 'b']);
    assert!(objects.any(|&kind| kind == 'b') && !objects.any(|&kind| kind == 'c'));
    assert_eq!(objects.face(0x100, 1), None);
    assert_eq!(objects.add_face(ComObject(0x100), 1, 0x110), Some(()));
    assert_eq!((objects.face(0x110, 0), objects.face(0x110, 1)), (Some(0x100), Some(0x110)));
    assert_eq!((objects.face_at(0x100), objects.face_at(0x110), objects.face_at(0x300)), (Some(0), Some(1), None));
    assert_eq!(objects.add_ref(0x110, missing()), Ok(2));
    if let Some(kind) = objects.kind_mut(0x110) {
        *kind = 'c';
    }
    assert_eq!((objects.kind(0x100), objects.kind_ref(0x110), objects.kind_ref(0x300)), (Some('c'), Some(&'c'), None));
    assert_eq!(objects.kind_mut(0x300), None);
    assert_eq!(objects.release(0x100), Some(Dropped::Left(1)));
    assert_eq!(objects.release(0x110), Some(Dropped::Last(vec![0x100, 0x110])));
    assert_eq!((objects.kind(0x100), objects.kind(0x110), objects.kind(0x200)), (None, None, Some('b')));
    assert_eq!(objects.release(0x100), None);
    assert!(objects.add_ref(0x200, missing()).is_ok());
    assert_eq!(objects.release_kind(0x200), Some((Dropped::Left(1), None)));
    assert_eq!(objects.release_kind(0x200), Some((Dropped::Last(vec![0x200]), Some('b'))));
    assert_eq!(objects.add_ref(0x100, missing()), Err(missing()));
    assert_eq!(objects.add_face(ComObject(0x100), 2, 0x120), None);
}

/// 試験の、オブジェクトで無いポインタの失敗。
#[derive(Debug, PartialEq, Eq)]
struct Missing(bool);

impl From<kome::Error> for Missing {
    fn from(_: kome::Error) -> Self {
        Missing(false)
    }
}

fn missing() -> Missing {
    Missing(true)
}

/// 表にする操作。番号は小さな組から取り、同じポインタに当たる列を多くする。
#[derive(Clone, Debug)]
enum Op {
    Insert,
    AddRef(usize),
    Release(usize),
    AddFace(usize, u8),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![Just(Op::Insert), (0..8usize).prop_map(Op::AddRef), (0..8usize).prop_map(Op::Release), (0..8usize, 1..3u8).prop_map(|(at, face)| Op::AddFace(at, face))]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// オブジェクトの列 (参照の数と面) と同じ答えを返す。
    #[test]
    fn the_table_behaves_like_a_list_of_objects(ops in prop::collection::vec(op(), 0..40)) {
        let mut objects: SharedObjects<u8, usize> = SharedObjects::default();
        let mut model: Vec<(u32, Vec<(u8, u32)>, usize)> = Vec::new();
        let mut next = 0x100u32;
        for (step, op) in ops.into_iter().enumerate() {
            next = next.strict_add(0x10);
            let pick = |model: &[(u32, Vec<(u8, u32)>, usize)], at: usize| at.checked_rem(model.len());
            match op {
                Op::Insert => {
                    objects.insert(0, next, step);
                    model.push((1, vec![(0, next)], step));
                }
                Op::AddRef(at) => {
                    let Some(at) = pick(&model, at) else { continue };
                    let addr = model[at].1.last().unwrap().1;
                    model[at].0 = model[at].0.strict_add(1);
                    prop_assert_eq!(objects.add_ref(addr, missing()), Ok(model[at].0));
                }
                Op::Release(at) => {
                    let Some(at) = pick(&model, at) else { continue };
                    let addr = model[at].1[0].1;
                    let got = objects.release_kind(addr);
                    model[at].0 = model[at].0.strict_sub(1);
                    if model[at].0 == 0 {
                        let (_, faces, kind) = model.remove(at);
                        let mut faces: Vec<(u8, u32)> = faces;
                        faces.sort_unstable();
                        prop_assert_eq!(got, Some((Dropped::Last(faces.iter().map(|(_, addr)| *addr).collect()), Some(kind))));
                    } else {
                        prop_assert_eq!(got, Some((Dropped::Left(model[at].0), None)));
                    }
                }
                Op::AddFace(at, face) => {
                    let Some(at) = pick(&model, at) else { continue };
                    if model[at].1.iter().any(|(have, _)| *have == face) {
                        continue;
                    }
                    let addr = model[at].1[0].1;
                    prop_assert_eq!(objects.add_face(ComObject(addr), face, next), Some(()));
                    model[at].1.push((face, next));
                }
            }
            prop_assert_eq!(objects.kinds(), model.iter().map(|object| object.2).collect::<Vec<_>>());
            for (_, faces, kind) in &model {
                for &(face, addr) in faces {
                    prop_assert_eq!((objects.kind(addr), objects.face_at(addr), objects.face(faces[0].1, face)), (Some(*kind), Some(face), Some(addr)));
                    prop_assert!(objects.identity(addr) == objects.identity(faces[0].1));
                }
            }
        }
        prop_assert!(!objects.any(|&kind| kind == usize::MAX));
        prop_assert!(objects.kind_ref(1).is_none() && objects.kind_mut(1).is_none() && objects.release(1).is_none());
        for (_, faces, kind) in &model {
            let addr = faces[0].1;
            prop_assert_eq!((objects.kind_ref(addr).copied(), objects.kind_mut(addr).map(|held| *held)), (Some(*kind), Some(*kind)));
        }
    }
}
