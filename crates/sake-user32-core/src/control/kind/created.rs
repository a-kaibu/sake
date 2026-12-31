//! ダイアログの子として作ったコントロールが残すもの (最後のエラーと、プロセスで一度だけの準備)。

use sake_winapi::error::WinError;

use super::Kind;
use crate::control::Prepares;
use crate::control::style::WS_VSCROLL;

impl Kind {
    /// ダイアログの子として作ったときに残る最後のエラー (Windows 実機 guest/oncedialog.golden の子の種類ごとのダイアログ:
    /// 進み具合の棒 (comctl32) だけが ERROR_INVALID_HANDLE を残し、他は変えない。guest/richedit.golden の create: RICHEDIT は
    /// ERROR_ACCESS_DENIED を残す)。
    ///
    /// # 契約
    /// - 拒む: 進み具合の棒と RICHEDIT の他は `None` (最後のエラーを変えない) @test(sake::guests oncedialog::the_default_host_matches_windows)
    /// - 後: 進み具合の棒は ERROR_INVALID_HANDLE、RICHEDIT は ERROR_ACCESS_DENIED @test(sake::guests oncedialog::the_default_host_matches_windows) @test(sake::guests richedit::the_default_host_matches_windows)
    #[must_use]
    pub const fn created_error(&self) -> Option<WinError> {
        match self {
            Self::Progress { .. } | Self::ThemedProgress { .. } => Some(WinError::INVALID_HANDLE),
            Self::RichEdit { .. } => Some(WinError::ACCESS_DENIED),
            Self::TextStatic | Self::ImageStatic { .. } | Self::IconStatic { .. } | Self::EtchedStatic { .. } | Self::FrameStatic | Self::PushButton { .. } | Self::OwnerButton | Self::CheckBox { .. } | Self::GroupBox | Self::Edit { .. } | Self::ComboBox { .. } | Self::MessageText | Self::ScrollBar { .. } | Self::ListBox { .. } => None,
        }
    }

    /// 様式 `style` のダイアログの子として作ると済む、プロセスで一度だけの準備 (Windows 実機 guest/dlgfirst.golden・dlgcombo.golden・
    /// dlgrich.golden・oncedialog.golden・childdlgerr.golden)。最初の SM_CXSIZE の準備は、縦のスクロールバーを作る子が済ませる。
    ///
    /// # 契約
    /// - 後: 進み具合の棒は最初の SM_CXSIZE と最初のダイアログの準備、WS_VSCROLL のある Edit・コンボボックス・RICHEDIT は最初の SM_CXSIZE の準備、他は無し @test(sake::guests dlgrich::the_default_host_matches_windows) @test(sake::guests dlgfirst::the_default_host_matches_windows) @test(sake::guests dlgcombo::the_default_host_matches_windows) @test(sake::guests oncedialog::the_default_host_matches_windows) @test(sake::guests childdlgerr::the_default_host_matches_windows) @kani(user_control_prepares)
    #[must_use]
    pub const fn prepares(&self, style: u32) -> Prepares {
        match self {
            Self::Progress { .. } | Self::ThemedProgress { .. } => Prepares::SizeAndDialog,
            Self::Edit { .. } | Self::ComboBox { .. } | Self::RichEdit { .. } => if style & WS_VSCROLL != 0 { Prepares::Size } else { Prepares::Nothing },
            Self::TextStatic | Self::ImageStatic { .. } | Self::IconStatic { .. } | Self::EtchedStatic { .. } | Self::FrameStatic | Self::PushButton { .. } | Self::OwnerButton | Self::CheckBox { .. } | Self::GroupBox | Self::MessageText | Self::ScrollBar { .. } | Self::ListBox { .. } => Prepares::Nothing,
        }
    }
}
