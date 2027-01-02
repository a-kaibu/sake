//! LoadBitmapA・W: 資源のビットマップを読む。
//!
//! Windows 実機 (英語版 Windows の guest/loadbitmap.golden、資源は guest/loadbitmap.rc) で測った規則:
//! - RT_BITMAP の番号か名前 (大文字と小文字を区別しない) で引き、在れば中身の詰めた DIB を画面と同じ 32 ビットの装置の
//!   ビットマップにして返す (画素の読み方は [`sake_gdi32_core::packed`])。最後のエラーは変えない。
//! - 無い番号と名前は NULL と ERROR_RESOURCE_NAME_NOT_FOUND。
//! - 上から下の DIB (負の高さ) は NULL で、最後のエラーは変えない。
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

#[cfg(test)]
mod tests;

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

/// 頼みの答えを受けた後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 資源の在りかを読む。
    Read,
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
        let key = name_at::<L>(view.guest.reborrow(), name)?;
        Ok(Step::Ask(BitmapAsk::Find { module: module.0, key }, Next::Read))
    }

    fn resume(mut view: Loading<'_>, next: Next, reply: BitmapReply) -> Result<Step<BitmapAsk, Next>, Halt> {
        match (next, reply) {
            (Next::Return, BitmapReply::Made(handle)) => Ok(Step::Done(Answer::new(handle))),
            (Next::Read, BitmapReply::Found(None)) => Ok(Step::Done(Answer::fail(WinError::RESOURCE_NAME_NOT_FOUND, 0))),
            (Next::Read, BitmapReply::Found(Some(start))) => read(view.guest.reborrow(), start),
            (Next::Return, BitmapReply::Found(_)) | (Next::Read, BitmapReply::Made(_)) => Err(Halt::Broken(Broken::State("LoadBitmap の頼みと答えが合わない"))),
        }
    }
}

/// 番地 `start` の詰めた DIB を読み、画素からビットマップを作る頼みにする。
fn read(mut guest: Guest<'_>, start: u32) -> Result<Step<BitmapAsk, Next>, Halt> {
    let head = bytes_at(guest.reborrow(), start, HEAD)?;
    let layout = match packed::header_of(&head) {
        Header::Layout(layout) => layout,
        Header::TopDown(_) => return Ok(Step::Done(Answer::new(0))),
        Header::Unmeasured(why) => return Err(Halt::Refused(Case::from(Gdi32Case::from(why)))),
    };
    let total = Span { start: layout.bits_at, len: layout.bits_len }.end().ok_or(refused(User32Case::UnreadableBitmapResource))?;
    let bytes = bytes_at(guest, start, total)?;
    let pixels = packed::decode(&layout, &bytes).ok_or(refused(User32Case::BitmapIndexOutsideColors))?;
    Ok(Step::Ask(BitmapAsk::Make { width: layout.width, height: layout.height, pixels }, Next::Return))
}

/// ゲストのメモリの `at` からの `len` バイト (資源の中身とその後)。
fn bytes_at(mut guest: Guest<'_>, at: u32, len: u32) -> Result<Vec<u8>, Halt> {
    refuse_fault(guest.read_vec(Va::new(at), sake_num::host_len(len)), User32Case::UnreadableBitmapResource)
}
