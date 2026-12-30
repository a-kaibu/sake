//! クリップボード (user32 の OpenClipboard・EmptyClipboard・SetClipboardData・GetClipboardData など)。
//!
//! Windows 実機 (guest/clipboard.golden・clipboard2.golden) で測った規則:
//! - 開いたスレッドだけが閉じる・空にする・置く・取る・数え上げる (他は ERROR_CLIPBOARD_NOT_OPEN)。形式の有無・数・
//!   優先順位・持ち主・通し番号は開かずに問える。開いた窓かスレッドが無くなれば閉じる。
//! - 空にすると前の持ち主に WM_DESTROYCLIPBOARD を送り、開いた窓が持ち主になる。
//! - 閉じるときに中身が変わっていれば、文字の形式があれば CF_LOCALE と無い文字の形式を足し ([`text`])、見る窓に
//!   WM_DRAWCLIPBOARD を送り、知らせる窓に WM_CLIPBOARDUPDATE を投函する。
//! - 遅い描画 (NULL) の形式は、取るときに持ち主へ WM_RENDERFORMAT を送る。持ち主を壊すと WM_DESTROY の前に
//!   WM_RENDERALLFORMATS を送り、描かなかった形式を外す。
//! - 置いた手は中身を空にするか替えるまで同じ手のまま取れる。足した形式は取るたびに新しい手になる。
//!
//! ホストのクリップボードとは繋がっていない (ゲストのプロセスの中だけ)。GDI の手を置く形式は `Unsupported`。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake::win::args::ClipboardFormat;
use sake::win::handles::Handle as KernelHandle;
use kome::ThreadId;

use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use crate::then::UserThen;
use sake::win::callback::{Arg, Then};
use crate::clipboard::cases::ClipboardCase;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use sake::win::{Reply, state};

use super::api::{send, window_or_fail};
use super::{Hwnd, TickCount};

mod asked;
pub(crate) mod cases;
mod text;
#[cfg(kani)]
mod proofs;

use sake_user32_core::clipask;
use sake_user32_core::clipboard::{self as core_board, CF_LOCALE, Data, Format, PlacedBlock, Process};
use sake_user32_core::clipboard::formats::{TextFormat, terminate};

/// 全てのプロセスで一つのクリップボード。
pub(crate) type Board = core_board::Board<ThreadId, Hwnd>;
/// クリップボードの中身が変わったことの知らせ。
pub type Notice = core_board::Notice<Hwnd>;

/// クリップボードの関数。
pub static APIS: [Api; 18] = [
    row!(User32, "OpenClipboard", portable open_clipboard),
    row!(User32, "CloseClipboard", portable close_clipboard),
    row!(User32, "EmptyClipboard", portable empty_clipboard),
    row!(User32, "SetClipboardData", portable set_clipboard_data),
    row!(User32, "GetClipboardData", portable get_clipboard_data),
    row!(User32, "IsClipboardFormatAvailable", pure(asked::board) clipask::is_format_available),
    row!(User32, "CountClipboardFormats", narrow pure(asked::board) clipask::count_formats, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "EnumClipboardFormats", narrow pure(asked::board) clipask::enum_formats, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetPriorityClipboardFormat", narrow pure(asked::list) clipask::priority_format, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetClipboardFormatNameA", narrow pure(asked::names) clipask::format_name_a, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetClipboardSequenceNumber", narrow pure(asked::board) clipask::sequence_number, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetClipboardOwner", narrow pure(asked::board) clipask::owner, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetOpenClipboardWindow", narrow pure(asked::board) clipask::open_window, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "SetClipboardViewer", portable set_clipboard_viewer),
    row!(User32, "GetClipboardViewer", narrow pure(asked::board) clipask::viewer, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "ChangeClipboardChain", portable change_clipboard_chain),
    row!(User32, "AddClipboardFormatListener", pure(asked::listeners) clipask::add_listener),
    row!(User32, "RemoveClipboardFormatListener", pure(asked::listeners) clipask::remove_listener),
];

/// ERROR_CLIPBOARD_NOT_OPEN
const NOT_OPEN: WinError = WinError::code::<1418>();
/// ERROR_NOT_FOUND
const NOT_FOUND: WinError = WinError::code::<1168>();

/// WM_RENDERFORMAT。
pub(super) const WM_RENDERFORMAT: u32 = 0x0305;
/// WM_RENDERALLFORMATS。
pub(super) const WM_RENDERALLFORMATS: u32 = 0x0306;
/// WM_DESTROYCLIPBOARD。
pub(super) const WM_DESTROYCLIPBOARD: u32 = 0x0307;
/// WM_DRAWCLIPBOARD。
pub(super) const WM_DRAWCLIPBOARD: u32 = 0x0308;
/// WM_CHANGECBCHAIN。
pub(super) const WM_CHANGECBCHAIN: u32 = 0x030D;
/// WM_CLIPBOARDUPDATE。
pub(super) const WM_CLIPBOARDUPDATE: u32 = 0x031D;

/// 終わるスレッド `thread` をクリップボードから外す ([`User::thread_exited`] の前に呼ぶ)。知らせる相手のいる変化があったか。
///
/// # 契約
/// - 後: そのスレッドとそのウィンドウはクリップボードを開いても持ってもいない。見る窓か知らせる窓に知らせる変化があれば真 @test(sake::guests clipboard::the_default_host_matches_windows)
pub(crate) fn thread_quits(user: &mut User, thread: ThreadId) -> bool {
    let mut owned: Vec<Hwnd> = Vec::new();
    for (hwnd, window) in &user.windows {
        if window.thread == thread {
            owned.push(*hwnd);
        }
    }
    user.clipboard.quit(thread, &owned)
}

/// 手続きが戻った後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum ClipStep {
    /// WM_DESTROYCLIPBOARD が戻った。空にする。
    Emptied,
    /// WM_RENDERFORMAT が戻った。
    Rendered {
        /// 描くよう頼んだ形式。
        source: Format,
        /// 取る形式。
        wanted: Format,
    },
    /// WM_DRAWCLIPBOARD が戻った。知らせる窓へ投函して続ける。
    Drawn {
        /// 知らせ。
        notice: Notice,
        /// 知らせた後。
        after: Announced,
    },
}

/// 知らせた後にすること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Announced {
    /// この値を返す。
    Value(u32),
    /// 開いていれば壊した持ち主の代わりに無い文字の形式を足し、窓の破棄を続ける。
    Disowned(Box<super::Destruction>),
}

/// 窓の番号 (0 は無し)。
const fn named_window(hwnd: u32) -> Option<Hwnd> {
    if hwnd == 0 { None } else { Some(Hwnd(hwnd)) }
}

/// 窓を語にする (無ければ 0)。
fn window_number(hwnd: Option<Hwnd>) -> u32 {
    hwnd.map(|hwnd| hwnd.0).absent(Absent::Unset, 0)
}

/// 呼んだスレッドの窓へ送る。
///
/// # 契約
/// - 拒む: 別のスレッドの窓なら `Unsupported`、窓が無ければ内部の不変条件の違反
/// - 後: 窓の手続きを呼び、戻れば `then` へ続ける答え @test(sake::guests clipboard::the_default_host_matches_windows)
fn send_here(ctx: &Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32, then: Then) -> Result<Reply, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("クリップボードの窓が無い"))?;
    if window.thread != ctx.thread() {
        return Err(unsupported(api, User32Case::MessageToOtherThreadWindow));
    }
    send(ctx, hwnd, message, Arg::Value(wparam), Arg::Value(lparam), then)
}

/// # 契約
/// - 拒む: 別のスレッドの窓は `Unsupported`
/// - 後: 無い窓は ERROR_INVALID_WINDOW_HANDLE、別のスレッドか別の窓が開いていれば ERROR_ACCESS_DENIED で FALSE。他は開いて TRUE (最後のエラーは変えない) @test(sake::guests clipboard::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn open_clipboard(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    if hwnd.0 != 0
        && let Err(reply) = super::api::own_window_or_fail(ctx, "OpenClipboard", hwnd.0)?
    {
        return Ok(reply);
    }
    let thread = ctx.thread();
    if ctx.dll_mut().clipboard.open(thread, named_window(hwnd.0)) { Ok(Reply::Return(TRUE)) } else { ctx.fail(WinError::ACCESS_DENIED, FALSE) }
}

/// 呼んだスレッドが開いているか。
///
/// # 契約
/// - 後: 開いていれば真 @test(sake::guests clipboard::the_default_host_matches_windows)
fn opened(ctx: &Ctx<'_, '_, User>) -> bool {
    ctx.dll().clipboard.opened_by(ctx.thread())
}

/// # 契約
/// - 拒む: [`announce`] の拒むもの
/// - 後: 開いていなければ ERROR_CLIPBOARD_NOT_OPEN で FALSE。他は閉じ、変わっていれば知らせて TRUE @test(sake::guests clipboard::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, ()) -> Result<Reply, End>)]
fn close_clipboard(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    if !opened(ctx) {
        return ctx.fail(NOT_OPEN, FALSE);
    }
    match ctx.dll_mut().clipboard.close() {
        Some(notice) => announce(ctx, notice, Announced::Value(TRUE)),
        None => Ok(Reply::Return(TRUE)),
    }
}

/// 中身が変わったことを知らせる。
///
/// # 契約
/// - 拒む: 別のスレッドの見る窓は `Unsupported`。投函の kome の失敗なら `End`
/// - 後: 見る窓が在れば WM_DRAWCLIPBOARD (wParam は持ち主) を送り、戻れば投函へ続ける。無ければすぐに投函して `after` へ @test(sake::guests clipboard2::the_default_host_matches_windows)
/// - 順序: 送ってから投函する
pub(super) fn announce(ctx: &mut Ctx<'_, '_, User>, notice: Notice, after: Announced) -> Result<Reply, End> {
    match notice.viewer {
        Some(viewer) => {
            let owner = window_number(notice.owner);
            send_here(ctx, "CloseClipboard", viewer, WM_DRAWCLIPBOARD, owner, 0, UserThen::Clipboard(ClipStep::Drawn { notice, after }).then())
        }
        None => post_updates(ctx, &notice, after),
    }
}

/// 知らせる窓へ WM_CLIPBOARDUPDATE を投函する。
///
/// # 契約
/// - 拒む: 投函の kome の失敗なら `End`
/// - 後: 知らせの窓の順に WM_CLIPBOARDUPDATE を投函し (送る間に壊れた窓は飛ばす)、`after` へ続ける @test(sake::guests clipboard2::the_default_host_matches_windows)
fn post_updates(ctx: &mut Ctx<'_, '_, User>, notice: &Notice, after: Announced) -> Result<Reply, End> {
    for listener in &notice.listeners {
        let Some(thread) = ctx.dll().window(listener.0).map(|window| window.thread) else { continue };
        let time = TickCount::at(ctx.now());
        let pt = ctx.dll().desktop.cursor;
        let (user, _, env) = ctx.parts();
        super::msg::post(user, env, thread, super::Message { hwnd: listener.0, message: WM_CLIPBOARDUPDATE, wparam: u64::from(notice.count), lparam: 0, time, pt })?;
    }
    match after {
        Announced::Value(value) => Ok(Reply::Return(value)),
        Announced::Disowned(it) => {
            ctx.dll_mut().clipboard.disowned();
            super::destroy::resume(ctx, it)
        }
    }
}

/// # 契約
/// - 拒む: 別のスレッドの持ち主と、別のプロセスの置いた中身は `Unsupported`
/// - 後: 開いていなければ ERROR_CLIPBOARD_NOT_OPEN で FALSE。持ち主がいれば WM_DESTROYCLIPBOARD を送り、戻れば (いなければすぐに) 空にして TRUE @test(sake::guests clipboard::the_default_host_matches_windows)
/// - 順序: 送ってから空にする
#[flux_rs::spec(fn(&mut Ctx<User>, ()) -> Result<Reply, End>)]
fn empty_clipboard(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    if !opened(ctx) {
        return ctx.fail(NOT_OPEN, FALSE);
    }
    match ctx.dll().clipboard.owner() {
        Some(owner) => send_here(ctx, "EmptyClipboard", owner, WM_DESTROYCLIPBOARD, 0, 0, UserThen::Clipboard(ClipStep::Emptied).then()),
        None => emptied(ctx),
    }
}

/// 呼んだスレッドのプロセスのブロック `block` の手。
///
/// # 契約
/// - 拒む: 別のプロセスのブロックは `Unsupported` (Windows は中身を写す)
/// - 後: 置いたときの手 @test(sake::guests clipboard::the_default_host_matches_windows)
fn own_block(ctx: &Ctx<'_, '_, User>, api: &'static str, block: PlacedBlock) -> Result<u32, End> {
    block.within(Process(ctx.core().pid)).ok_or(unsupported(api, ClipboardCase::OtherProcess))
}

/// 空にする。
///
/// # 契約
/// - 拒む: 別のプロセスの手か、置いた手をゲストが解放していれば `Unsupported`
/// - 後: 形式を無くし、開いた窓を持ち主にし、置いた手と作った手を解放して TRUE @test(sake::guests clipboard::the_default_host_matches_windows)
fn emptied(ctx: &mut Ctx<'_, '_, User>) -> Result<Reply, End> {
    for handle in ctx.dll_mut().clipboard.empty() {
        let handle = own_block(ctx, "EmptyClipboard", handle)?;
        super::needs::free_global(ctx, "EmptyClipboard", handle)?;
    }
    Ok(Reply::Return(TRUE))
}

/// 手続きが戻った後の続き。
///
/// # 契約
/// - 拒む: 続きの各々の拒むもの
/// - 後: 空にする・取り直す・投函する続き。WM_RENDERFORMAT に描かなかった形式は遅い描画のまま残り、最後のエラーを 0 にして NULL @test(sake::guests clipboard2::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 続きの各々の失敗
pub(super) fn returned(ctx: &mut Ctx<'_, '_, User>, step: ClipStep) -> Result<Reply, End> {
    match step {
        ClipStep::Emptied => emptied(ctx),
        ClipStep::Rendered { source, wanted } => {
            ctx.dll_mut().clipboard.render(None);
            if !matches!(ctx.dll().clipboard.data(source), Some(Data::Placed(_))) {
                return ctx.fail(WinError::SUCCESS, 0);
            }
            get(ctx, wanted)
        }
        ClipStep::Drawn { notice, after } => post_updates(ctx, &notice, after),
    }
}

/// GDI の手か、Global のメモリの手でない中身を置く形式 (CF_BITMAP・CF_METAFILEPICT・CF_DIB・CF_PALETTE・CF_ENHMETAFILE・CF_DIBV5、
/// CF_OWNERDISPLAY から CF_DSPENHMETAFILE、CF_GDIOBJFIRST から CF_GDIOBJLAST)。
const fn drawn_format(format: u32) -> bool {
    matches!(format, 2 | 3 | 8 | 9 | 14 | 17 | 0x80..=0x8E | 0x300..=0x3FF)
}

/// # 契約
/// - 拒む: 画像と表示用の形式、別のプロセスの置いた前の中身、持ち主のいない遅い描画、Global のメモリの手でない中身、捨てたブロック、2 バイトより短い CF_UNICODETEXT は `Unsupported`
/// - 後: 開いていないか形式 0 なら ERROR_CLIPBOARD_NOT_OPEN で 0。NULL は遅い描画の形式にして 0 (最後のエラーは変えない)。他は手を置いて (文字の形式は最後の字を 0 にし、替えた前の手は解放する) 同じ手を返す。最後のエラーは、動かせるブロックなら 0、固定のブロックなら変えない @test(sake::guests clipboard::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (ClipboardFormat, KernelHandle)) -> Result<Reply, End>)]
fn set_clipboard_data(ctx: &mut Ctx<'_, '_, User>, (format, handle): (ClipboardFormat, KernelHandle)) -> Result<Reply, End> {
    const API: &str = "SetClipboardData";
    if !opened(ctx) || format.0 == 0 {
        return ctx.fail(NOT_OPEN, 0);
    }
    if drawn_format(format.0) {
        return Err(unsupported(API, ClipboardCase::Picture));
    }
    let format = Format(format.0);
    let data = if handle.0 == 0 {
        if ctx.dll().clipboard.owner().is_none() {
            return Err(unsupported(API, ClipboardCase::DelayedWithoutOwner));
        }
        Data::Delayed
    } else {
        if let Some(text) = TextFormat::of(format) {
            let (at, mut bytes) = super::needs::global_bytes(ctx, API, handle.0)?;
            if bytes.len() < text.unit() {
                return Err(unsupported(API, ClipboardCase::ShortText));
            }
            terminate(&mut bytes, text);
            write(ctx, at, &bytes)?;
        }
        if super::needs::global_moveable(ctx, API, handle.0)? {
            ctx.set_last_error(WinError::SUCCESS)?;
        }
        Data::Placed(PlacedBlock::new(Process(ctx.core().pid), handle.0))
    };
    if let Some(old) = ctx.dll_mut().clipboard.place(format, data) {
        let old = own_block(ctx, API, old)?;
        super::needs::free_global(ctx, API, old)?;
    }
    Ok(Reply::Return(handle.0))
}

/// Global のブロックの中身へ書く。
///
/// # 契約
/// - 拒む: 書けなければ内部の不変条件の違反 (ヒープのブロックは書ける)
/// - 後: `at` から `bytes` が在る @test(sake::guests clipboard::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, &[u8]) -> Result<(), End>)]
fn write(ctx: &mut Ctx<'_, '_, User>, at: u32, bytes: &[u8]) -> Result<(), End> {
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(at), bytes).or_fault()?.map_err(|_| state("Global のブロックへ書けない"))
}

/// # 契約
/// - 拒む: [`get`] の拒むもの
/// - 後: 開いていなければ ERROR_CLIPBOARD_NOT_OPEN で NULL。他は [`get`] @test(sake::guests clipboard::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`get`] と同じ
#[flux_rs::spec(fn(&mut Ctx<User>, (ClipboardFormat,)) -> Result<Reply, End>)]
fn get_clipboard_data(ctx: &mut Ctx<'_, '_, User>, (format,): (ClipboardFormat,)) -> Result<Reply, End> {
    if !opened(ctx) {
        return ctx.fail(NOT_OPEN, 0);
    }
    get(ctx, Format(format.0))
}

/// `wanted` の中身の手を返す。
///
/// # 契約
/// - 拒む: 別のスレッドの持ち主の遅い描画、別のプロセスの置いた中身、測っていない地域の CF_LOCALE、測っていない字の変換は `Unsupported`
/// - 後: 無い形式は ERROR_NOT_FOUND で NULL。遅い描画の形式 (か、作る元が遅い描画) なら持ち主へ WM_RENDERFORMAT を送って続ける。置いた形式は置いた手、足した形式は作った新しい手を返して最後のエラーは 0。取れなければ ERROR_NOT_ENOUGH_MEMORY で NULL @test(sake::guests clipboard2::the_default_host_matches_windows)
fn get(ctx: &mut Ctx<'_, '_, User>, wanted: Format) -> Result<Reply, End> {
    const API: &str = "GetClipboardData";
    let contents = match ctx.dll().clipboard.data(wanted) {
        None => return ctx.fail(NOT_FOUND, 0),
        Some(Data::Placed(block)) => {
            let handle = own_block(ctx, API, block)?;
            return ctx.fail(WinError::SUCCESS, handle);
        }
        Some(Data::Delayed) => return render(ctx, wanted, wanted),
        Some(Data::Made) if wanted == CF_LOCALE => sake_user32_core::keyboard::LANGUAGE.to_le_bytes().to_vec(),
        Some(Data::Made) => {
            let source = TextFormat::of(wanted).and_then(|text| ctx.dll().clipboard.source(text)).ok_or(state("足した文字の形式の元が無い"))?;
            let from = source.from.format();
            let Some(Data::Placed(block)) = ctx.dll().clipboard.data(from) else { return render(ctx, from, wanted) };
            let handle = own_block(ctx, API, block)?;
            let (_, bytes) = super::needs::global_bytes(ctx, API, handle)?;
            let locale = locale(ctx)?;
            let page = text::locale_page(locale).ok_or(unsupported(API, ClipboardCase::Locale))?;
            text::converted(&bytes, source, page, ctx.core().code_page).ok_or(unsupported(API, ClipboardCase::UnmeasuredChar))?
        }
    };
    let Some((handle, at)) = super::needs::alloc_global(ctx, API, contents.len())? else { return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0) };
    write(ctx, at, &contents)?;
    let block = PlacedBlock::new(Process(ctx.core().pid), handle);
    ctx.dll_mut().clipboard.keep(wanted, block);
    ctx.fail(WinError::SUCCESS, handle)
}

/// 持ち主に形式 `source` を描かせ、戻れば `wanted` を取る。
///
/// # 契約
/// - 拒む: 別のスレッドの持ち主は `Unsupported`、持ち主がいなければ内部の不変条件の違反 (持ち主の無くなるときに遅い描画の形式は外れる)
/// - 後: 頼んだ形式を覚えて WM_RENDERFORMAT (wParam は `source`) を送る答え @test(sake::guests clipboard2::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 覚えた後で送り先が別のスレッドと分かる
fn render(ctx: &mut Ctx<'_, '_, User>, source: Format, wanted: Format) -> Result<Reply, End> {
    let owner = ctx.dll().clipboard.owner().ok_or(state("遅い描画の形式の持ち主がいない"))?;
    ctx.dll_mut().clipboard.render(Some(source));
    send_here(ctx, "GetClipboardData", owner, WM_RENDERFORMAT, source.0, 0, UserThen::Clipboard(ClipStep::Rendered { source, wanted }).then())
}

/// CF_LOCALE の地域。
///
/// # 契約
/// - 拒む: 4 バイトより短いか遅い描画の CF_LOCALE は `Unsupported`
/// - 後: 置いた CF_LOCALE の最初の語、足したものなら入力の言語 @test(sake::guests clipboard2::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<User>) -> Result<u32, End>)]
fn locale(ctx: &mut Ctx<'_, '_, User>) -> Result<u32, End> {
    const API: &str = "GetClipboardData";
    match ctx.dll().clipboard.data(CF_LOCALE) {
        Some(Data::Placed(block)) => {
            let handle = own_block(ctx, API, block)?;
            let (_, bytes) = super::needs::global_bytes(ctx, API, handle)?;
            let word = bytes.first_chunk::<4>().ok_or(unsupported(API, ClipboardCase::Locale))?;
            Ok(u32::from_le_bytes(*word))
        }
        Some(Data::Delayed) => Err(unsupported(API, ClipboardCase::Locale)),
        Some(Data::Made) | None => Ok(sake_user32_core::keyboard::LANGUAGE),
    }
}

/// # 契約
/// - 拒む: 別のスレッドの窓は `Unsupported`
/// - 後: 無い窓は ERROR_INVALID_WINDOW_HANDLE で NULL。他は (NULL も) 鎖の頭にし、[`announce`] して、前の頭を返す (最後のエラーは変えない) @test(sake::guests clipboard2::the_default_host_matches_windows)
/// - 順序: 頭にしてから送る
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn set_clipboard_viewer(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    const API: &str = "SetClipboardViewer";
    if hwnd.0 != 0
        && let Err(reply) = super::api::own_window_or_fail(ctx, API, hwnd.0)?
    {
        return Ok(reply);
    }
    let previous = window_number(ctx.dll_mut().clipboard.set_viewer(named_window(hwnd.0)));
    let notice = ctx.dll_mut().clipboard.notice();
    announce(ctx, notice, Announced::Value(previous))
}

/// # 契約
/// - 拒む: 別のスレッドの頭の窓と、無い次の窓は `Unsupported`
/// - 後: 無い窓を外すなら ERROR_INVALID_WINDOW_HANDLE で FALSE。頭を外すなら `next` を頭にして TRUE。他は頭へ WM_CHANGECBCHAIN (外す窓、次の窓) を送った答え、頭が無ければ FALSE (最後のエラーは変えない) @test(sake::guests clipboard2::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Hwnd)) -> Result<Reply, End>)]
fn change_clipboard_chain(ctx: &mut Ctx<'_, '_, User>, (removed, next): (Hwnd, Hwnd)) -> Result<Reply, End> {
    const API: &str = "ChangeClipboardChain";
    if let Err(reply) = window_or_fail(ctx, removed.0, FALSE)? {
        return Ok(reply);
    }
    if next.0 != 0 && ctx.dll().window(next.0).is_none() {
        return Err(unsupported(API, User32Case::MissingWindow));
    }
    match ctx.dll().clipboard.viewer() {
        Some(head) if head.0 == removed.0 => {
            ctx.dll_mut().clipboard.set_viewer(named_window(next.0));
            Ok(Reply::Return(TRUE))
        }
        Some(head) => send_here(ctx, API, head, WM_CHANGECBCHAIN, removed.0, next.0, Then::Result),
        None => Ok(Reply::Return(FALSE)),
    }
}
