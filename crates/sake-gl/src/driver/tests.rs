use core::num::NonZeroU32;

use kome::{InstanceId, ThreadId};
use proptest::prelude::*;
use sake_gdi32_core::dc::Hgdi;
use sake_geom::Size;

use super::Driver;
use super::calls::Wgl;
use sake_ordered::BTreeMap;
use sake_winapi::guest::Guest;
use crate::enable::Mask;
use crate::held::ContextHandle;
use crate::hint::HintRect;
use crate::surface::{Aim, Refused, Target, Usage, WindowHandle};

pub(crate) fn thread(number: u32) -> ThreadId {
    ThreadId::saved(number, NonZeroU32::MIN, InstanceId::new(1))
}

/// 幅 `width`、高さ `height` のウィンドウの DC。
pub(crate) const fn window(size: Size<u32>) -> Aim {
    Aim::Live { target: Target::Window(WindowHandle(1)), depth: 32, size }
}

/// 単面の形式で、1 番のスレッドの今の文脈を持つウィンドウ。
pub(crate) fn single(size: Size<u32>) -> (Driver, Aim) {
    let (mut driver, aim) = (Driver::default(), window(size));
    driver.set(aim, 1).unwrap();
    let context = ContextHandle(driver.create(aim).unwrap().value);
    driver.make_current(thread(1), Hgdi(5), aim, context).unwrap();
    (driver, aim)
}

/// 1 番のスレッドが opengl32 を呼ぶときの状態。
pub(crate) fn wgl<'a>(driver: &'a mut Driver, memory: &'a mut BTreeMap<u32, u8>) -> Wgl<'a> {
    Wgl { driver, thread: thread(1), exact: false, loaded: true, guest: Guest::sole(memory) }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]
    /// 形式を選んで文脈を作り、今のものにしたスレッドだけがそれを使う。面は描く先の大きさになり、消せば外れる。
    #[test]
    fn a_context_is_used_by_one_thread(width in 1_u32..32, height in 1_u32..32) {
        let (mut driver, aim) = (Driver::default(), window(Size { width, height }));
        prop_assert_eq!(driver.create(aim).unwrap().error, Some(Refused::InvalidPixelFormat));
        prop_assert_eq!(driver.set(aim, 1).unwrap().value, 1);
        let context = ContextHandle(driver.create(aim).unwrap().value);
        prop_assert_eq!(driver.usage(thread(1), context), Usage::Free);
        prop_assert_eq!(driver.make_current(thread(1), Hgdi(5), aim, context).unwrap().value, 1);
        let target = Target::Window(WindowHandle(1));
        prop_assert!(driver.is_current(thread(1)) && !driver.is_current(thread(2)));
        prop_assert_eq!(driver.user_of(context), Some(thread(1)));
        prop_assert_eq!(driver.known_usage(thread(2), context), Some(Usage::Elsewhere));
        prop_assert_eq!(driver.surface(target).map(crate::frame::Frame::size), Some(Size { width, height }));
        let (dc, aimed, number) = driver.aimed(thread(1)).unwrap();
        prop_assert_eq!((dc, aimed), (Hgdi(5), target));
        prop_assert_eq!(driver.chosen(target), Some(number));
        prop_assert!(driver.stage(thread(1)).is_some() && driver.current_state(thread(1)).is_some());
        prop_assert!(driver.current(thread(1)).is_some_and(|current| current.context == context));
        let linked = matches!(driver.seen(aim), crate::surface::Seen::Live { linked: true, .. });
        prop_assert!(linked);
        prop_assert_eq!(driver.delete(thread(2), context).value, 0);
        driver.thread_exited(thread(1));
        prop_assert!(!driver.is_current(thread(1)));
        prop_assert_eq!(driver.delete(thread(1), context).value, 1);
        prop_assert_eq!(driver.known_usage(thread(1), context), None);
    }

    /// 面の大きさは合わせるたびに変わり、知らせた四角は裏の面のある描く先だけが一度返す。
    #[test]
    fn surfaces_fit_and_keep_hints(width in 1_u32..16, height in 1_u32..16, x in any::<i32>()) {
        let (mut driver, aim) = (Driver::default(), window(Size { width: 4, height: 4 }));
        let target = Target::Window(WindowHandle(1));
        driver.set(aim, 1).unwrap();
        let number = driver.chosen(target).unwrap();
        driver.fit(target, number, Size { width, height });
        prop_assert_eq!(driver.surface_mut(target).map(|frame| frame.size()), Some(Size { width, height }));
        let context = ContextHandle(driver.create(aim).unwrap().value);
        driver.make_current(thread(1), Hgdi(5), aim, context).unwrap();
        let rect = HintRect { x, y: 0, width: 1, height: 1 };
        driver.hint(thread(1), rect);
        let back = driver.surface(target).is_some_and(|frame| !frame.pixels(crate::frame::Plane::Back).is_empty());
        prop_assert_eq!(driver.take_hints(target).len(), usize::from(back));
        prop_assert!(driver.take_hints(target).is_empty());
    }

    /// 放すと文脈も形式も無くなる。
    #[test]
    fn unloading_forgets(asked in any::<bool>()) {
        let (mut driver, aim) = (Driver { asked, ..Driver::default() }, window(Size { width: 4, height: 4 }));
        driver.set(aim, 1).unwrap();
        driver.unload();
        prop_assert!(driver.chosen(Target::Window(WindowHandle(1))).is_none());
        prop_assert_eq!(driver.asked, asked);
    }

    /// 一度も今のものにしていない文脈は写せず、今のものにした文脈は写せる。組にできるのは他の文脈だけ。
    #[test]
    fn contexts_are_copied_and_shared(mask in any::<u32>()) {
        let (mut driver, aim) = (Driver::default(), window(Size { width: 4, height: 4 }));
        driver.set(aim, 1).unwrap();
        let first = ContextHandle(driver.create(aim).unwrap().value);
        let second = ContextHandle(driver.create(aim).unwrap().value);
        prop_assert!(driver.copy(thread(1), (first, second), Mask(mask)).is_err());
        driver.make_current(thread(1), Hgdi(5), aim, first).unwrap();
        driver.make_current(thread(1), Hgdi(5), aim, ContextHandle(0)).unwrap();
        prop_assert_eq!(driver.copy(thread(1), (first, second), Mask(mask)).unwrap().value, 1);
        prop_assert!(driver.share((first, first)).is_err());
        prop_assert_eq!(driver.share((first, second)).unwrap().value, 1);
    }
}
