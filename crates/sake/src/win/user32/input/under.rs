//! 画面の点の下で、マウスのメッセージを受けるウィンドウ。

use super::super::family::WS_DISABLED;
use super::super::{Family, Hwnd, Role, User};
use crate::win::user32::input::Point;

/// 点を含む見えるウィンドウの、奥を探すのに見るもの。
#[derive(Clone, Copy, Debug)]
struct Pane<'w> {
    role: &'w Role,
    /// 子 (Z 順の上から)。
    children: &'w [Hwnd],
}

/// 点の下の子のウィンドウ。
enum Under {
    /// ゲストのクラスの子かコントロール。
    Child(Hwnd),
    /// 動画を映すウィンドウ。
    Screen,
}

/// Z 順の並び `order` から、点の下で最も奥のゲストのクラスの子かコントロールまで降りる。`pane` は、点を含む見えるウィンドウだけに答える。
///
/// # 契約
/// - 拒む: 点を含むウィンドウが並びに無いか、降りた先で動画を映すウィンドウが最も前なら `None`
/// - 後: 並びの最も前の点を含むウィンドウから、点を含む最も前のゲストのクラスの子かコントロールへ、無くなるまで降りた先 @test(the_pointer_reaches_the_deepest_shown_child)
///
/// 篩型で絞らない: 並びはどの長さでも (空なら `None`)
#[flux_rs::spec(fn<F>(&[Hwnd], F) -> Option<Hwnd>)]
fn deepest<'w, F: Fn(Hwnd) -> Option<Pane<'w>>>(order: &[Hwnd], pane: F) -> Option<Hwnd> {
    let mut at = order.iter().copied().find(|hwnd| pane(*hwnd).is_some())?;
    loop {
        let inner = pane(at)?.children.iter().copied().find_map(|child| match pane(child)?.role {
            Role::Control(control) if control.kind.passes_mouse() => None,
            Role::Guest | Role::Control(_) => Some(Under::Child(child)),
            Role::Screen => Some(Under::Screen),
            Role::Dialog(_) => None,
        });
        match inner {
            Some(Under::Child(child)) => at = child,
            Some(Under::Screen) => return None,
            None => return Some(at),
        }
    }
}

impl User {
    /// 画面の点の下の、マウスのメッセージを受ける見えるウィンドウ (Z 順の前から)。
    ///
    /// 見えるゲストのクラスの子かコントロールが点を含めば、その最も奥の子 (マウスを通すコントロール [`super::super::control::Kind::passes_mouse`] は無いのと同じ)。動画を映すウィンドウ (`super::super::screen`) が点を含めば、メッセージは
    /// 動画のスレッドへ届いてそこで捨てられるので、受けるゲストのウィンドウは無い。
    ///
    /// # 契約
    /// - 拒む: 点の下に見えるウィンドウが無いか、動画を映すウィンドウがあれば `None`
    /// - 後: 点を含む見えるウィンドウのうち Z 順の最も前のものの、点を含む最も奥の、止めていない見えるゲストのクラスの子かコントロール (無ければそれ自身) @test(sake::guests formstay::the_default_host_matches_windows) @test(the_input_scenario_matches_windows) @test(sake::guests dxclick::the_default_host_matches_windows) @test(the_pointer_reaches_the_deepest_shown_child)
    #[must_use]
    pub fn window_at(&self, pt: Point) -> Option<Hwnd> {
        deepest(&self.desktop.zorder, |hwnd| {
            let window = self.window(hwnd.0).filter(|window| window.visible && window.window.contains(pt.x, pt.y))?;
            // 止めた子は飛ばす (Windows 実機 guest/formstay.golden の point.disabled)。
            if matches!(window.family, Family::Child { .. }) && window.style & WS_DISABLED != 0 {
                return None;
            }
            Some(Pane { role: &window.role, children: &window.children })
        })
    }
}

/// マウスのメッセージの宛先を、捕まえたウィンドウ `capture`、点の下のウィンドウ `under`、ボタンの出来事か押している間か (`held`)
/// から決める。
///
/// # 契約
/// - 拒む: 宛先が無ければ `None`
/// - 後: 捕まえていて、`under` があるか `held` なら捕まえたウィンドウと `true`。捕まえていなければ `under` と `false` @kani(user_mouse_aim)
///
/// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
#[flux_rs::spec(fn(Option<Hwnd>, Option<Hwnd>, bool) -> Option<(Hwnd, bool)>)]
pub(super) const fn aim(capture: Option<Hwnd>, under: Option<Hwnd>, held: bool) -> Option<(Hwnd, bool)> {
    match (capture, under) {
        (Some(hwnd), Some(_)) => Some((hwnd, true)),
        (Some(hwnd), None) if held => Some((hwnd, true)),
        (Some(_) | None, None) => None,
        (None, Some(hwnd)) => Some((hwnd, false)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOP: Hwnd = Hwnd(1);
    const BACK: Hwnd = Hwnd(2);
    const FRONT_CHILD: Hwnd = Hwnd(3);
    const BACK_CHILD: Hwnd = Hwnd(4);
    const GRANDCHILD: Hwnd = Hwnd(5);
    const SCREEN: Hwnd = Hwnd(6);

    /// 点を含む見えるウィンドウを `held` に限った、二つの重なるウィンドウと子の家族で探す。
    fn find(held: &[Hwnd]) -> Option<Hwnd> {
        deepest(&[TOP, BACK], |hwnd| {
            let pane = match hwnd {
                TOP => Pane { role: &Role::Guest, children: &[FRONT_CHILD, BACK_CHILD] },
                BACK_CHILD => Pane { role: &Role::Guest, children: &[GRANDCHILD] },
                FRONT_CHILD => Pane { role: &Role::Guest, children: &[SCREEN] },
                SCREEN => Pane { role: &Role::Screen, children: &[] },
                _ => Pane { role: &Role::Guest, children: &[] },
            };
            held.contains(&hwnd).then_some(pane)
        })
    }

    #[test]
    fn the_pointer_reaches_the_deepest_shown_child() {
        assert_eq!(find(&[]), None);
        assert_eq!(find(&[BACK]), Some(BACK));
        assert_eq!(find(&[TOP, BACK]), Some(TOP));
        assert_eq!(find(&[TOP, FRONT_CHILD, BACK_CHILD, GRANDCHILD]), Some(FRONT_CHILD));
        assert_eq!(find(&[TOP, BACK_CHILD, GRANDCHILD]), Some(GRANDCHILD));
        // 見えないか点を含まない子の中の子へは降りない。
        assert_eq!(find(&[TOP, GRANDCHILD]), Some(TOP));
        // 動画を映すウィンドウの上のメッセージは、ゲストのどのウィンドウも受けない。
        assert_eq!(find(&[TOP, FRONT_CHILD, SCREEN]), None);
    }
}
