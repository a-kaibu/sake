//! 画面の書き換えの周期: 描いたのに DC を返していないウィンドウの面をホストへ見せる。
//!
//! Windows の画面は、ウィンドウの DC を返したかどうかに依らず、描いた画素をすぐに映す (Windows 実機 guest/keptdc.golden)。
//! 一度得た DC を返さずに持ち続けて描くゲーム (体験版 0e23・f5b8 の ANIM のエンジン) もあるので、DC を返したときと
//! EndPaint のほかに、画面の書き換えの周期ごとにも、前に見せてから描いた面を見せる。

use sake_save::Save;
use kome::Instant;

use crate::win::{Env, Windows};

use super::display::FREQUENCY;
use super::{Hwnd, User};

/// 画面を一度書き換える間 (ナノ秒)。
const PERIOD: u64 = 15_625_000;

const _: () = assert!(1_000_000_000 % FREQUENCY == 0 && 1_000_000_000 / FREQUENCY == 15_625_000, "書き換えの周期が画面の周波数と違う");

/// 次の画面の書き換えの時刻 (ナノ秒)。始めは 0 で、書き換えるごとに一周期の後になる。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Refresh(u64);

impl Refresh {
    /// 時刻 `nanos` に、来ている書き換えを済ませる。
    ///
    /// # 契約
    /// - 拒む: 書き換えの時刻が来ていなければ偽で、何も変えない @kani(user_refresh_pass)
    /// - 後: 来ていれば真で、次の書き換えは `nanos` の一周期の後 (64 ビットに収まらなければその最大) @kani(user_refresh_pass)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (溢れれば最大にする)
    #[flux_rs::spec(fn(&mut Self, u64) -> bool)]
    pub(super) const fn pass(&mut self, nanos: u64) -> bool {
        let due = nanos >= self.0;
        if due {
            self.0 = nanos.saturating_add(PERIOD);
        }
        due
    }

    /// 次の書き換えの時刻 (ナノ秒)。
    ///
    /// # 契約
    /// - 後: [`Refresh::pass`] が真になる最も早い時刻 @kani(user_refresh_pass)
    ///
    /// 篩型で絞らない: 時刻はどの値でも
    pub(super) const fn next(self) -> u64 {
        self.0
    }
}

/// この周で画面の書き換えを確かめた証。[`Windows::refresh`] だけが作り、[`Windows::next_refresh`] が使い切るので、
/// 書き換えを確かめずに次の出来事を待つ実行統括はコンパイルできない。
#[must_use = "書き換えを確かめた証は next_refresh に渡す"]
pub(crate) struct Refreshed(());

impl User {
    /// 前に見せてから描いた面を持つウィンドウ。
    ///
    /// # 契約
    /// - 後: 前に見せてから描いた面を持つ、いちばん上のウィンドウの全て (番号の順) @test(a_window_drawn_through_a_kept_dc_reaches_the_host)
    fn unshown(&self) -> impl Iterator<Item = Hwnd> {
        self.windows.iter().filter_map(|(&hwnd, window)| window.drawn.unshown().then_some(hwnd))
    }
}

impl Windows {
    /// kome の今の時刻までに画面の書き換えの時刻が来ていれば、前に見せてから描いた面を全てホストへ見せる。
    ///
    /// # 契約
    /// - 後: 前に呼んでから書き換えの時刻が来ていれば、DC を返していないウィンドウの面も、描いたものは全てホストへの出力に足した。来ていなければ何もしない @test(a_window_drawn_through_a_kept_dc_reaches_the_host)
    /// - 変える: self, env
    pub(crate) fn refresh(&mut self, env: &mut Env<'_>) -> Refreshed {
        let user = &mut self.shared.user32;
        if !user.refresh.pass(env.kernel.now().nanos()) {
            return Refreshed(());
        }
        let drawn: Vec<Hwnd> = user.unshown().collect();
        for hwnd in drawn {
            super::paint::present(user, env, hwnd);
        }
        Refreshed(())
    }

    /// 見せていない面を次に見せる時刻。
    ///
    /// # 契約
    /// - 拒む: 前に見せてから描いた面が無ければ `None`
    /// - 後: 次の画面の書き換えの時刻 @test(a_window_drawn_through_a_kept_dc_reaches_the_host)
    pub(crate) fn next_refresh(&self, Refreshed(()): Refreshed) -> Option<Instant> {
        self.shared.user32.unshown().next().map(|_| Instant::from_nanos(self.shared.user32.refresh.next()))
    }
}

#[cfg(kani)]
mod proofs;
