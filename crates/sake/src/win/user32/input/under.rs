//! 画面の点の下で、マウスのメッセージを受けるウィンドウ。

use super::super::control::Mouse;
use super::super::family::WS_DISABLED;
use super::super::{Hwnd, Role, User};
use crate::win::user32::input::Point;

/// 点を含む見えるウィンドウの、奥を探すのに見るもの。
#[derive(Clone, Copy, Debug)]
struct Pane<'w> {
    role: &'w Role,
    /// 様式。
    style: u32,
    /// 子 (Z 順の上から)。
    children: &'w [Hwnd],
}

/// 点の下の子のウィンドウ。
enum Under {
    /// マウスのメッセージを受ける子。
    Takes(Hwnd),
    /// 動画を映すウィンドウ。
    Screen,
    /// マウスの受け方を測っていないコントロールかダイアログ (親が受けるとは限らない。[`super::over_child`] が断る)。
    Unmeasured,
}

/// Z 順の並び `order` から、点の下で最も奥の、マウスのメッセージを受ける子まで降りる。`pane` は、点を含む見えるウィンドウだけに答える。
///
/// # 契約
/// - 拒む: 点を含むウィンドウが並びに無いか、降りた先で動画を映すウィンドウが最も前なら `None`
/// - 後: 並びの最も前の点を含むウィンドウから、点を含む最も前の子へ、無くなるまで降りた先。マウスを通す Static ([`super::super::control::Mouse::Through`]) と、止めたゲストのクラスの子とコントロールは無いものとし、受け方を測っていない子の上ならその親 @test(the_pointer_reaches_the_deepest_shown_child)
///
/// 篩型で絞らない: 並びはどの長さでも (空なら `None`)
#[flux_rs::spec(fn<F>(&[Hwnd], F) -> Option<Hwnd>)]
fn deepest<'w, F: Fn(Hwnd) -> Option<Pane<'w>>>(order: &[Hwnd], pane: F) -> Option<Hwnd> {
    let mut at = order.iter().copied().find(|hwnd| pane(*hwnd).is_some())?;
    loop {
        let inner = pane(at)?.children.iter().copied().find_map(|child| match pane(child)?.role {
            // 止めた子は飛ばす (Windows 実機 guest/formstay.golden の point.disabled)。
            Role::Guest if pane(child)?.style & WS_DISABLED != 0 => None,
            Role::Guest => Some(Under::Takes(child)),
            Role::Screen => Some(Under::Screen),
            Role::Dialog(_) => Some(Under::Unmeasured),
            Role::Control(control) => match control.kind.mouse(pane(child)?.style) {
                Mouse::Takes => Some(Under::Takes(child)),
                Mouse::Through | Mouse::Stopped => None,
                Mouse::Unmeasured => Some(Under::Unmeasured),
            },
        });
        match inner {
            Some(Under::Takes(child)) => at = child,
            Some(Under::Screen) => return None,
            Some(Under::Unmeasured) | None => return Some(at),
        }
    }
}

impl User {
    /// 画面の点の下の、マウスのメッセージを受ける見えるウィンドウ (Z 順の前から)。
    ///
    /// マウスを受ける見える子 (ゲストのクラスの子とボタン) が点を含めば、その最も奥の子。動画を映すウィンドウ (`super::super::screen`) が点を含めば、メッセージは
    /// 動画のスレッドへ届いてそこで捨てられるので、受けるゲストのウィンドウは無い。
    ///
    /// # 契約
    /// - 拒む: 点の下に見えるウィンドウが無いか、動画を映すウィンドウがあれば `None`
    /// - 後: 点を含む見えるウィンドウのうち Z 順の最も前のものの、点を含む最も奥の、止めていない、マウスを受ける見える子 (無ければそれ自身) @test(sake::guests formstay::the_default_host_matches_windows) @test(the_input_scenario_matches_windows) @test(the_pointer_reaches_the_deepest_shown_child)
    #[must_use]
    pub fn window_at(&self, pt: Point) -> Option<Hwnd> {
        deepest(self.desktop.stack.front_first(), |hwnd| {
            let window = self.window(hwnd.0).filter(|window| window.visible && window.window.contains(pt.x, pt.y))?;
            Some(Pane { role: &window.role, style: window.style, children: &window.children })
        })
    }
}

impl User {
    /// 点 `pt` を含む、マウスを通すと見なした見えるコントロール: マウスを受けた `hwnd` の子と兄弟。
    ///
    /// # 契約
    /// - 後: `hwnd` とその親の子のうち、点を含む見えるもので [`Mouse::Through`] のもの @test(sake::guests ctlinput::the_default_host_matches_windows)
    pub(in crate::win::user32) fn seen_through(&self, hwnd: Hwnd, pt: Point) -> Vec<Hwnd> {
        let mut found = Vec::new();
        for owner in [Some(hwnd), self.parent_of(hwnd)].into_iter().flatten() {
            for child in self.window(owner.0).map_or(&[][..], |window| &window.children) {
                let through = self.window(child.0).is_some_and(|window| window.visible && window.window.contains(pt.x, pt.y) && matches!(&window.role, Role::Control(control) if control.kind.mouse(window.style) == Mouse::Through));
                if through {
                    found.push(*child);
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::user32::control::{Control, Kind};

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
                TOP => Pane { role: &Role::Guest, style: 0, children: &[FRONT_CHILD, BACK_CHILD] },
                BACK_CHILD => Pane { role: &Role::Guest, style: 0, children: &[GRANDCHILD] },
                FRONT_CHILD => Pane { role: &Role::Guest, style: 0, children: &[SCREEN] },
                SCREEN => Pane { role: &Role::Screen, style: 0, children: &[] },
                _ => Pane { role: &Role::Guest, style: 0, children: &[] },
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
        // 止めたコントロールは飛ばす (Windows 実機 guest/ctlinput.golden の over.stopped)。受け方を測っていない子の上なら、その親で止まる。
        let over = |style| {
            let role = Role::Control(Control::new(Kind::FrameStatic, 0));
            deepest(&[TOP], |hwnd| {
                Some(match hwnd {
                    TOP => Pane { role: &Role::Guest, style: 0, children: &[FRONT_CHILD, BACK_CHILD] },
                    FRONT_CHILD => Pane { role: &role, style, children: &[] },
                    _ => Pane { role: &Role::Guest, style: 0, children: &[] },
                })
            })
        };
        assert_eq!(over(WS_DISABLED), Some(BACK_CHILD));
        assert_eq!(over(0), Some(TOP));
        // 動画を映すウィンドウの上のメッセージは、ゲストのどのウィンドウも受けない。
        assert_eq!(find(&[TOP, FRONT_CHILD, SCREEN]), None);
    }
}
