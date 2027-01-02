//! シートの手続きの外への頼みと、その答え。

use sake_winapi::error::WinError;
use sake_winapi::step::Ask;

use super::Returns;
use crate::outside::Library;

/// シートが呼ぶ DLL の関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Export {
    /// SetWindowTextA か SetWindowTextW。
    SetWindowText {
        /// W の関数か。
        wide: bool,
    },
    /// MapDialogRect。
    MapDialogRect,
    /// CreateWindowExA。
    CreateWindow,
    /// SendMessageA。
    Send,
    /// SendDlgItemMessageA か SendDlgItemMessageW。
    SendItem {
        /// W の関数か。
        wide: bool,
    },
    /// DialogBoxIndirectParamA か DialogBoxIndirectParamW。
    DialogBox {
        /// W の関数か。
        wide: bool,
    },
    /// CreateDialogIndirectParamA か CreateDialogIndirectParamW。
    CreateDialog {
        /// W の関数か。
        wide: bool,
    },
    /// GetWindowRect。
    WindowRect,
    /// GetClientRect。
    ClientRect,
    /// LoadImageA か LoadImageW。
    LoadImage {
        /// W の関数か。
        wide: bool,
    },
    /// ImageList_Create。
    ImageListCreate,
    /// ImageList_ReplaceIcon。
    ImageListAdd,
    /// ImageList_Destroy。
    ImageListDestroy,
    /// DestroyIcon。
    DestroyIcon,
    /// GetDlgItem。
    Item,
    /// MoveWindow。
    Move,
    /// ShowWindow。
    Show,
    /// SetWindowPos。
    Position,
    /// SetFocus。
    Focus,
    /// GetNextDlgTabItem。
    NextTabItem,
    /// DestroyWindow。
    Destroy,
    /// GetFocus。
    FocusedWindow,
    /// GetDlgCtrlID。
    ControlId,
    /// EnableWindow。
    Enable,
    /// IsChild。
    IsChild,
    /// SetWindowLongA。
    SetLong,
    /// CreatePropertySheetPageA か CreatePropertySheetPageW。
    CreatePage {
        /// W の関数か。
        wide: bool,
    },
    /// FindResourceA か FindResourceW。
    FindResource {
        /// W の関数か。
        wide: bool,
    },
    /// SizeofResource。
    SizeofResource,
    /// LoadResource。
    LoadResource,
    /// sakeuser32 の FinishDialog。
    FinishDialog,
    /// sakeuser32 の SheetDialog。
    SheetDialog,
    /// sakeuser32 の EraseAgain。
    EraseAgain,
    /// IsDialogMessageA。
    IsDialogMessage,
    /// GetKeyState。
    KeyState,
    /// PostMessageA。
    Post,
}

impl Export {
    /// export の名前。
    ///
    /// # 契約
    /// - 後: DLL の export の名前 @test(sake::guests sheetwide::the_default_host_matches_windows)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::SetWindowText { wide: false } => "SetWindowTextA",
            Self::SetWindowText { wide: true } => "SetWindowTextW",
            Self::MapDialogRect => "MapDialogRect",
            Self::CreateWindow => "CreateWindowExA",
            Self::Send => "SendMessageA",
            Self::SendItem { wide: false } => "SendDlgItemMessageA",
            Self::SendItem { wide: true } => "SendDlgItemMessageW",
            Self::DialogBox { wide: false } => "DialogBoxIndirectParamA",
            Self::DialogBox { wide: true } => "DialogBoxIndirectParamW",
            Self::CreateDialog { wide: false } => "CreateDialogIndirectParamA",
            Self::CreateDialog { wide: true } => "CreateDialogIndirectParamW",
            Self::WindowRect => "GetWindowRect",
            Self::ClientRect => "GetClientRect",
            Self::ImageListCreate => "ImageList_Create",
            Self::ImageListAdd => "ImageList_ReplaceIcon",
            Self::ImageListDestroy => "ImageList_Destroy",
            Self::DestroyIcon => "DestroyIcon",
            Self::Item => "GetDlgItem",
            Self::LoadImage { wide: false } => "LoadImageA",
            Self::LoadImage { wide: true } => "LoadImageW",
            Self::Move => "MoveWindow",
            Self::Show => "ShowWindow",
            Self::Position => "SetWindowPos",
            Self::Focus => "SetFocus",
            Self::NextTabItem => "GetNextDlgTabItem",
            Self::Destroy => "DestroyWindow",
            Self::FocusedWindow => "GetFocus",
            Self::ControlId => "GetDlgCtrlID",
            Self::Enable => "EnableWindow",
            Self::IsChild => "IsChild",
            Self::SetLong => "SetWindowLongA",
            Self::CreatePage { wide: false } => "CreatePropertySheetPageA",
            Self::CreatePage { wide: true } => "CreatePropertySheetPageW",
            Self::FindResource { wide: false } => "FindResourceA",
            Self::FindResource { wide: true } => "FindResourceW",
            Self::SizeofResource => "SizeofResource",
            Self::LoadResource => "LoadResource",
            Self::FinishDialog => "FinishDialog",
            Self::SheetDialog => "SheetDialog",
            Self::EraseAgain => "EraseAgain",
            Self::IsDialogMessage => "IsDialogMessageA",
            Self::KeyState => "GetKeyState",
            Self::Post => "PostMessageA",
        }
    }

    /// 関数のある DLL。
    ///
    /// # 契約
    /// - 後: export を持つ DLL @test(sake::guests sheetone::the_default_host_matches_windows)
    #[must_use]
    pub const fn library(self) -> Library {
        match self {
            Self::FinishDialog | Self::SheetDialog | Self::EraseAgain => Library::Sakeuser32,
            Self::CreatePage { .. } | Self::ImageListCreate | Self::ImageListAdd | Self::ImageListDestroy => Library::Comctl32,
            Self::FindResource { .. } | Self::SizeofResource | Self::LoadResource => Library::Kernel32,
            Self::SetWindowText { .. }
            | Self::MapDialogRect
            | Self::CreateWindow
            | Self::Send
            | Self::SendItem { .. }
            | Self::DialogBox { .. }
            | Self::CreateDialog { .. }
            | Self::WindowRect
            | Self::ClientRect
            | Self::Item
            | Self::DestroyIcon
            | Self::LoadImage { .. }
            | Self::Move
            | Self::Show
            | Self::Position
            | Self::Focus
            | Self::NextTabItem
            | Self::Destroy
            | Self::FocusedWindow
            | Self::ControlId
            | Self::Enable
            | Self::IsChild
            | Self::SetLong
            | Self::IsDialogMessage
            | Self::KeyState
            | Self::Post => Library::User32,
        }
    }
}

/// 呼び出し先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// DLL の関数。
    Export(Export),
    /// ゲストの呼び返し。
    Guest(u32),
}

/// 外への頼み。
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    /// ヒープのブロックを返してから関数を呼ぶ。答えは [`Told::Value`]。
    Call {
        /// 返すブロックと、その呼び名。
        free: Returns,
        /// 呼び出し先。
        target: Target,
        /// 引数。
        args: Vec<u32>,
    },
    /// ヒープのブロックを返してから、写しのヒープのブロックを取る。答えは [`Told::Value`]。
    Allocate {
        /// 返すブロックと、その呼び名。
        free: Returns,
        /// 写すバイト。
        bytes: Vec<u8>,
    },
    /// ヒープのブロックを順に返す。
    Free(Returns),
    /// comctl32 の `PropSheetDlgProc` の番地。答えは [`Told::Value`]。
    Procedure,
    /// 最後のエラーを置く。
    SetError(WinError),
}

/// 頼みの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// 呼んだ関数の戻り値、取ったブロックか手続きの番地。
    Value(u32),
    /// 答えの無い頼みが済んだ。
    Done,
}

impl Ask for Request {
    type Reply = Told;
}
