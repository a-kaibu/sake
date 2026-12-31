//! 絵の数と後ろの絵を調べる、塊のたどり。

use super::super::{Found, Held, Step as Walked, Walk};
use super::{number, Animation, Goal, Step, Walking};

impl Animation {
    /// 知っている最後の絵の画素を飛ばして、次の絵へ向かう。
    ///
    /// # 契約
    /// - 拒む: 画素の読みが失敗した後は `Unmeasured` @test(sake_windowscodecs_core::incoming::gif::animation::tests::a_failed_pixel_read_leaves_zeros)
    /// - 後: 次にすること @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
    pub(super) fn onwards(&mut self, goal: Goal, passed: bool) -> Step {
        // 画素の読みが失敗した後のたどりは測っていない。
        if self.failed {
            return Step::Unmeasured;
        }
        let Some(data) = self.frame(number(self.later.len())).map(Found::data) else { return Step::Unmeasured };
        let held = self.window();
        let (walk, step) = Walk::onwards(self.found.screen.clone(), held, data, self.loading);
        self.walking = Some(Walking { walk, goal, passed });
        self.walked(step)
    }

    /// 塊をたどる次の一歩。
    ///
    /// # 契約
    /// - 拒む: 無い絵を、ほかの絵を通って尋ねた形と、流れの呼び出しの失敗は `Unmeasured`
    /// - 後: 呼び出し、分かった、無い、のどれか @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
    pub(super) fn walked(&mut self, step: Walked) -> Step {
        let Some(mut walking) = self.walking.take() else { return Step::Unmeasured };
        match step {
            Walked::Ask(ask) => {
                self.walking = Some(walking);
                Step::Ask(ask)
            }
            Walked::Found(mut found) => {
                self.held = Some(Held { from: found.from, window: core::mem::take(&mut found.window), position: walking.walk.position, used: found.data() });
                found.screen = Vec::new();
                self.later.push(found);
                if walking.goal == Goal::Frame(number(self.later.len())) {
                    return Step::Known;
                }
                self.onwards(walking.goal, true)
            }
            Walked::Cut => {
                // 切れた所まで調べても、Windows は数え終えたことにしない。
                let walk = &mut walking.walk;
                self.held = Some(Held { from: walk.from, window: core::mem::take(&mut walk.window), position: walk.position, used: u64::MAX });
                match walking.goal {
                    Goal::Count => Step::Known,
                    Goal::Frame(_) => Step::Short,
                }
            }
            Walked::Ended => {
                // 無い絵を尋ねて終わりの印を見ても、Windows は数え終えたことにしない。
                self.counted |= walking.goal == Goal::Count;
                let walk = &mut walking.walk;
                let used = walk.block.saturating_add(1);
                self.held = Some(Held { from: walk.from, window: core::mem::take(&mut walk.window), position: walk.position, used });
                match walking.goal {
                    Goal::Count => Step::Known,
                    // 絵を通って終わりの印を見た後の Windows は、中身の無い絵を返す。
                    Goal::Frame(_) if walking.passed => Step::Unmeasured,
                    Goal::Frame(_) => Step::Missing,
                }
            }
            Walked::Loaded(_) | Walked::Failed(_) | Walked::Unmeasured => Step::Unmeasured,
        }
    }
}
