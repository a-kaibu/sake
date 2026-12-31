//! メニューの行の項目を計るメッセージ (WM_UAHINITMENU・WM_UAHMEASUREMENUITEM) と、その既定の処理、WM_NCCALCSIZE の並べ方。

use super::font::{MenuFont, TEXT_HEIGHT};
use super::item::UNLAID_KINDS;
use super::{ITEM_HEIGHT, ITEM_PAD, LAYOUT, ODT_MENU, WM_UAHINITMENU, WM_UAHMEASUREMENUITEM, rect};
use crate::User;
use crate::cases::User32Case;
use crate::seq::{self, Check, Done, Param, Send, Step};
use crate::{Hwnd, Rect};
use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::{At, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::{Reply, access_violation};
use sake_gdi32::Hgdi;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_user32_core::mapping::extent;

/// UAHMEASUREMENUITEM の語の数。
pub(super) const MEASURE_WORDS: usize = 23;

/// メニュー `handle` の最上段の項目の幅 (文字の幅の和に [`ITEM_PAD`] を足す)。
///
/// # 契約
/// - 拒む: メニューでない、項目が無い、様式か高さの上限か背景を変えた ([`whole::Whole::plain`] でない)、[`MenuFont::text_width`] の拒む名前なら `End`
/// - 後: 位置の順の各項目の (文字の幅の和、項目の幅) @test(sake::guests menu::the_default_host_matches_windows)
pub(super) fn widths(ctx: &Ctx<'_, '_, User>, handle: u32) -> Result<Vec<(i32, i32)>, End> {
    let menu = ctx.dll().menus.bar(handle).ok_or(unsupported(LAYOUT, User32Case::DestroyedMenu))?;
    if menu.items.is_empty() {
        return Err(unsupported(LAYOUT, User32Case::MenuWithoutItems));
    }
    if !menu.whole.plain() {
        return Err(unsupported(LAYOUT, User32Case::MenuBarLook));
    }
    let mut out = Vec::with_capacity(menu.items.len());
    let font = MenuFont::of(ctx.core().code_page);
    for item in &menu.items {
        let text = font.text_width(item.name())?;
        out.push((text, text.saturating_add(ITEM_PAD)));
    }
    Ok(out)
}

/// メニューの行を計るメッセージの lParam (DC は送るときのもの)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Measure {
    /// WM_UAHINITMENU の UAHMENU。
    Init {
        /// メニュー。
        menu: u32,
        /// メニューの旗。
        flags: u32,
    },
    /// WM_UAHMEASUREMENUITEM の UAHMEASUREMENUITEM。
    Item {
        /// メニュー。
        menu: u32,
        /// 項目の位置。
        position: u32,
        /// 項目の番号かサブメニューのハンドル。
        item: u32,
        /// 文字の幅の和。
        text: i32,
        /// 既定の処理の前の高さ ([`MenuFont::height_before`])。
        height_before: i32,
        /// メニューの旗。
        flags: u32,
    },
}

impl Measure {
    /// 送る中身と、既定の処理が書いた後の中身 (WM_UAHINITMENU は `None`)。
    ///
    /// # 契約
    /// - 後: UAHMENU は {メニュー, DC, 旗}。UAHMEASUREMENUITEM は 23 語 (0: ODT_MENU、2: 項目、4: 書体の前の高さ、6: メニュー、7: DC、8: 旗、9: 位置、他は 0) と、既定の処理の後 (3: 項目の幅、4: ITEM_HEIGHT、12・13: 文字の幅と TEXT_HEIGHT) @test(sake::guests menu::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn bytes(self, dc: Hgdi) -> (Vec<u8>, Option<Vec<u8>>) {
        let flat = |words: &[u32]| sake::guest::le_bytes(words);
        match self {
            Self::Init { menu, flags } => (flat(&[menu, dc.0, flags]), None),
            Self::Item { menu, position, item, text, height_before, flags } => {
                let mut words = [0u32; MEASURE_WORDS];
                words[0] = ODT_MENU;
                words[2] = item;
                words[4] = height_before.cast_unsigned();
                words[6] = menu;
                words[7] = dc.0;
                words[8] = flags;
                words[9] = position;
                let before = flat(&words);
                measured(&mut words, text);
                (before, Some(flat(&words)))
            }
        }
    }
}

/// ウィンドウ `hwnd` の行のメニューの、位置 `position` の項目を計るメッセージ (`None` は WM_UAHINITMENU)。旗は `flags`。
///
/// # 契約
/// - 拒む: ウィンドウのメニューが無い、範囲の外の位置、[`MenuFont::text_width`] の拒む名前なら `End`
/// - 後: 上のメッセージの中身 @test(sake::guests menu::the_default_host_matches_windows) @test(sake::guests menulazy::the_default_host_matches_windows)
pub(crate) fn measure_message(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, position: Option<u32>, flags: u32) -> Result<Measure, End> {
    let handle = ctx.dll().bars.handle(hwnd).ok_or(unsupported(LAYOUT, User32Case::RemovedWhileMeasuring))?;
    let Some(position) = position else { return Ok(Measure::Init { menu: handle, flags }) };
    let menu = ctx.dll().menus.bar(handle).ok_or(unsupported(LAYOUT, User32Case::DestroyedMenu))?;
    let index = usize::try_from(position).map_err(|_| unsupported(LAYOUT, User32Case::TooManyItems))?;
    let found = menu.items.get(index).ok_or(unsupported(LAYOUT, User32Case::UahMeasureOutOfRange))?;
    let font = MenuFont::of(ctx.core().code_page);
    let item = found.sub.absent(Absent::Unset, found.id);
    let text = font.text_width(found.name())?;
    Ok(Measure::Item { menu: handle, position, item, text, height_before: font.height_before(), flags })
}

/// ウィンドウ `hwnd` に題名の欄があるか (無いウィンドウの項目は計らない。Windows 実機 guest/popmenu.golden の plain)。
///
/// # 契約
/// - 後: ウィンドウがあって題名の欄があれば真 @test(sake::guests popmenu::the_default_host_matches_windows)
pub(super) fn captioned_window(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> bool {
    ctx.dll().window(hwnd.0).is_some_and(|window| crate::frame::captioned(window.style))
}

/// 計るメッセージの UAHMENU の旗の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Flagging {
    /// 枠の処理 (WM_NCCALCSIZE・描く): [`sake_user32_core::menu::bar::Bar::flags`]。
    Frame,
    /// GetMenuItemRect の並べ直し: [`sake_user32_core::menu::bar::Bar::bare_flags`]。
    Rect,
}

/// ウィンドウ `hwnd` のメニュー `handle` を計るメッセージの段: WM_UAHINITMENU (並べる前の旗) と、題名の欄のあるウィンドウなら、まだ
/// 計っていない最上段の項目ごとの WM_UAHMEASUREMENUITEM (並べた後の旗。手続きが既定の処理と違う中身を返せば拒む) を位置の順に。
/// どれも同じ DC を使う。メニューを並べたことにして、最上段の項目を全て計ったことにする。
///
/// # 契約
/// - 拒む: [`widths`] の拒むメニュー、丸の印と右寄せの他の種類かビットマップの最上段の項目なら `End`
/// - 後: 上の段 @test(sake::guests menu::the_default_host_matches_windows) @test(sake::guests setmenu::the_default_host_matches_windows) @test(sake::guests menulazy::the_default_host_matches_windows)
pub(super) fn measuring(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, handle: u32, flagging: Flagging) -> Result<Vec<Step>, End> {
    widths(ctx, handle)?;
    let captioned = captioned_window(ctx, hwnd);
    let dc = crate::needs::window_dc(ctx, hwnd, None)?;
    let menu = ctx.dll_mut().menus.bar_mut(handle).ok_or(unsupported(LAYOUT, User32Case::DestroyedMenu))?;
    // 灰色や選べない項目も、他と同じに並べる (Windows 実機 guest/formmenu.golden の draw.enabled・graybar.golden)。
    if menu.items.iter().any(|item| item.kind.has(UNLAID_KINDS) || item.bitmap != 0) {
        return Err(unsupported(LAYOUT, User32Case::LayOutTopItemKind));
    }
    let flags = |bar: sake_user32_core::menu::bar::Bar| match flagging {
        Flagging::Frame => bar.flags(),
        Flagging::Rect => bar.bare_flags(),
    };
    let send = |message, position, flags, check| Step::Send(Send { hwnd, message, wparam: Param::Value(0), lparam: Param::Measure { hwnd, position, flags, dc, last: false }, check });
    let initial = flags(menu.bar);
    menu.bar.laid_out = true;
    let laid = flags(menu.bar);
    let measured = if captioned { menu.items.as_slice() } else { &[] };
    let unmeasured = measured.iter().enumerate().filter(|(_, item)| !item.measured).map(|(position, _)| u32::try_from(position));
    let unmeasured = unmeasured.collect::<Result<Vec<_>, _>>().map_err(|_| unsupported(LAYOUT, User32Case::TooManyItems))?;
    let mut steps = vec![send(WM_UAHINITMENU, None, initial, Check::MenuInit(hwnd))];
    for &position in &unmeasured {
        steps.push(send(WM_UAHMEASUREMENUITEM, Some(position), laid, Check::Nothing));
    }
    if let Some(Step::Send(Send { lparam: Param::Measure { last, .. }, .. })) = steps.last_mut() {
        *last = true;
    }
    for item in menu.items.iter_mut().filter(|_| captioned) {
        item.measured = true;
    }
    // プロセスで最初に項目を計る前に、最後のエラーを 0 にする (Windows 実機 guest/formmenu.golden の setmenu.one)。
    if steps.len() > 1 && !core::mem::replace(&mut ctx.dll_mut().local.menu_item_measured, true) {
        steps.insert(1, Step::Succeed);
    }
    Ok(steps)
}

/// UAHMEASUREMENUITEM の語へ既定の処理の答え (文字の幅の和 `text` の項目) を書く。
///
/// # 契約
/// - 後: 3 に項目の幅 (`text` + ITEM_PAD)、4 に ITEM_HEIGHT、12 に `text`、13 に TEXT_HEIGHT @test(sake::guests menu::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut [u32; _], i32))]
const fn measured(words: &mut [u32; MEASURE_WORDS], text: i32) {
    words[3] = text.saturating_add(ITEM_PAD).cast_unsigned();
    words[4] = ITEM_HEIGHT.cast_unsigned();
    words[12] = text.cast_unsigned();
    words[13] = TEXT_HEIGHT.cast_unsigned();
}

/// WM_UAHMEASUREMENUITEM の既定の処理: lParam の UAHMEASUREMENUITEM のメニュー (6 番の語) の位置 (9 番の語) の項目を計って書く。
///
/// # 契約
/// - 拒む: メニューでない、範囲の外の位置、[`MenuFont::text_width`] の拒む名前なら `End`
/// - 後: 項目の幅と高さと文字の大きさを書き、最後のエラーを 0 にして (Windows 実機 guest/menuicon.golden: 次の
///   WM_UAHMEASUREMENUITEM に入るときに 0) 0。読み書きできなければ access violation @test(sake::guests menu::the_default_host_matches_windows) @test(sake::guests menuicon::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, Option<&crate::defproc::Copied>) -> Result<Reply, End>)]
pub(crate) fn measure_item(ctx: &mut Ctx<'_, '_, User>, lparam: u32, copied: Option<&crate::defproc::Copied>) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = LAYOUT;
    let mut words = match crate::defproc::words::<MEASURE_WORDS>(ctx, lparam, copied)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    let menu = ctx.dll().menus.get(words[6]).ok_or(unsupported(API, User32Case::UahMeasureNotMenu))?;
    let item = usize::try_from(words[9]).ok().and_then(|index| menu.items.get(index)).ok_or(unsupported(API, User32Case::UahMeasureOutOfRange))?;
    measured(&mut words, MenuFont::of(ctx.core().code_page).text_width(item.name())?);
    let bytes = crate::defproc::Copied::written(copied, sake::guest::le_bytes(&words))?;
    match abi::write_bytes(ctx.core().process, ctx.env(), Va::new(lparam), &bytes).or_fault()? {
        Ok(()) => ctx.fail(WinError::SUCCESS, 0),
        Err(fault) => Ok(Reply::Raise(access_violation(at.eip, fault))),
    }
}

/// メニューの行を並べ終えたときの WM_NCCALCSIZE の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Placing {
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// 書く長方形の番地 (WM_NCCALCSIZE の lParam)。
    pub lparam: u32,
    /// 渡されたウィンドウの長方形。
    pub rect: Rect,
    /// 既定の処理を呼んだスレッドと番地。
    pub(crate) at: At,
}

/// メニューつきのウィンドウの WM_NCCALCSIZE (wParam 0) の既定の処理: [`measuring`] のメッセージを送り、終われば [`placed`] が行を
/// 並べる。
///
/// # 契約
/// - 拒む: [`measuring`] の拒むもの、列を処理できなければ `End`
/// - 後: 上の列を始める @test(sake::guests menu::the_default_host_matches_windows) @test(sake::guests setmenu::the_default_host_matches_windows) @test(sake::guests popmenu::the_default_host_matches_windows)
/// - 順序: WM_UAHINITMENU → 位置の順の WM_UAHMEASUREMENUITEM → 並べて長方形を書く
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32, Rect) -> Result<Reply, End>)]
pub(crate) fn calc_size(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, handle: u32, lparam: u32, rect: Rect) -> Result<Reply, End> {
    let at = ctx.at();
    let steps = measuring(ctx, hwnd, handle, Flagging::Frame)?;
    seq::run(ctx, at.thread, steps, Done::MenuBar(Placing { hwnd, lparam, rect, at }))
}

/// 計るメッセージを送り終えた: 項目を並べてウィンドウに覚え、クライアントの長方形を書く。
///
/// # 契約
/// - 拒む: ウィンドウかメニューが無い、[`widths`]・[`layout`] の拒むもの、様式の枠を測っていなければ `End`
/// - 後: 行に並べた項目をウィンドウに覚え、渡された長方形を枠とメニューの行だけ縮めて書いて 0。書けなければ access violation @test(sake::guests menu::the_default_host_matches_windows)
pub(crate) fn placed(ctx: &mut Ctx<'_, '_, User>, placing: Placing) -> Result<Reply, End> {
    let width = extent(placing.rect).width;
    let (insets, items, height) = rect::bar_layout(ctx, placing.hwnd, width)?;
    ctx.dll_mut().bars.lay(placing.hwnd, items.into_boxed_slice());
    let bar = insets.with_bar(height);
    crate::frame::write_rect(ctx, placing.at, placing.lparam, bar.client(placing.rect), 0)
}
