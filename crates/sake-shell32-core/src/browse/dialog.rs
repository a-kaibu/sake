//! 従来型の箱の手続き (shell32 の `SHBrowseForFolderA`・`W` と、その `BrowseDlgProc`)。
//!
//! 箱は user32 の `DialogBoxIndirectParamA` で開くモーダルのダイアログで、手続きは sakeshell32 の `BrowseDlgProc`。木は
//! WM_INITDIALOG で作り、根のフォルダーの中身を入れて開き、選んでから呼び返しを呼ぶ。下の階層は開くときに入れる。順と形は
//! Windows 実機 (guest/shbrowse.golden) で測った。

use sake_core::end::Broken;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Step, refuse_fault};

use super::{Entry, classic};

mod choosing;
mod entry;
mod events;
mod filling;
mod opening;
mod path;
#[cfg(test)]
mod tests;

pub use entry::Browse;
pub use events::BrowseProc;

sake_core::cases! {
    /// SHBrowseForFolder の、扱わない使い方。
    BrowseCase {
        Flags = "BIF_RETURNONLYFSDIRS・BIF_STATUSTEXT・BIF_BROWSEINCLUDEFILES の他の旗の SHBrowseForFolder (Windows で測っていない)",
        DesktopRoot = "根の無い SHBrowseForFolder (デスクトップの名前空間)",
        DriveRoot = "ドライブか、道筋の無いフォルダーを根にする SHBrowseForFolder (表示名を測っていない)",
        Files = "ファイルも出す SHBrowseForFolder (ファイルの種類ごとの画像を測っていない)",
        Unreadable = "読めない BROWSEINFO、文字列か ITEMIDLIST の SHBrowseForFolder",
        Name = "ASCII でない名前を含む SHBrowseForFolder (Windows で測っていない)",
        Folder = "読めないフォルダーを出す SHBrowseForFolder",
    }
}

/// 呼び出しの前に返すヒープのブロックと、その呼び名。
pub type Returns = Vec<(u32, &'static str)>;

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
    /// ブロックを返してから関数を呼ぶ。答えは [`Told::Value`]。
    Call {
        /// 返すブロック。
        free: Returns,
        /// 呼び出し先。
        target: Target,
        /// 引数。
        args: Vec<u32>,
    },
    /// ブロックを返してから、写しのブロックを取る。答えは [`Told::Value`]。
    Allocate {
        /// 返すブロック。
        free: Returns,
        /// 写すバイト。
        bytes: Vec<u8>,
    },
    /// `BrowseDlgProc` の番地。答えは [`Told::Value`]。
    Procedure,
    /// C: からの名前の列のフォルダーの中身。答えは [`Told::Entries`]。
    List(Vec<Vec<u16>>),
    /// ANSI のコードページに直した文字列と 0 のブロックを取る。答えは番地の [`Told::Value`]。
    Ansi(Vec<u16>),
    /// ブロックを返す。答えは [`Told::Done`]。
    Free(Returns),
    /// ブロックを返して、最後のエラーを 0 にする。答えは [`Told::Done`]。
    Finish(Returns),
}

/// 頼みの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Told {
    /// 呼んだ関数の戻り値、取ったブロックか手続きの番地。
    Value(u32),
    /// 答えの無い頼みが済んだ。
    Done,
    /// フォルダーの中身。
    Entries(Vec<Entry>),
}

impl Ask for Request {
    type Reply = Told;
}

/// 木の項目一つの覚え。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Node {
    /// C: からの名前の列。
    pub parts: Vec<Vec<u16>>,
    /// 木の項目のハンドル。
    pub handle: u32,
    /// 子を入れたか。
    pub filled: bool,
}

/// 開いている箱。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Open {
    /// BROWSEINFO の番地。
    pub info: u32,
    /// W の呼び出しか。
    pub wide: bool,
    /// 木のウィンドウ。
    pub tree: u32,
    /// 項目 (番号は lParam)。根は 0。
    pub nodes: Vec<Node>,
    /// 選んでいる項目の番号。
    pub selected: usize,
    /// 呼び返しを呼ばない間か。
    pub quiet: bool,
    /// 呼び返しの中で選びが変わったか。
    pub changed: bool,
}

/// 手続きの借りるもの。
pub struct Boxes<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// 開いている箱 (ウィンドウごと)。
    pub open: &'a mut BTreeMap<u32, Open>,
}

/// BROWSEINFO の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Info {
    owner: u32,
    root: u32,
    display: u32,
    title: u32,
    flags: u32,
    callback: u32,
    param: u32,
}

/// 続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 入口の段。
    Entry(entry::Stage),
    /// WM_INITDIALOG の段。
    Opening(opening::Stage),
    /// 子を入れる段。
    Filling(filling::Stage),
    /// 選びと答えの段。
    Choosing(choosing::Stage),
    /// メッセージの段。
    Event(events::Stage),
}

impl From<entry::Stage> for Next {
    fn from(stage: entry::Stage) -> Self {
        Self::Entry(stage)
    }
}

impl From<opening::Stage> for Next {
    fn from(stage: opening::Stage) -> Self {
        Self::Opening(stage)
    }
}

impl From<filling::Stage> for Next {
    fn from(stage: filling::Stage) -> Self {
        Self::Filling(stage)
    }
}

impl From<choosing::Stage> for Next {
    fn from(stage: choosing::Stage) -> Self {
        Self::Choosing(stage)
    }
}

impl From<events::Stage> for Next {
    fn from(stage: events::Stage) -> Self {
        Self::Event(stage)
    }
}

/// 一手の結果。
pub type Turn = Result<Step<Request, Next>, Halt>;

const fn done(value: u32) -> Turn {
    Ok(Step::Done(Answer::new(value)))
}

fn refused(case: BrowseCase) -> Halt {
    Halt::Refused(case.into())
}

const fn mismatched() -> Halt {
    Halt::Broken(Broken::State("フォルダーの箱の頼みと答えが合わない"))
}

fn call(export: Export, args: Vec<u32>, next: impl Into<Next>) -> Turn {
    Ok(Step::Ask(Request::Call { free: Vec::new(), target: Target::Export(export), args }, next.into()))
}

fn call_after(free: Returns, export: Export, args: Vec<u32>, next: impl Into<Next>) -> Turn {
    Ok(Step::Ask(Request::Call { free, target: Target::Export(export), args }, next.into()))
}

fn allocate(free: Returns, bytes: Vec<u8>, next: impl Into<Next>) -> Turn {
    Ok(Step::Ask(Request::Allocate { free, bytes }, next.into()))
}

/// 答えの値。
const fn value(reply: &Told) -> Result<u32, Halt> {
    match reply {
        Told::Value(value) => Ok(*value),
        Told::Done | Told::Entries(_) => Err(mismatched()),
    }
}

/// `address` の語を `N` 個。
fn words<const N: usize>(guest: &mut Guest<'_>, address: u32) -> Result<[u32; N], Halt> {
    refuse_fault(guest.words::<N>(Va::new(address)), BrowseCase::Unreadable)
}

/// BROWSEINFO の欄を読み、扱える指定かを確かめる。
fn info_at(guest: &mut Guest<'_>, address: u32) -> Result<(Info, super::Classic), Halt> {
    let [owner, root, display, title, flags, callback, param, _image] = words::<8>(guest, address)?;
    let box_ = classic(flags).map_err(|_| refused(BrowseCase::Flags))?;
    if box_.files {
        return Err(refused(BrowseCase::Files));
    }
    Ok((Info { owner, root, display, title, flags, callback, param }, box_))
}

/// 開いている箱。
fn open_at(open: &BTreeMap<u32, Open>, hwnd: u32) -> Result<&Open, Halt> {
    open.get(&hwnd).ok_or(Halt::Broken(Broken::State("無いフォルダーの箱")))
}

fn open_mut(open: &mut BTreeMap<u32, Open>, hwnd: u32) -> Result<&mut Open, Halt> {
    open.get_mut(&hwnd).ok_or(Halt::Broken(Broken::State("無いフォルダーの箱")))
}

/// 呼んだ関数が戻った後を続ける。
fn resumed(state: &mut Boxes<'_>, next: Next, reply: Told) -> Turn {
    match next {
        Next::Entry(stage) => entry::resumed(state, stage, &reply),
        Next::Opening(stage) => opening::resumed(state, stage, reply),
        Next::Filling(stage) => filling::resumed(state, stage, &reply),
        Next::Choosing(stage) => choosing::resumed(state, stage, &reply),
        Next::Event(stage) => events::resumed(state, stage, &reply),
    }
}
