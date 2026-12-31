//! 箱の手続きが呼ぶ export。

/// 箱が呼ぶ DLL の関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Export {
    /// DialogBoxIndirectParamA。
    DialogBox,
    /// CreateWindowExA。
    CreateWindow,
    /// GetDlgItem。
    Item,
    /// SetWindowPos。
    Position,
    /// SendMessageA。
    Send,
    /// SetWindowTextA。
    SetText,
    /// EnableWindow。
    Enable,
    /// SetWindowLongA。
    SetLong,
    /// SetFocus。
    Focus,
    /// EndDialog。
    EndDialog,
    /// comctl32 の SystemImageList。
    ImageList,
    /// DLL を読み込む。
    LoadLibrary,
}

impl Export {
    /// export の名前。
    ///
    /// # 契約
    /// - 後: DLL の export の名前 @test(sake::guests shbrowse::the_default_host_matches_windows)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::DialogBox => "DialogBoxIndirectParamA",
            Self::CreateWindow => "CreateWindowExA",
            Self::Item => "GetDlgItem",
            Self::Position => "SetWindowPos",
            Self::Send => "SendMessageA",
            Self::SetText => "SetWindowTextA",
            Self::Enable => "EnableWindow",
            Self::SetLong => "SetWindowLongA",
            Self::Focus => "SetFocus",
            Self::EndDialog => "EndDialog",
            Self::ImageList => "SystemImageList",
            Self::LoadLibrary => "LoadLibraryA",
        }
    }
}
