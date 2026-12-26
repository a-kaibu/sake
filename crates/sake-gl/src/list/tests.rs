//! 表示リストの名前と、作り方の試験。値の照合は guest/gllist と kikizake (Windows 実機)。

use proptest::prelude::*;
use sake_ordered::BTreeSet;

use super::{Asked, Lists, NESTING, NameKind, Names};
use crate::command::Command;
use crate::context::Context;
use crate::error::GlError;
use crate::format::Number;
use crate::order::Order;
use crate::pixel::Amount;
use crate::shared::Shared;

#[test]
fn names_are_read_by_their_kind() {
    let bytes = [0xff, 1, 0, 0x80, 7];
    let kinds = [
        (0x1400, 1, vec![u32::MAX, 1, 0, 0xffff_ff80, 7]),
        (0x1401, 1, vec![0xff, 1, 0, 0x80, 7]),
        (0x1402, 2, vec![0x1ff, 0xffff_8000]),
        (0x1403, 2, vec![0x1ff, 0x8000]),
        (0x1404, 4, vec![0x8000_01ff]),
        (0x1405, 4, vec![0x8000_01ff]),
        (0x1407, 2, vec![0xff01, 0x80]),
        (0x1408, 3, vec![0x00ff_0100]),
        (0x1409, 4, vec![0xff01_0080]),
    ];
    for (word, size, names) in kinds {
        let kind = NameKind::new(word).unwrap();
        assert_eq!((kind.size(), kind.names(&bytes)), (size, names));
    }
    let reals: Vec<u8> = [1.9f32, -1.5, -0.5].into_iter().flat_map(f32::to_le_bytes).collect();
    assert_eq!((NameKind::Float.size(), NameKind::Float.names(&reals)), (4, vec![1, u32::MAX, 0]));
    assert_eq!((NameKind::new(0x13ff), NameKind::new(0x140a)), (None, None));
}

#[test]
fn lists_come_in_runs() {
    let mut lists = Lists::default();
    assert_eq!((lists.is_empty(), lists.reserve(0), lists.reserve(3), lists.reserve(2)), (true, None, Some(1), Some(4)));
    lists.delete(Names { first: 3, count: 2 });
    let held = |lists: &Lists| (0..8).filter(|name| lists.orders(*name).is_some()).collect::<Vec<_>>();
    assert_eq!(held(&lists), [1, 2, 5]);
    assert_eq!((lists.reserve(3), lists.reserve(2), lists.reserve(0x7fff_ffff)), (Some(6), Some(3), Some(9)));
    lists.put(6, vec![Order::End]);
    assert_eq!((lists.orders(5).map(|orders| orders.len()), lists.orders(6).map(|orders| orders.len()), lists.orders(7).map(|orders| orders.len())), (Some(0), Some(1), Some(0)));
    // 最後の名前を越える範囲は、何も消さない。
    lists.put(u32::MAX, Vec::new());
    assert!(lists.reaches_the_last(Names { first: 0xffff_fff0, count: 0x20 }) && !lists.reaches_the_last(Names { first: 0xffff_fff0, count: 0xf }) && !lists.reaches_the_last(Names { first: 0, count: u32::MAX }));
    lists.delete(Names { first: 0xffff_fff0, count: 0x20 });
    assert!(lists.orders(u32::MAX).is_some());
    lists.delete(Names { first: 0, count: u32::MAX });
    lists.put(u32::MAX, Vec::new());
    assert_eq!((lists.reserve(1), lists.reserve(u32::MAX), lists.is_empty()), (Some(1), None, false));
}

#[test]
fn lists_are_made_and_called() {
    let (mut context, mut shared) = (Context::new(Number::new(1).unwrap().format(), 8, 8), Shared::default());
    let width = |width| Order::Set(Command::LineWidth(width));
    assert_eq!(context.keep(width(2.0)), Some(width(2.0)));
    assert_eq!((context.new_list(Asked { name: 0, making: 0x1300 }), context.new_list(Asked { name: 1, making: 0 }), context.end_list(&mut shared)), (Err(GlError::InvalidValue), Err(GlError::InvalidEnum), Err(GlError::InvalidOperation)));
    assert_eq!((context.new_list(Asked { name: 5, making: 0x1300 }), context.new_list(Asked { name: 0, making: 0x1300 })), (Ok(()), Err(GlError::InvalidOperation)));
    let store = Order::Set(Command::PixelStore(0xcf5, Amount::integer(1)));
    assert_eq!((context.keep(width(3.0)), context.keep(store.clone())), (None, Some(store)));
    assert!(shared.lists.orders(5).is_none());
    assert_eq!((context.end_list(&mut shared), context.new_list(Asked { name: 6, making: 0x1301 })), (Ok(()), Ok(())));
    assert_eq!((context.keep(Order::Call(5)), context.end_list(&mut shared)), (Some(Order::Call(5)), Ok(())));
    assert_eq!(context.enter_list(&shared, 5).as_deref(), Some(&[width(3.0)][..]));
    for _ in 1..NESTING {
        assert!(context.enter_list(&shared, 6).is_some());
    }
    assert_eq!((context.enter_list(&shared, 6), context.enter_list(&shared, 9)), (None, None));
    // 段を超えた後は、一番外の呼び出しが終わるまで呼ばない。
    context.leave_list();
    assert_eq!(context.enter_list(&shared, 6), None);
    for _ in 1..NESTING {
        context.leave_list();
    }
    assert_eq!(context.enter_list(&shared, 6).as_deref(), Some(&[Order::Call(5)][..]));
    context.run(&mut shared, &Command::Begin(0));
    assert_eq!((context.new_list(Asked { name: 7, making: 0x1300 }), context.end_list(&mut shared)), (Err(GlError::InvalidOperation), Err(GlError::InvalidOperation)));
}

#[test]
fn list_errors_replace_only_invalid_operations() {
    let mut context = Context::new(Number::new(1).unwrap().format(), 8, 8);
    context.record(GlError::InvalidOperation);
    context.replay(GlError::InvalidEnum);
    context.replay(GlError::InvalidValue);
    assert_eq!(context.ask_error(), Some(GlError::InvalidEnum));
    context.record(GlError::InvalidEnum);
    context.replace_error(GlError::InvalidValue);
    assert_eq!(context.ask_error(), Some(GlError::InvalidValue));
}

#[derive(Clone, Copy, Debug)]
enum Call {
    Reserve(u32),
    Put(u32),
    Delete(u32, u32),
}

/// 下の方と上の端の名前。
fn names() -> impl Strategy<Value = u32> {
    prop_oneof![8 => 1..24u32, 1 => (u32::MAX - 3)..=u32::MAX]
}

fn calls() -> impl Strategy<Value = Vec<Call>> {
    let call = prop_oneof![
        (0..6u32).prop_map(Call::Reserve),
        names().prop_map(Call::Put),
        (names(), 0..12u32).prop_map(|(first, count)| Call::Delete(first, count)),
    ];
    proptest::collection::vec(call, 0..40)
}

/// 名前を一つずつ数える模型の glGenLists。
fn reserve(model: &mut BTreeSet<u32>, count: u32) -> Option<u32> {
    if count == 0 {
        return None;
    }
    let first = match model.first() {
        None => 1,
        Some(&lowest) if lowest > count && lowest < 0x8000_0000 => lowest.saturating_sub(count),
        Some(_) => (1..=u32::MAX).find(|first| first.checked_add(count.saturating_sub(1)).is_some_and(|last| (*first..=last).all(|name| !model.contains(&name))))?,
    };
    model.extend(first..=first.checked_add(count.saturating_sub(1))?);
    Some(first)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn lists_follow_a_set_of_names(calls in calls()) {
        let mut lists = Lists::default();
        let mut model = BTreeSet::new();
        for call in calls {
            match call {
                Call::Reserve(count) => prop_assert_eq!(lists.reserve(count), reserve(&mut model, count)),
                Call::Put(name) => {
                    lists.put(name, Vec::new());
                    model.insert(name);
                }
                Call::Delete(first, count) => {
                    lists.delete(Names { first, count });
                    // 32 ビットを越えて回る並びは何も消さない。ちょうど端までは消す。
                    let end = u64::from(first).saturating_add(u64::from(count));
                    if end <= 1 << 32 {
                        model.retain(|name| *name < first || u64::from(*name) >= end);
                    }
                }
            }
            prop_assert_eq!(lists.is_empty(), model.is_empty());
            for name in (0..40).chain((u32::MAX - 16)..=u32::MAX) {
                prop_assert_eq!(lists.orders(name).is_some(), model.contains(&name), "{}", name);
            }
        }
    }
}
