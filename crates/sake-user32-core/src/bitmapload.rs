//! LoadBitmapA・W: 資源のビットマップを読む。
//!
//! Windows 実機 (英語版 Windows の guest/loadbitmap.golden、資源は guest/loadbitmap.rc) で測った規則:
//! - RT_BITMAP の番号か名前 (大文字と小文字を区別しない) で引き、在れば中身の詰めた DIB を画面と同じ 32 ビットの装置の
//!   ビットマップにして返す (画素の読み方は [`sake_gdi32_core::packed`])。最後のエラーは変えない。
//! - 無い番号と名前は NULL と ERROR_RESOURCE_NAME_NOT_FOUND。
//! - 上から下の DIB (負の高さ) は NULL で、最後のエラーは変えない。x64 のプロセスの LoadImage だけは
//!   ERROR_INVALID_PARAMETER にする (guest/x64loadmapped.golden)。
//!
//! 系のビットマップ (hinst が NULL) は、実機の画素を持つものを呼ぶたびに新しく作る。

use std::marker::PhantomData;
use sake_winapi::encoding::Letters;
use sake_core::end::{Broken, Case};
use sake_gdi32_core::cases::Gdi32Case;
use sake_gdi32_core::packed::{self, Header, Pixels};
use sake_pe::Key;
use sake_save::Save;
use sake_winapi::args::Hinstance;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

use crate::cases::User32Case;
use crate::masks::Span;
use crate::tableask::name_at;

mod recolor;
#[cfg(test)]
mod tests;

pub use recolor::{LR_LOADMAP3DCOLORS, LR_LOADTRANSPARENT};

/// 見出しとして読むバイト数 (BITMAPINFOHEADER と BI_BITFIELDS のマスク)。
const HEAD: u32 = 52;

/// LoadBitmap の頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BitmapAsk {
    /// 系のビットマップ `name` を新しく作る。
    System(u32),
    /// モジュール `module` (0 でない) の RT_BITMAP の資源 `key` の中身の番地を引く。
    Find {
        /// モジュール。
        module: u32,
        /// 資源の名前。
        key: Key,
    },
    /// 画素から新しい装置のビットマップを作る。
    Make {
        /// 幅。
        width: u32,
        /// 高さ。
        height: u32,
        /// 画素。
        pixels: Pixels,
    },
}

/// [`BitmapAsk`] の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitmapReply {
    /// 資源の中身の番地 (無ければ `None`)。
    Found(Option<u32>),
    /// 作ったビットマップのハンドル。
    Made(u32),
}

impl Ask for BitmapAsk {
    type Reply = BitmapReply;
}

/// 読み込みの指定 (LoadBitmap は全て 0)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Wish {
    /// [`LR_LOADTRANSPARENT`] と [`LR_LOADMAP3DCOLORS`] の旗。
    pub flags: u32,
    /// 頼む幅 (0 は資源の幅)。
    pub width: u32,
    /// 頼む高さ (0 は資源の高さ)。
    pub height: u32,
    /// 呼び出したプロセスが x64 か。
    pub long_mode: bool,
}

/// 頼みの答えを受けた後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 資源の在りかを読む。
    Read(Wish),
    /// 作ったハンドルを返す。
    Return,
}

/// LoadBitmap の借りる状態。
pub struct Loading<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 実行ファイルのモジュール。
    pub image_base: u32,
}

/// 扱わない使い方。
fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// `LoadBitmapA`・`LoadBitmapW`。
pub struct LoadBitmap<L>(PhantomData<L>);

impl<L: Letters> Operation for LoadBitmap<L> {
    type Args = (Hinstance, Va);
    type State<'a> = Loading<'a>;
    type Ask = BitmapAsk;
    type Next = Next;

    fn start(mut view: Loading<'_>, (module, name): (Hinstance, Va)) -> Result<Step<BitmapAsk, Next>, Halt> {
        if module.0 == 0 {
            return Ok(Step::Ask(BitmapAsk::System(name.get()), Next::Return));
        }
        find::<L>(view.guest.reborrow(), module, name, Wish::default())
    }

    fn resume(view: Loading<'_>, next: Next, reply: BitmapReply) -> Result<Step<BitmapAsk, Next>, Halt> {
        answered(view.guest, next, reply)
    }
}

/// モジュール `module` の番地 `name` の名前のビットマップの資源を、指定 `wish` で読み始める。
///
/// # Errors
/// 読めない名前。
pub(crate) fn find<L: Letters>(guest: Guest<'_>, module: Hinstance, name: Va, wish: Wish) -> Result<Step<BitmapAsk, Next>, Halt> {
    let key = name_at::<L>(guest, name)?;
    Ok(Step::Ask(BitmapAsk::Find { module: module.0, key }, Next::Read(wish)))
}

/// 資源の読み込みの頼みの答えの後。
///
/// # Errors
/// 読めない資源と、測っていない形。
pub(crate) fn answered(guest: Guest<'_>, next: Next, reply: BitmapReply) -> Result<Step<BitmapAsk, Next>, Halt> {
    match (next, reply) {
        (Next::Return, BitmapReply::Made(handle)) => Ok(Step::Done(Answer::new(handle))),
        (Next::Read(_), BitmapReply::Found(None)) => Ok(Step::Done(Answer::fail(WinError::RESOURCE_NAME_NOT_FOUND, 0))),
        (Next::Read(wish), BitmapReply::Found(Some(start))) => read(guest, start, wish),
        (Next::Return, BitmapReply::Found(_)) | (Next::Read(_), BitmapReply::Made(_)) => Err(Halt::Broken(Broken::State("ビットマップの読み込みの頼みと答えが合わない"))),
    }
}

/// 番地 `start` の詰めた DIB を読み、画素からビットマップを作る頼みにする。
fn read(mut guest: Guest<'_>, start: u32, wish: Wish) -> Result<Step<BitmapAsk, Next>, Halt> {
    let head = bytes_at(guest.reborrow(), start, HEAD)?;
    let layout = match packed::header_of(&head) {
        Header::Layout(layout) => layout,
        Header::TopDown(_) if wish.long_mode => return Ok(Step::Done(Answer::fail(WinError::INVALID_PARAMETER, 0))),
        Header::TopDown(_) => return Ok(Step::Done(Answer::new(0))),
        Header::Unmeasured(why) => return Err(Halt::Refused(Case::from(Gdi32Case::from(why)))),
    };
    let fits = |asked: u32, have: u32| asked == 0 || asked == have;
    if !fits(wish.width, layout.width) || !fits(wish.height, layout.height) {
        return Err(refused(User32Case::ModuleImageWithResources));
    }
    let total = Span { start: layout.bits_at, len: layout.bits_len }.end().ok_or(refused(User32Case::UnreadableBitmapResource))?;
    let mut bytes = bytes_at(guest, start, total)?;
    recolor::recolor(&mut bytes, &layout, wish.flags).map_err(refused)?;
    let pixels = packed::decode(&layout, &bytes).ok_or(refused(User32Case::BitmapIndexOutsideColors))?;
    Ok(Step::Ask(BitmapAsk::Make { width: layout.width, height: layout.height, pixels }, Next::Return))
}

/// ゲストのメモリの `at` からの `len` バイト (資源の中身とその後)。
fn bytes_at(mut guest: Guest<'_>, at: u32, len: u32) -> Result<Vec<u8>, Halt> {
    refuse_fault(guest.read_vec(Va::new(at), sake_num::host_len(len)), User32Case::UnreadableBitmapResource)
}
