//! 帯の手続きが呼ぶ他の DLL の関数。

/// 呼ぶ関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Function {
    /// CreateWindowExW。
    CreateWindow,
    /// DefWindowProcW。
    DefaultProcedure,
    /// SendMessageW。
    Send,
    /// SetWindowPos。
    SetPos,
    /// InvalidateRect。
    Invalidate,
    /// BeginPaint。
    BeginPaint,
    /// EndPaint。
    EndPaint,
    /// GetParent。
    GetParent,
    /// GetDlgCtrlID。
    GetControlId,
    /// SetParent。
    SetParent,
    /// MapWindowPoints。
    MapPoints,
    /// gdi32 の OffsetWindowOrgEx。
    OffsetOrigin,
    /// uxtheme の BeginBufferedPaint。
    BeginBuffered,
    /// uxtheme の EndBufferedPaint。
    EndBuffered,
    /// LoadCursorW。
    LoadCursor,
    /// SetCursor。
    SetCursor,
}

/// 関数のある DLL。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Library {
    /// user32.dll。
    User32,
    /// gdi32.dll。
    Gdi32,
    /// uxtheme.dll。
    Uxtheme,
    /// sake の user32 の口 (sakeuser32.dll)。
    Sakeuser32,
    /// comctl32.dll 自身の関数。
    Comctl32,
    /// kernel32.dll。
    Kernel32,
}

impl Function {
    /// export の名前。
    ///
    /// # 契約
    /// - 後: user32 の関数の名前 @test(sake::guests statusbar::the_default_host_matches_windows)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::CreateWindow => "CreateWindowExW",
            Self::DefaultProcedure => "DefWindowProcW",
            Self::Send => "SendMessageW",
            Self::SetPos => "SetWindowPos",
            Self::Invalidate => "InvalidateRect",
            Self::BeginPaint => "BeginPaint",
            Self::EndPaint => "EndPaint",
            Self::GetParent => "GetParent",
            Self::SetParent => "SetParent",
            Self::GetControlId => "GetDlgCtrlID",
            Self::MapPoints => "MapWindowPoints",
            Self::OffsetOrigin => "OffsetWindowOrgEx",
            Self::BeginBuffered => "BeginBufferedPaint",
            Self::EndBuffered => "EndBufferedPaint",
            Self::LoadCursor => "LoadCursorW",
            Self::SetCursor => "SetCursor",
        }
    }

    /// 関数のある DLL。
    ///
    /// # 契約
    /// - 後: export を持つ DLL @test(sake::guests toolbarshow::the_default_host_matches_windows)
    #[must_use]
    pub const fn library(self) -> Library {
        match self {
            Self::OffsetOrigin => Library::Gdi32,
            Self::BeginBuffered | Self::EndBuffered => Library::Uxtheme,
            Self::CreateWindow | Self::DefaultProcedure | Self::Send | Self::SetPos | Self::Invalidate | Self::BeginPaint | Self::EndPaint | Self::GetParent | Self::GetControlId | Self::SetParent | Self::MapPoints | Self::LoadCursor | Self::SetCursor => Library::User32,
        }
    }
}
