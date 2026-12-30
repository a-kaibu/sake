//! デスクトップのウィンドウの欄の値。

/// デスクトップの様式 (WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN)。
pub const DESKTOP_STYLE: u32 = 0x9600_0000;
/// デスクトップのクラスの名前 (番号 32769)。
pub const DESKTOP_CLASS: &[u8] = b"#32769";
/// デスクトップのクラスのアトム。
pub const DESKTOP_ATOM: u32 = 0x8001;
/// GetWindowInfo が見せるデスクトップの拡張の様式 (GWL_EXSTYLE は 0、guest/deskinfo.golden)。
pub const DESKTOP_INFO_EX_STYLE: u32 = 0xE000_0800;
