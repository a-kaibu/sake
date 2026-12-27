//! 画面に出した帯の WM_PAINT (wParam 0): BeginPaint の DC に描いて EndPaint で返す。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Dll, unsupported};
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::leaf;
use sake_save::Save;

use crate::cases::Comctl32Case;
use crate::{Comctl32, Next, status, toolbar};

const API: &str = "BeginPaint";
/// PAINTSTRUCT の大きさ。
const PAINTSTRUCT: u32 = 64;

/// 描く帯の種類。
#[derive(Clone, Copy, Debug, Save)]
pub enum Face {
    /// msctls_statusbar32。
    Status,
    /// ToolbarWindow32。
    Toolbar,
}

/// 呼んだ user32 の関数の後ですること。
#[derive(Clone, Copy, Debug, Save)]
pub enum Stage {
    /// BeginPaint が DC を返したので描いて、EndPaint を呼ぶ。
    Began {
        /// 描く帯。
        hwnd: u32,
        /// PAINTSTRUCT を置いたヒープのブロック。
        paint: u32,
        /// 帯の種類。
        face: Face,
    },
    /// EndPaint が戻ったので、ブロックを返して 0 を答える。
    Ended(u32),
}

/// user32 の関数 `name` を `hwnd` と `paint` で呼び、戻ったら `stage`。
///
/// # 契約
/// - 拒む: 入口の無い関数なら `End`
/// - 後: 呼び出し @test(sake::guests statusshow::the_default_host_matches_windows)
fn call(ctx: &mut Ctx<'_, '_, Comctl32>, name: &str, (hwnd, paint): (u32, u32), stage: Stage) -> Result<Reply, End> {
    let target = ctx.whole().0.api_gate(Dll::User32, name)?;
    let args = vec![Arg::Value(hwnd), Arg::Value(paint)];
    Ok(Reply::Call(Callback { target, args, then: leaf::then::<Comctl32>(&Next::Screen(stage)) }))
}

/// 帯 `hwnd` の画面の描画を始める。
///
/// # 契約
/// - 拒む: PAINTSTRUCT のブロックが取れなければ `End`
/// - 後: BeginPaint の呼び出し @test(sake::guests statusshow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ブロックを取った後で止まる
pub(crate) fn begin(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, face: Face) -> Result<Reply, End> {
    let paint = ctx.heap_alloc(PAINTSTRUCT)?.ok_or(unsupported(API, Comctl32Case::OutOfHeap))?;
    call(ctx, "BeginPaint", (hwnd, paint), Stage::Began { hwnd, paint, face })
}

/// 描き終えたので EndPaint を呼び、戻ったら 0。
///
/// # 契約
/// - 拒む: 入口の無い関数なら `End`
/// - 後: EndPaint の呼び出し @test(sake::guests statusshow::the_default_host_matches_windows) @test(sake::guests toolbarshow::the_default_host_matches_windows)
pub(crate) fn end(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, paint: u32) -> Result<Reply, End> {
    call(ctx, "EndPaint", (hwnd, paint), Stage::Ended(paint))
}

/// [`begin`] の続き。`result` は呼んだ関数の答え。
///
/// # 契約
/// - 拒む: DC の無い答えと、帯の描画の拒むもの、返せないブロックなら `End`
/// - 後: 描いて EndPaint を呼び、戻ったら 0 @test(sake::guests statusshow::the_default_host_matches_windows) @test(sake::guests statusshow6::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描く途中の失敗
pub(crate) fn resumed(ctx: &mut Ctx<'_, '_, Comctl32>, stage: Stage, result: u32) -> Result<Reply, End> {
    match stage {
        Stage::Began { hwnd, paint, face } => {
            if result == 0 {
                return Err(unsupported(API, Comctl32Case::ScreenDc));
            }
            match face {
                Face::Status => {
                    status::painted(ctx, hwnd, result)?;
                    end(ctx, hwnd, paint)
                }
                Face::Toolbar => toolbar::screen(ctx, (hwnd, result), paint),
            }
        }
        Stage::Ended(paint) => {
            if !ctx.heap_free(paint) {
                return Err(unsupported(API, Comctl32Case::OutOfHeap));
            }
            Ok(Reply::Return(0))
        }
    }
}
