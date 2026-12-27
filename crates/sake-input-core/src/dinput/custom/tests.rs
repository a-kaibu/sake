use proptest::prelude::*;

use super::{Assignment, Custom, Header, Kind, Part, UNUSED, Value};
use crate::dinput::guids::{AXES, KEY};

const ANY_AXIS: u32 = 0x00FF_FF03;
const ANY_BUTTON: u32 = 0x00FF_FF0C;

fn part(guid: Option<[u8; 16]>, offset: u32, kind: u32) -> Part {
    Part { guid, offset, kind, flags: 0 }
}

fn assign(gear: Kind, size: u32, parts: &[Part]) -> Option<Custom> {
    parts.iter().try_fold(Assignment::new(gear, Header { flags: 2, size })?, |assignment, &part| assignment.take(part)).map(Assignment::finish)
}

fn state(custom: &Custom, value: impl Fn(usize) -> Value) -> Vec<u8> {
    let mut state = vec![0; usize::try_from(custom.size()).unwrap()];
    custom.write(&mut state, value);
    state
}

/// windows-2025 の測定の形。
#[test]
fn assigns_in_order() {
    let [x, y, z] = AXES;
    let mouse = |instance: usize| if instance < 3 { Value::Axis(i32::try_from(instance).unwrap() + 3) } else { Value::Button(0x80) };
    let reversed = assign(Kind::Mouse, 12, &[part(None, 8, ANY_AXIS), part(None, 4, ANY_AXIS), part(None, 0, ANY_AXIS)]).unwrap();
    assert_eq!(state(&reversed, mouse), [5, 0, 0, 0, 4, 0, 0, 0, 3, 0, 0, 0]);
    let same = assign(Kind::Mouse, 4, &[part(Some(y), 0, ANY_AXIS), part(Some(x), 0, ANY_AXIS)]).unwrap();
    assert_eq!(state(&same, mouse), [3, 0, 0, 0]);
    assert_eq!(assign(Kind::Mouse, 8, &[part(Some(x), 0, ANY_AXIS), part(Some(x), 4, ANY_AXIS)]), None);
    assert!(assign(Kind::Mouse, 8, &[part(Some(x), 0, ANY_AXIS), part(Some(x), 4, ANY_AXIS | 0x8000_0000)]).is_some());
    assert_eq!(assign(Kind::Mouse, 8, &[part(Some(x), 2, ANY_AXIS)]), None);
    assert_eq!(assign(Kind::Mouse, 4, &[part(Some(z), 4, ANY_AXIS | 0x8000_0000)]), None);
    assert!(assign(Kind::Mouse, 8, &[part(Some(KEY), 2, ANY_AXIS | 0x8000_0000)]).is_some());
    assert!(assign(Kind::Mouse, 8, &[part(None, 0, ANY_BUTTON); 5]).is_some());
    assert_eq!(assign(Kind::Mouse, 8, &[part(None, 0, ANY_BUTTON); 6]), None);
    assert_eq!(assign(Kind::Keyboard, 4, &[part(None, 0, 0x0C)]), None);
    assert_eq!(Assignment::new(Kind::Mouse, Header { flags: 3, size: 4 }).map(|_| ()), None);
    assert_eq!(Assignment::new(Kind::Mouse, Header { flags: 2, size: 6 }).map(|_| ()), None);
}

fn any_part() -> impl Strategy<Value = Part> {
    let guid = prop_oneof![Just(None), Just(Some(AXES[0])), Just(Some(AXES[1])), Just(Some(KEY))];
    let kind = prop_oneof![Just(ANY_AXIS), Just(ANY_BUTTON), (0_u32..256).prop_map(|number| 0x0C | (number << 8))];
    (guid, 0_u32..40, kind, any::<bool>()).prop_map(|(guid, offset, kind, optional)| part(guid, offset, if optional { kind | 0x8000_0000 } else { kind }))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 受けた形式はオブジェクトごとに一つの置き場を持ち、値は状態の中に収まる。
    #[test]
    fn writes_stay_inside_the_state(mouse in any::<bool>(), size in 0_u32..10, parts in prop::collection::vec(any_part(), 0..12)) {
        let size = size.saturating_mul(4);
        let gear = if mouse { Kind::Mouse } else { Kind::Keyboard };
        if let Some(custom) = assign(gear, size, &parts) {
            let used = custom.offsets.iter().filter(|&&offset| offset != UNUSED).count();
            let required = parts.iter().filter(|part| part.kind & 0x8000_0000 == 0).count();
            prop_assert!(used >= required && used <= parts.len());
            prop_assert!(custom.offsets.iter().all(|&offset| offset == UNUSED || offset < size));
            let written = state(&custom, |instance| if mouse && instance < 3 { Value::Axis(-1) } else { Value::Button(0x80) });
            prop_assert_eq!(written.len(), usize::try_from(size).unwrap());
        }
    }

    /// 重なったバイトには番号の一番小さいオブジェクトの値が残り、どのオブジェクトも置かれないバイトは変わらない。
    #[test]
    fn the_lowest_object_owns_a_byte(size in 1_u32..10, parts in prop::collection::vec(any_part(), 0..12), before: u8) {
        if let Some(custom) = assign(Kind::Keyboard, size.saturating_mul(4), &parts) {
            let mut state = vec![before; usize::try_from(custom.size()).unwrap()];
            custom.write(&mut state, |instance| Value::Button(u8::try_from(instance).unwrap()));
            for (at, byte) in (0_u32..).zip(&state) {
                let owner = (0..=u8::MAX).find(|instance| custom.offset_of(usize::from(*instance)) == Some(at));
                prop_assert_eq!(*byte, owner.unwrap_or(before));
            }
            prop_assert_eq!(custom.offset_of(256), None);
        }
    }
}
