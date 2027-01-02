//! ウィンドウごとの印: UI の状態を隠すか、終了を止める理由、開いた IME の状態の窓、活性でなくなった回数とその時のマウスの動き。
//!
//! どれも多くのウィンドウは持たないので、持つウィンドウだけをキーにした表に覚える。覚えの無いウィンドウは偽と 0。

#[cfg(test)]
mod tests;

pub mod shutdown;

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::Hwnd;

use crate::pointer::Moves;

/// UI の状態 (WM_QUERYUISTATE) で隠しているもの。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Cues {
    /// フォーカスの点線 (UISF_HIDEFOCUS)。
    pub focus: bool,
    /// 操作の文字の下線 (UISF_HIDEACCEL)。
    pub accel: bool,
}

impl Cues {
    /// 両方を `hidden` にした状態。
    #[must_use]
    pub const fn both(hidden: bool) -> Self {
        Self { focus: hidden, accel: hidden }
    }
}

/// 一つのウィンドウの印。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
struct Held {
    /// フォーカスの点線と下線を隠すか。
    cues: Cues,
    /// 終了を止める理由を持つ (ShutdownBlockReasonCreate)。
    shutdown_reason: bool,
    /// 入力の焦点を得たとき見えていて、入力文脈の状態の窓を開いた (開いていなければ、WM_IME_SETCONTEXT の既定の処理は得たときも
    /// 失ったときも知らせない。ウィンドウが自分で処理して既定の処理に渡さなくても開く、guest/input.golden)。
    ime_status_open: bool,
    /// WM_SIZE と WM_MOVE をまだ送っていない (Windows 実機: 重なるウィンドウは作成で送らず、見せるときに送る)。
    size_pending: bool,
    /// 一度は見せた。作ったばかりの持たれるウィンドウを初めて見せるときは、順が変わらない (guest/twotop.golden の show.c)。
    shown_once: bool,
    /// 持ち主の ShowOwnedPopups か WM_SHOWWINDOW の SW_PARENTCLOSING で隠した。
    hidden_by_owner: bool,
    /// WM_ACTIVATE (WA_INACTIVE) が届いた回数。前面に結び付いた資源 (DirectInput の DISCL_FOREGROUND の取得) は、覚えた数と
    /// 比べて前面を失ったことを知る。Windows 実機 guest/dinputfg.golden: 前面が別のスレッドのウィンドウへ移っても、この
    /// メッセージが届くまでは失わない。
    deactivations: u32,
    /// 最後に WM_ACTIVATE (WA_INACTIVE) が届いたときのマウスの動きの合計。失った DirectInput の取得の絶対の軸は、ここまでの
    /// 動きを数える。
    left: Moves,
    /// 取り出す WM_DWMNCRENDERINGCHANGED の前に、DXGI の全画面の切り替えの後の枠の作り直しをする。
    reframe: Option<Reframing>,
}

/// DXGI の全画面の切り替えの後の、枠の作り直しの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Reframing {
    /// 全画面にした後。
    Entered,
    /// 全画面から戻した後 (枠を塗り直す知らせがもう一度続く)。
    Left,
}

/// 印を持つウィンドウの表。
#[derive(Debug, Default, Save)]
pub struct WindowMarks(BTreeMap<Hwnd, Held>);

impl WindowMarks {
    /// 次の WM_DWMNCRENDERINGCHANGED の前の枠の作り直しを覚える。
    ///
    /// # 契約
    /// - 後: `hwnd` の作り直しだけが `reframing` になる @test(the_reframing_is_taken_once)
    pub fn set_reframing(&mut self, hwnd: Hwnd, reframing: Reframing) {
        self.change(hwnd, |held| held.reframe = Some(reframing));
    }

    /// 覚えた作り直しを取り出して忘れる。
    ///
    /// # 契約
    /// - 後: 覚えた形を返し、その後は無い @test(the_reframing_is_taken_once)
    pub fn take_reframing(&mut self, hwnd: Hwnd) -> Option<Reframing> {
        let taken = self.held(hwnd).reframe;
        if taken.is_some() {
            self.change(hwnd, |held| held.reframe = None);
        }
        taken
    }

    /// WM_SIZE と WM_MOVE をまだ送っていないか。
    ///
    /// # 契約
    /// - 後: 置いた真偽 (置いていなければ偽) @test(the_marks_follow_the_window_records)
    #[must_use]
    pub fn size_pending(&self, hwnd: Hwnd) -> bool {
        self.held(hwnd).size_pending
    }

    /// WM_SIZE と WM_MOVE をまだ送っていないかを置く。
    ///
    /// # 契約
    /// - 後: `hwnd` のこの印だけが `pending` になる @test(the_marks_follow_the_window_records)
    pub fn set_size_pending(&mut self, hwnd: Hwnd, pending: bool) {
        self.change(hwnd, |held| held.size_pending = pending);
    }

    /// 一度は見せたか。
    ///
    /// # 契約
    /// - 後: [`WindowMarks::set_shown`] を呼んだなら真 @test(sake::guests twotop::the_default_host_matches_windows)
    #[must_use]
    pub fn shown_once(&self, hwnd: Hwnd) -> bool {
        self.held(hwnd).shown_once
    }

    /// 見せたことを覚える。
    ///
    /// # 契約
    /// - 後: `hwnd` のこの印だけが真になる @test(sake::guests showactive::the_default_host_matches_windows)
    pub fn set_shown(&mut self, hwnd: Hwnd) {
        self.change(hwnd, |held| held.shown_once = true);
    }

    /// 持ち主の都合で隠したか。
    ///
    /// # 契約
    /// - 後: [`WindowMarks::set_hidden_by_owner`] で置いた真偽 @test(the_marks_follow_the_window_records)
    #[must_use]
    pub fn hidden_by_owner(&self, hwnd: Hwnd) -> bool {
        self.held(hwnd).hidden_by_owner
    }

    /// 持ち主の都合で隠したかを置く。
    ///
    /// # 契約
    /// - 後: `hwnd` のこの印だけが `hidden` になる @test(the_marks_follow_the_window_records)
    pub fn set_hidden_by_owner(&mut self, hwnd: Hwnd, hidden: bool) {
        self.change(hwnd, |held| held.hidden_by_owner = hidden);
    }

    /// `hwnd` の印 (覚えが無ければ既定)。
    ///
    /// # 契約
    /// - 後: 置いた印 @test(the_marks_follow_the_window_records)
    fn held(&self, hwnd: Hwnd) -> Held {
        self.0.get(&hwnd).copied().absent_default(Absent::NotFound)
    }

    /// `hwnd` の印を `change` で変える。印が全て既定になったウィンドウは表から外す。
    ///
    /// # 契約
    /// - 後: `change` の答え。表は既定でない印だけを持つ @test(the_marks_follow_the_window_records)
    fn change<T>(&mut self, hwnd: Hwnd, change: impl FnOnce(&mut Held) -> T) -> T {
        let mut held = self.held(hwnd);
        let answer = change(&mut held);
        if held == Held::default() {
            self.0.remove(&hwnd);
        } else {
            self.0.insert(hwnd, held);
        }
        answer
    }

    /// `hwnd` が UI の状態を隠すか。
    ///
    /// # 契約
    /// - 後: 置いた値 @test(the_marks_follow_the_window_records)
    #[must_use]
    pub fn cues(&self, hwnd: Hwnd) -> Cues {
        self.held(hwnd).cues
    }

    /// `hwnd` の UI の状態を `value` にする。
    ///
    /// # 契約
    /// - 後: `hwnd` のこの印だけが `value` @test(the_marks_follow_the_window_records)
    pub fn set_cues(&mut self, hwnd: Hwnd, value: Cues) {
        self.change(hwnd, |held| held.cues = value);
    }

    /// `hwnd` が終了を止める理由を持つか。
    ///
    /// # 契約
    /// - 後: 置いた値 @test(the_marks_follow_the_window_records)
    #[must_use]
    pub fn shutdown_reason(&self, hwnd: Hwnd) -> bool {
        self.held(hwnd).shutdown_reason
    }

    /// `hwnd` が終了を止める理由を持つかを `value` にする。
    ///
    /// # 契約
    /// - 後: `hwnd` のこの印だけが `value` @test(the_marks_follow_the_window_records)
    pub fn set_shutdown_reason(&mut self, hwnd: Hwnd, value: bool) {
        self.change(hwnd, |held| held.shutdown_reason = value);
    }

    /// `hwnd` が入力文脈の状態の窓を開いたか。
    ///
    /// # 契約
    /// - 後: 置いた値 @test(the_marks_follow_the_window_records)
    #[must_use]
    pub fn ime_status_open(&self, hwnd: Hwnd) -> bool {
        self.held(hwnd).ime_status_open
    }

    /// `hwnd` が状態の窓を開いたかを `value` にする。
    ///
    /// # 契約
    /// - 後: 前の値を返し、`hwnd` のこの印だけが `value` @test(the_marks_follow_the_window_records)
    pub fn set_ime_status_open(&mut self, hwnd: Hwnd, value: bool) -> bool {
        self.change(hwnd, |held| core::mem::replace(&mut held.ime_status_open, value))
    }

    /// `hwnd` に WM_ACTIVATE (WA_INACTIVE) が届いた回数。
    ///
    /// # 契約
    /// - 後: [`WindowMarks::deactivated`] を呼んだ回数 @test(the_marks_follow_the_window_records)
    #[must_use]
    pub fn deactivations(&self, hwnd: Hwnd) -> u32 {
        self.held(hwnd).deactivations
    }

    /// 最後に `hwnd` が活性でなくなったときのマウスの動きの合計。
    ///
    /// # 契約
    /// - 後: 最後の [`WindowMarks::deactivated`] の値 (呼んでいなければ動き無し) @test(the_marks_follow_the_window_records)
    #[must_use]
    pub fn left(&self, hwnd: Hwnd) -> Moves {
        self.held(hwnd).left
    }

    /// `hwnd` に WM_ACTIVATE (WA_INACTIVE) が届いた。今のマウスの動きの合計 `moves` を覚えて、回数を返す。
    ///
    /// # 契約
    /// - 拒む: 回数が 32 ビットを超えれば `None` で何も変えない
    /// - 後: 回数が一つ増え、動きが `moves` @test(the_marks_follow_the_window_records)
    pub fn deactivated(&mut self, hwnd: Hwnd, moves: Moves) -> Option<u32> {
        self.change(hwnd, |held| {
            held.deactivations = held.deactivations.checked_add(1)?;
            held.left = moves;
            Some(held.deactivations)
        })
    }

    /// 壊したウィンドウ `hwnd` の印を捨てる。
    ///
    /// # 契約
    /// - 後: `hwnd` は覚えの無いウィンドウと同じ。他は変わらない @test(the_marks_follow_the_window_records)
    pub fn forget(&mut self, hwnd: Hwnd) {
        self.0.remove(&hwnd);
    }
}
