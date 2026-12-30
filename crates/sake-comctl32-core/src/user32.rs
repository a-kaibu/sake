//! 帯の手続きが呼ぶ user32 の関数。

/// user32 の関数。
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
        }
    }
}
