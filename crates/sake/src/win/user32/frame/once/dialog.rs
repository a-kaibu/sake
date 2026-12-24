//! ダイアログとその子が済ませる、プロセスで一度だけの準備 (Windows 実機 guest/dlgfirst.golden・dlgcombo.golden・
//! dlgrich.golden・oncedialog.golden)。

use super::{History, MetricsOnce};

/// ダイアログの子を作ると済む準備。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prepares {
    /// 済ませない。
    Nothing,
    /// 最初の SM_CXSIZE の準備。
    Size,
    /// 最初の SM_CXSIZE の準備と、最初のダイアログの準備。
    SizeAndDialog,
}

impl MetricsOnce {
    /// ダイアログの子を作ったときの準備を済ませる。
    ///
    /// # 契約
    /// - 後: `prepares` の準備を済みにし、他は変えない @kani(user_metrics_control_created)
    /// - 変える: self
    pub const fn control_created(&mut self, prepares: Prepares) {
        match prepares {
            Prepares::Nothing => {}
            Prepares::Size => self.sized = History::Done,
            Prepares::SizeAndDialog => {
                self.sized = History::Done;
                self.dialog = true;
            }
        }
    }

    /// ウィンドウにフォーカスを当てたときの準備を済ませる: 最初のダイアログの準備が済む (Windows 実機
    /// guest/focusdlgfirst.golden)。題名の欄に触ることでは済まない (guest/capdlgfirst.golden)。
    ///
    /// # 契約
    /// - 後: 最初のダイアログの準備を済みにし、他は変えない @kani(user_metrics_focused) @test(sake::guests focusdlgfirst::the_default_host_matches_windows)
    /// - 変える: self
    pub const fn focused(&mut self) {
        self.dialog = true;
    }

    /// プロセスで最初のダイアログの準備を済ませる。riched32.dll を読み込んでいる (`rich`) なら、その読み込みで済んでいる
    /// (Windows 実機 guest/dlgfirst.golden・dlgrich.golden)。
    ///
    /// # 契約
    /// - 後: まだで `rich` でなければ真 (呼び手が最後のエラーを 0 にする)、他は偽。どちらも済みにする @kani(user_metrics_first_dialog)
    /// - 変える: self
    pub const fn first_dialog(&mut self, rich: bool) -> bool {
        let first = !self.dialog && !rich;
        self.dialog = true;
        first
    }
}
