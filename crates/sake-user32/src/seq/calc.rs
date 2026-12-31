//! WM_NCCALCSIZE の答えから、移す先とクライアントの長方形を読む。

use sake::end::End;
use sake::win::ctx::Ctx;

use super::state;
use crate::{Hwnd, User};

/// WM_NCCALCSIZE の答え `first` から、ウィンドウ `hwnd` の移す先の長方形とクライアントの長方形。移す先は忘れる。
///
/// # 契約
/// - 拒む: 移す先を覚えていない、答えの切れ端が短い、ウィンドウが無いなら内部の不変条件の違反
/// - 後: 覚えた移す先と、画面の座標に直したクライアント @test(sake::guests movewin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 移す先を忘れた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Option<&[u8]>) -> Result<(crate::Rect, crate::Rect), End>)]
pub(super) fn calculated(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, first: Option<&[u8]>) -> Result<(crate::Rect, crate::Rect), End> {
    let rect = ctx.dll_mut().placing.remove(&hwnd).ok_or(state("移す先の長方形が無い"))?;
    let family = ctx.dll().window(hwnd.0).ok_or(state("移すウィンドウが無い"))?.family;
    Ok((rect, crate::moving::heard(ctx.dll(), family, crate::Rect::from_bytes(calc_client(first)?))?))
}

/// WM_NCCALCSIZE の答えの、最初の長方形 (クライアント) の 16 バイト。
///
/// # 契約
/// - 拒む: 中身が 16 バイトに足りなければ内部の不変条件の違反
/// - 後: 始めの 16 バイト @test(sake::guests formmove::the_default_host_matches_windows)
fn calc_client(contents: Option<&[u8]>) -> Result<[u8; 16], End> {
    contents.and_then(|bytes| bytes.first_chunk()).copied().ok_or(state("NCCALCSIZE_PARAMS"))
}
