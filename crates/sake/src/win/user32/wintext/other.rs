//! 別のスレッドのウィンドウの題名を読む `GetWindowTextA` (Windows 実機 808、guest/othertext.golden)。
//!
//! 受け手の手続きに渡る入れ物は、呼ぶ側の入れ物とは別の場所 (same=0)。手続きが戻ると、終わりの 0 までが呼ぶ側の入れ物へ写り、
//! 手続きの答えが大きさ + 2 より大きければ大きさ + 2 が返る。答えが 0 なら何も写らない。呼ぶ側の入れ物の全体に書けなければ、
//! 送らずに 0 (最後のエラーは変えない)。負の大きさも送らずに 0 で、最後のエラーは 0。

#[cfg(kani)]
mod proofs;

use sake_save::Save;
use kome::ThreadId;
use sake_cpu::exec::Access;

use super::WM_GETTEXT;
use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::seq::Send;
use crate::win::user32::{Hwnd, User, needs, sent};
use crate::win::{Pending, Reply};

const API: &str = "GetWindowTextA";

/// 受け手の答えを待つ間の、二つの入れ物。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Text {
    /// 受け手に渡した入れ物の Global のブロック。
    #[save(1)]
    block: u32,
    /// 受け手に渡した入れ物の番地。
    #[save(2)]
    shared: Va,
    /// 呼ぶ側の入れ物の番地。
    #[save(3)]
    buffer: Va,
    /// 呼ぶ側の入れ物の大きさ。
    #[save(4)]
    size: Size,
}

/// 正の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(through = u32)]
struct Size(u32);

impl From<&Size> for u32 {
    fn from(size: &Size) -> u32 {
        size.0
    }
}

impl TryFrom<u32> for Size {
    type Error = sake_save::LoadError;

    fn try_from(size: u32) -> Result<Size, Self::Error> {
        Size::new(size).ok_or(sake_save::LoadError::Malformed)
    }
}

impl Size {
    /// # 契約
    /// - 拒む: 0 と負の大きさは `None` @kani(user_other_text_length)
    /// - 後: その大きさ
    ///
    /// 篩型で絞らない: 大きさはどの値でも (符号を見るだけ)
    const fn new(size: u32) -> Option<Size> {
        if size.cast_signed() > 0 { Some(Size(size)) } else { None }
    }

    /// 手続きの答え `answer` に対して GetWindowTextA が返す長さ。
    ///
    /// # 契約
    /// - 後: `answer` と大きさ + 2 の小さい方 @kani(user_other_text_length) @test(sake::guests othertext::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 答えはどの値でも (比べるだけ)
    const fn returned(self, answer: u32) -> u32 {
        let most = self.0.saturating_add(2);
        if answer < most { answer } else { most }
    }
}

/// 別のスレッド `owner` のウィンドウ `hwnd` の題名を `size` バイトの入れ物 `buffer` へ読む。入れ物の先頭は、呼ぶ前に 0 にしてある。
///
/// # 契約
/// - 拒む: [`sent::send_waiting`] の拒むもの。入れ物を取れなければ `Limit`
/// - 後: 負の大きさは最後のエラーを 0 にして 0、全体に書けない入れ物は 0。他は別の入れ物を渡して WM_GETTEXT を送り、答えを待つ @test(sake::guests othertext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入れ物を取った後で送れずに止まる
///
/// 篩型で絞らない: 番地と大きさはどの値でも (確かめてから使う)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Hwnd, Va, u32) -> Result<Reply, End>)]
pub(super) fn read(ctx: &mut Ctx<'_, '_, User>, owner: ThreadId, hwnd: Hwnd, buffer: Va, size: u32) -> Result<Reply, End> {
    let Some(size) = Size::new(size) else { return ctx.fail(WinError::SUCCESS, 0) };
    let len = crate::guest::host_len(size.0);
    if abi::probe(ctx.process(), ctx.env(), buffer, len, Access::Write).or_none()?.is_none() {
        return Ok(Reply::Return(0));
    }
    let (block, shared) = needs::alloc_global(ctx, API, len)?.ok_or(End::Limit(kome::Resource::HostMemory))?;
    let send = Send::values(hwnd, WM_GETTEXT, size.0, shared);
    sent::send_waiting(ctx, API, owner, send, Pending::Text(Text { block, shared: Va::new(shared), buffer, size }))
}

/// 受け手が `answer` を答えた後の、呼ぶ側の入れ物への写しと答え。
///
/// # 契約
/// - 拒む: 0 でない答えで、渡した入れ物に終わりの 0 が無ければ `Unsupported`
/// - 後: 答えが 0 でなければ終わりの 0 までを呼ぶ側の入れ物へ写す (書けなければアクセス違反)。[`Size::returned`] を返す @test(sake::guests othertext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写した後で、渡した入れ物を放せずに止まる
///
/// 篩型で絞らない: 答えはどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Text, u32) -> Result<Reply, End>)]
pub(in crate::win) fn answered(ctx: &mut Ctx<'_, '_, User>, text: Text, answer: u32) -> Result<Reply, End> {
    let mut reply = Reply::Return(text.size.returned(answer));
    if answer != 0 {
        let case = User32Case::UnterminatedOtherText;
        let read = abi::read_c_string(ctx.process(), ctx.env(), text.shared, crate::guest::host_len(text.size.0)).or_unsupported(API, case)?;
        let mut bytes = read.ok_or(unsupported(API, case))?;
        bytes.push(0);
        if let Err(raised) = ctx.write_or_raise(text.buffer, &bytes)? {
            reply = raised;
        }
    }
    needs::free_global(ctx, API, text.block)?;
    Ok(reply)
}
