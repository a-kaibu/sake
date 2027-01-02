//! ダイアログを作る 8 つの関数の、名前で決まること。

use sake_winapi::encoding::Encoding;
use sake_save::Save;

use crate::dialog::state::Mode;

/// ダイアログを作る関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Row {
    /// DialogBoxParamA。
    BoxA,
    /// DialogBoxParamW。
    BoxW,
    /// DialogBoxIndirectParamA。
    BoxIndirectA,
    /// DialogBoxIndirectParamW。
    BoxIndirectW,
    /// CreateDialogParamA。
    CreateA,
    /// CreateDialogParamW。
    CreateW,
    /// CreateDialogIndirectParamA。
    CreateIndirectA,
    /// CreateDialogIndirectParamW。
    CreateIndirectW,
}

impl Row {
    /// 開き方。
    ///
    /// # 契約
    /// - 後: DialogBox の関数はモーダル、CreateDialog の関数はモードレス @test(dialog::open::tests::the_name_decides_the_opening)
    #[must_use]
    pub const fn mode(self) -> Mode {
        match self {
            Self::BoxA | Self::BoxW | Self::BoxIndirectA | Self::BoxIndirectW => Mode::Modal,
            Self::CreateA | Self::CreateW | Self::CreateIndirectA | Self::CreateIndirectW => Mode::Modeless,
        }
    }

    /// 関数の文字種。
    ///
    /// # 契約
    /// - 後: 名前が W で終わる関数だけ W 版 @test(dialog::open::tests::the_name_decides_the_opening)
    #[must_use]
    pub const fn encoding(self) -> Encoding {
        match self {
            Self::BoxW | Self::BoxIndirectW | Self::CreateW | Self::CreateIndirectW => Encoding::Wide,
            Self::BoxA | Self::BoxIndirectA | Self::CreateA | Self::CreateIndirectA => Encoding::Ansi,
        }
    }

    /// 関数の名前 (扱わない使い方の報告)。
    ///
    /// # 契約
    /// - 後: 表の行の名前 @test(dialog::open::tests::the_name_decides_the_opening)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::BoxA => "DialogBoxParamA",
            Self::BoxW => "DialogBoxParamW",
            Self::BoxIndirectA => "DialogBoxIndirectParamA",
            Self::BoxIndirectW => "DialogBoxIndirectParamW",
            Self::CreateA => "CreateDialogParamA",
            Self::CreateW => "CreateDialogParamW",
            Self::CreateIndirectA => "CreateDialogIndirectParamA",
            Self::CreateIndirectW => "CreateDialogIndirectParamW",
        }
    }

    /// 無い資源の名前の答え (モーダルは -1、モードレスは NULL)。
    ///
    /// # 契約
    /// - 後: モーダルは 0xFFFFFFFF、モードレスは 0 @test(dialog::open::tests::the_name_decides_the_opening)
    #[must_use]
    pub const fn missing(self) -> u32 {
        match self.mode() {
            Mode::Modal | Mode::Sheet => u32::MAX,
            Mode::Modeless => 0,
        }
    }
}
