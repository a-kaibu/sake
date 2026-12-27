//! 帯を描く順: 親に地を塗らせ (WM_ERASEBKGND)、親へ NM_CUSTOMDRAW を送り、ボタンを描く (Windows 実機
//! guest/toolbarshow.golden・toolbarshow6.golden)。
//!
//! - 平らな帯の地は親が塗る。親の DC の原点は、帯のクライアントが親の中にある所へずらす。
//! - 版 5.82 は WM_ERASEBKGND で、版 6 は描くときに親へ塗らせる。版 6 の平らな帯は、画面にもアプリの DC にも、バッファに
//!   描いてから写す。

use super::*;
use super::draw::Cover;
use sake::guest::Va;
use sake::win::abi;
use sake_comctl32_core::toolbar::notify::{self, Notice};
use sake_comctl32_core::toolbar::paint::Ground;

use crate::screen;

const WM_ERASEBKGND: u32 = 0x0014;
const WM_NOTIFY: u32 = 0x004E;
/// TBSTYLE_FLAT。
pub(super) const FLAT: u32 = 0x0800;
/// 作業のブロックの大きさ (NMTBCUSTOMDRAW。始めは点と四角とポインタの置き場にも使う)。
const BLOCK: u32 = 112;

/// 何のために描くか。
#[derive(Clone, Copy, Debug, Save)]
pub enum Aim {
    /// アプリの渡した DC への WM_PAINT。
    Sent,
    /// 版 5.82 の WM_ERASEBKGND。
    Erase,
    /// 画面への WM_PAINT。
    Screen {
        /// PAINTSTRUCT のブロック。
        paint: u32,
    },
}

/// 一回の描画。
#[derive(Clone, Copy, Debug, Save)]
pub struct Job {
    /// 帯。
    hwnd: u32,
    /// 描く DC。
    dc: u32,
    /// 作業のブロック。
    block: u32,
    /// 帯の親。
    parent: u32,
    /// 帯のコントロールの番号。
    id: u32,
    /// 何のためか。
    aim: Aim,
    /// 描いているバッファ (無ければ 0)。
    buffer: u32,
}

/// 呼んだ関数が戻った後ですること。
#[derive(Clone, Copy, Debug, Save)]
pub enum Step {
    /// BeginBufferedPaint が戻った。
    Buffered(Job),
    /// GetParent が戻った。
    Parented(Job),
    /// GetDlgCtrlID が戻った。
    Identified(Job),
    /// MapWindowPoints が戻った。
    Mapped(Job),
    /// 親の DC の原点をずらした。
    Shifted(Job, u32),
    /// 親の WM_ERASEBKGND が戻った。
    Erased(Job, u32),
    /// 親の DC の原点を戻した。
    Restored(Job, u32),
    /// 親の NM_CUSTOMDRAW が戻った。
    Notified(Job, Ground),
    /// EndBufferedPaint が戻った。
    Ended(Job),
}

/// `dll` の関数 `name` を `args` で呼び、戻ったら `step`。
///
/// # 契約
/// - 拒む: 入口の無い関数なら `End`
/// - 後: 呼び出し @test(sake::guests toolbarshow::the_default_host_matches_windows)
fn call(ctx: &mut Ctx<'_, '_, Comctl32>, (dll, name): (Dll, &str), args: Vec<u32>, step: Step) -> Result<Reply, End> {
    let target = ctx.whole().0.api_gate(dll, name)?;
    let args = args.into_iter().map(Arg::Value).collect();
    Ok(Reply::Call(Callback { target, args, then: leaf::then::<Comctl32>(&Next::Toolbar(Stage::Painting(step))) }))
}

/// ブロックの中身を書く。
///
/// # 契約
/// - 拒む: 書けなければ `End`
/// - 後: ブロックが `bytes` @test(sake::guests toolbarshow::the_default_host_matches_windows)
fn write(ctx: &mut Ctx<'_, '_, Comctl32>, block: u32, bytes: &[u8]) -> Result<(), End> {
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(block), bytes).or_unsupported(API, Comctl32Case::OutOfHeap)
}

/// 帯 `hwnd` を DC `dc` へ描き始める。
///
/// # 契約
/// - 拒む: ブロックが取れなければ `End`
/// - 後: 版 6 の平らな帯はバッファを作り、他は親を問う @test(sake::guests toolbarshow::the_default_host_matches_windows) @test(sake::guests toolbarshow6::the_default_host_matches_windows) @test(sake::guests toolbarpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ブロックを取った後で止まる
pub(super) fn start(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd, dc): (u32, u32), aim: Aim) -> Result<Reply, End> {
    let block = ctx.heap_alloc(BLOCK)?.ok_or(unsupported(API, Comctl32Case::OutOfHeap))?;
    write(ctx, block, &[0; notify::BYTES])?;
    let job = Job { hwnd, dc, block, parent: 0, id: 0, aim, buffer: 0 };
    let version6 = bar(ctx.dll_mut(), hwnd)?.state.version6;
    if version6 && window_style(ctx, hwnd)? & FLAT != 0 {
        let size = draw::client(ctx, hwnd)?;
        let rect = sake_geom::Rect { left: 0, top: 0, right: size.width, bottom: size.height };
        let bytes: Vec<u8> = [rect.left, rect.top, rect.right, rect.bottom].iter().flat_map(|edge| edge.to_le_bytes()).collect();
        write(ctx, block, &bytes)?;
        let at = notify::slot(block).ok_or(unsupported(API, Comctl32Case::OutOfHeap))?;
        return call(ctx, (Dll::Uxtheme, "BeginBufferedPaint"), vec![dc, block, 0, 0, at], Step::Buffered(job));
    }
    call(ctx, (Dll::User32, "GetParent"), vec![hwnd], Step::Parented(job))
}

/// BeginPaint の DC `dc` への描画を始める ([`crate::screen`])。
///
/// # 契約
/// - 拒む: [`start`] の拒むものなら `End`
/// - 後: 描画の順の始め @test(sake::guests toolbarshow::the_default_host_matches_windows)
pub(crate) fn screen(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd, dc): (u32, u32), paint: u32) -> Result<Reply, End> {
    start(ctx, (hwnd, dc), Aim::Screen { paint })
}

/// この描画で親に地を塗らせるか。
///
/// # 契約
/// - 拒む: 無いウィンドウなら `End`
/// - 後: 平らな帯で、版 6 の描画か版 5.82 の WM_ERASEBKGND @test(sake::guests toolbarshow::the_default_host_matches_windows) @test(sake::guests toolbarshow6::the_default_host_matches_windows)
fn asks_parent(ctx: &mut Ctx<'_, '_, Comctl32>, job: Job) -> Result<bool, End> {
    let flat = window_style(ctx, job.hwnd)? & FLAT != 0;
    let version6 = bar(ctx.dll_mut(), job.hwnd)?.state.version6;
    Ok(flat && version6 != matches!(job.aim, Aim::Erase))
}

/// 親の答え `answer` (塗らせなければ 0) の後: 地を決めて、NM_CUSTOMDRAW を送るか、WM_ERASEBKGND を終える。
///
/// # 契約
/// - 拒む: [`draw::face`] の拒むもの、ブロックを返せなければ `End`
/// - 後: WM_ERASEBKGND は親が塗らなければ面の色を塗って TRUE。他は通知を送る @test(sake::guests toolbarshow::the_default_host_matches_windows) @test(sake::guests toolbarshow6::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描く途中の失敗
fn grounded(ctx: &mut Ctx<'_, '_, Comctl32>, job: Job, answer: u32) -> Result<Reply, End> {
    let flat = window_style(ctx, job.hwnd)? & FLAT != 0;
    if matches!(job.aim, Aim::Erase) {
        if !flat || answer == 0 {
            draw::face(ctx, job.hwnd, job.dc, Cover::Clip)?;
        }
        free(ctx, job.block)?;
        return Ok(Reply::Return(TRUE));
    }
    let ground = if flat && answer != 0 { Ground::Parent } else { Ground::Face };
    let client = draw::client(ctx, job.hwnd)?;
    write(ctx, job.block, &notify::custom_draw(Notice { from: job.hwnd, id: job.id, dc: job.dc, client }))?;
    call(ctx, (Dll::User32, "SendMessageW"), vec![job.parent, WM_NOTIFY, job.id, job.block], Step::Notified(job, ground))
}

/// ヒープのブロックを返す。
///
/// # 契約
/// - 拒む: 返せなければ `End`
/// - 後: 返す @test(sake::guests toolbarshow::the_default_host_matches_windows)
fn free(ctx: &mut Ctx<'_, '_, Comctl32>, block: u32) -> Result<(), End> {
    if !ctx.heap_free(block) {
        return Err(unsupported(API, Comctl32Case::OutOfHeap));
    }
    Ok(())
}

/// 親の DC の原点を `packed` ([`notify::shift`]) だけずらす (`back` なら戻す)。
///
/// # 契約
/// - 拒む: 入口の無い関数なら `End`
/// - 後: OffsetWindowOrgEx の呼び出し @test(sake::guests toolbarshow::the_default_host_matches_windows)
fn offset(ctx: &mut Ctx<'_, '_, Comctl32>, job: Job, packed: u32, back: bool, step: Step) -> Result<Reply, End> {
    let by = notify::shift(packed);
    let by = if back { notify::reversed(by) } else { by };
    call(ctx, (Dll::Gdi32, "OffsetWindowOrgEx"), vec![job.dc, by.x.cast_unsigned(), by.y.cast_unsigned(), 0], step)
}

/// [`call`] した関数が `result` で戻った。
///
/// # 契約
/// - 拒む: 親の無い帯、CDRF_DODEFAULT でない NM_CUSTOMDRAW の答え、描画の拒むものなら `End`
/// - 後: [`Step`] の次へ @test(sake::guests toolbarshow::the_default_host_matches_windows) @test(sake::guests toolbarshow6::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描く途中の失敗
pub(super) fn resumed(ctx: &mut Ctx<'_, '_, Comctl32>, step: Step, result: u32) -> Result<Reply, End> {
    match step {
        Step::Buffered(job) => {
            let at = notify::slot(job.block).ok_or(unsupported(API, Comctl32Case::OutOfHeap))?;
            let dc = abi::read_value::<u32>(ctx.process(), ctx.env(), Va::new(at)).or_unsupported(API, Comctl32Case::ScreenDc)?;
            if result == 0 || dc == 0 {
                return Err(unsupported(API, Comctl32Case::ScreenDc));
            }
            let job = Job { dc, buffer: result, ..job };
            call(ctx, (Dll::User32, "GetParent"), vec![job.hwnd], Step::Parented(job))
        }
        Step::Parented(job) => {
            if result == 0 {
                return Err(unsupported(API, Comctl32Case::ToolbarWindow));
            }
            call(ctx, (Dll::User32, "GetDlgCtrlID"), vec![job.hwnd], Step::Identified(Job { parent: result, ..job }))
        }
        Step::Identified(job) => {
            let job = Job { id: result, ..job };
            if !asks_parent(ctx, job)? {
                return grounded(ctx, job, 0);
            }
            write(ctx, job.block, &[0; 8])?;
            call(ctx, (Dll::User32, "MapWindowPoints"), vec![job.hwnd, job.parent, job.block, 1], Step::Mapped(job))
        }
        Step::Mapped(job) => offset(ctx, job, result, false, Step::Shifted(job, result)),
        Step::Shifted(job, by) => call(ctx, (Dll::User32, "SendMessageW"), vec![job.parent, WM_ERASEBKGND, job.dc, 0], Step::Erased(job, by)),
        Step::Erased(job, by) => offset(ctx, job, by, true, Step::Restored(job, result)),
        Step::Restored(job, answer) => grounded(ctx, job, answer),
        Step::Notified(job, ground) => {
            if result != 0 {
                return Err(unsupported(API, Comctl32Case::ToolbarDraw));
            }
            draw::painted(ctx, job.hwnd, job.dc, ground)?;
            if job.buffer == 0 {
                return finish(ctx, job);
            }
            call(ctx, (Dll::Uxtheme, "EndBufferedPaint"), vec![job.buffer, 1], Step::Ended(job))
        }
        Step::Ended(job) => finish(ctx, job),
    }
}

/// 描き終えたのでブロックを返し、画面の描画は EndPaint を呼ぶ。
///
/// # 契約
/// - 拒む: ブロックを返せなければ `End`
/// - 後: WM_PAINT の答えは 0 @test(sake::guests toolbarshow::the_default_host_matches_windows) @test(sake::guests toolbarpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ブロックを返した後で止まる
fn finish(ctx: &mut Ctx<'_, '_, Comctl32>, job: Job) -> Result<Reply, End> {
    free(ctx, job.block)?;
    match job.aim {
        Aim::Screen { paint } => screen::end(ctx, job.hwnd, paint),
        Aim::Sent | Aim::Erase => Ok(Reply::Return(0)),
    }
}
