//! テンプレートの項目の子を作る。システムのクラスの子はその場で作り、ゲストの登録したクラスの子は手続きを呼びながら作る。

mod system;

use sake::end::End;
use sake::guest::Va;
use sake::text::Wide;
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::kernel32::codepage::ansi;
use sake::win::{Reply, state};
use sake_save::Save;
use sake_user32_core::dialog::sunken_border;
use sake_user32_core::template::{ItemClass, Name, Styles};
use crate::inherited::listview::CLASS_KEY as LIST_VIEW;
use kome::ThreadId;
use self::system::Item;
use super::super::control::{self};
use super::super::seq::Done;
use super::super::{Encoding, Family, Hwnd};
use crate::api::SYSTEM_CLASSES;
use crate::class::class_key;
use sake_user32_core::dialog::layout::WS_EX_NOPARENTNOTIFY;
use super::{DialogStep, modal, modal_mut, step};
use crate::cases::User32Case;
use crate::then::UserThen;
use crate::User;

const API: &str = "DialogBoxParamA";
/// WM_GETDLGCODE。
const WM_GETDLGCODE: u32 = 0x0087;
/// DLGC_DEFPUSHBUTTON。
const DLGC_DEFPUSHBUTTON: u32 = 0x0010;

/// 作っている途中の、ゲストのクラスの子。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Building {
    /// 次に作る項目の番号。
    pub next: u32,
    /// 作っている子。
    pub child: Hwnd,
    /// CREATESTRUCT の指すクラスの名前と題名を置いたヒープのブロック。
    pub blocks: (u32, u32),
}

/// 項目 `from` から子を作り、全て作れば WM_INITDIALOG へ進む。
///
/// # 契約
/// - 拒む: [`create`] と [`super::init`] の拒むもの
/// - 後: ゲストのクラスの子を作り始めれば手続きを呼ぶ答え、そうでなければ WM_INITDIALOG を送る答え @test(sake::guests dlgownclass::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 子を作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn fill(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, from: u32) -> Result<Reply, End> {
    match create(ctx, hwnd, from)? {
        Some(reply) => Ok(reply),
        None => super::init(ctx, hwnd),
    }
}

/// WM_GETDLGCODE の答え `code` を受けて、作り終えた子の次の項目から作る。
///
/// # 契約
/// - 拒む: 既定の押しボタンがもうあるのに子も既定の押しボタンと答えれば `UnmeasuredDialogStyle`。作っている子が無ければ内部の不変条件の違反。[`fill`] の拒むもの
/// - 後: DLGC_DEFPUSHBUTTON の子は既定の押しボタンの番号にして、[`fill`] と同じ @test(sake::guests dlgownclass::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`fill`] の失敗
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn resumed(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, code: u32) -> Result<Reply, End> {
    let building = match ctx.dll_mut().dialogs.get_mut(&hwnd) {
        Some((_, building)) => building.take(),
        None => None,
    };
    let Building { next, child, .. } = building.ok_or(state("作っている子が無い"))?;
    if code & DLGC_DEFPUSHBUTTON != 0 {
        let Some(Family::Child { id, .. }) = ctx.dll().window(child.0).map(|window| window.family) else {
            return Err(state("作った子が無い"));
        };
        let modal = modal_mut(ctx.dll_mut(), hwnd)?;
        if modal.def_chosen {
            return Err(unsupported(API, User32Case::UnmeasuredDialogStyle));
        }
        (modal.def_id, modal.def_chosen) = (id, true);
    }
    fill(ctx, hwnd, next)
}

/// 作り終えた子へ WM_GETDLGCODE (0、0) で既定の押しボタンかを問う。
///
/// # 契約
/// - 拒む: 作っている子が無ければ内部の不変条件の違反
/// - 後: 子への WM_GETDLGCODE を送る答え。戻れば [`resumed`] @test(sake::guests dlgownclass::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd) -> Result<Reply, End>)]
pub(super) fn ask_code(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    let Building { child, .. } = ctx.dll().dialogs.get(&hwnd).and_then(|(_, building)| *building).ok_or(state("作っている子が無い"))?;
    crate::api::send(ctx, child, WM_GETDLGCODE, Arg::Value(0), Arg::Value(0), UserThen::Dialog { hwnd, step: DialogStep::ItemCode }.then())
}

/// 項目 `from` から子を作る。ゲストのクラスの子を作り始めたら、その手続きを呼ぶ答えを返す。
///
/// # 契約
/// - 拒む: 追加のバイトのある項目、アイコンの Static でない番号の文字の項目、[`system::child`] と [`guest_child`] の拒むものなら `End`
/// - 後: 項目の順に子を作る。全て作れば `None`、ゲストのクラスの子を作り始めれば、作り終えた後に [`built`] へ戻る答え @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dlgownclass::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の子を作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Option<Reply>, End>)]
fn create(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, from: u32) -> Result<Option<Reply>, End> {
    let template = ctx.dll().dialogs.get(&hwnd).ok_or(state("ダイアログのテンプレートが無い"))?.0.clone();
    let mut next = from;
    for item in template.items.iter().skip(sake::guest::host_len(from)) {
        next = next.wrapping_add(1);
        if !item.data.is_empty() {
            return Err(unsupported(API, User32Case::ControlCreationData));
        }
        let (text, resource) = match &item.text {
            Name::Text(units) => (units.clone(), None),
            Name::Id(id) => (Vec::new(), Some(*id)),
        };
        let item = Item { id: item.id, class: &item.class, style: item.style, ex_style: item.ex_style, at: (item.units.x, item.units.y), extent: (item.units.cx, item.units.cy), resource };
        match class_made(ctx, hwnd, &item)? {
            Some(_) if resource.is_some() => return Err(unsupported(API, User32Case::ControlTextResourceId)),
            Some((name, styles)) => return guest_child(ctx, hwnd, &Item { style: styles.style, ex_style: styles.ex_style, ..item }, (name, text), next).map(Some),
            None => system::child(ctx, hwnd, &item, Wide::new(text))?,
        }
    }
    Ok(None)
}

/// 項目を CreateWindowEx と同じに作るクラス (ゲストの登録したクラスと SysListView32) なら、その名前の UTF-16 と作る様式。
///
/// # 契約
/// - 拒む: ダイアログが無ければ内部の不変条件の違反
/// - 後: SysListView32 はその名前と枠を置き替えた様式、システムのクラスの名前でなくダイアログのモジュールに登録してある名前ならその名前と項目の様式 @test(sake::guests dlgownclass::the_default_host_matches_windows) @test(sake::guests dlglist::the_default_host_matches_windows)
fn class_made(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, item: &Item<'_>) -> Result<Option<(Vec<u16>, Styles)>, End> {
    let ItemClass::Named(units) = item.class else {
        return Ok(None);
    };
    let instance = ctx.dll().window(hwnd.0).ok_or(state("ダイアログが無い"))?.instance;
    let Some(narrow) = ansi(units, ctx.core().code_page) else {
        return Ok(None);
    };
    let key = class_key(narrow);
    let styles = Styles { style: item.style, ex_style: item.ex_style };
    if key == LIST_VIEW {
        return Ok(Some((units.clone(), sunken_border(styles))));
    }
    let guest = !SYSTEM_CLASSES.contains(&key.as_slice()) && ctx.dll().find_class(&key, instance).is_some();
    Ok(guest.then(|| (units.clone(), styles)))
}

/// 文字列 `units` を、`wide` なら UTF-16、そうでなければ ANSI の終わりの 0 付きでプロセスのヒープに置く。
///
/// # 契約
/// - 拒む: ANSI にできない文字か、取れないヒープなら `End`
/// - 後: 置いたブロックの番地 @test(sake::guests dlgownclass::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ブロックを取った後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, &[u16], bool) -> Result<u32, End>)]
fn placed_text(ctx: &mut Ctx<'_, '_, User>, units: &[u16], wide: bool) -> Result<u32, End> {
    let mut bytes = if wide {
        units.iter().flat_map(|unit| unit.to_le_bytes()).collect()
    } else {
        ansi(units, ctx.core().code_page).ok_or(unsupported(API, User32Case::DialogTextNotAnsi))?
    };
    bytes.extend_from_slice(if wide { &[0, 0] } else { &[0] });
    let size = u32::try_from(bytes.len()).map_err(|_| state("項目の文字列が長すぎる"))?;
    let block = ctx.heap_alloc(size)?.ok_or(state("項目の文字列を置くヒープが取れない"))?;
    if ctx.write_or_raise(Va::new(block), &bytes)?.is_err() {
        return Err(state("項目の文字列を置いたヒープに書けない"));
    }
    Ok(block)
}

/// ゲストのクラスの子を作り始める。
///
/// # 契約
/// - 拒む: 子を作れないクラス ([`super::super::child::create`] の拒むもの) なら `End`
/// - 後: CreateWindowEx と同じく手続きへ作成のメッセージを送る答え。作り終えると [`built`] へ戻る @test(sake::guests dlgownclass::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 文字列を置いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, &Item, (Vec<u16>, Vec<u16>), u32) -> Result<Reply, End>)]
fn guest_child(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, item: &Item<'_>, (class, text): (Vec<u16>, Vec<u16>), next: u32) -> Result<Reply, End> {
    let dialog = ctx.dll().window(hwnd.0).ok_or(state("ダイアログが無い"))?;
    let (instance, before) = (dialog.instance, dialog.children.len());
    let modal = modal(ctx.dll(), hwnd).ok_or(state("ダイアログの状態が無い"))?;
    let (units, wide) = (modal.units, modal.wide);
    let [x, y, cx, cy] = item.pixels(units);
    let blocks = (placed_text(ctx, &class, wide)?, placed_text(ctx, &text, wide)?);
    let style = item.style | super::super::family::WS_CHILD;
    let ex_style = item.ex_style | WS_EX_NOPARENTNOTIFY;
    let args = [ex_style, blocks.0, blocks.1, style, x.cast_unsigned(), y.cast_unsigned(), cx.cast_unsigned(), cy.cast_unsigned(), hwnd.0, item.id, instance, 0];
    let encoding = if wide { Encoding::Wide } else { Encoding::Ansi };
    // SysListView32 は CreateWindowEx と同じ作り方 (知らせの形式の問いを含む)。
    let reply = if ansi(&class, ctx.core().code_page).is_some_and(|name| class_key(name) == LIST_VIEW) {
        crate::inherited::listview::create_window(ctx, encoding, args)?
    } else {
        super::super::child::create(ctx, encoding, args)?
    };
    let dialog = ctx.dll().window(hwnd.0).ok_or(state("ダイアログが無い"))?;
    if dialog.children.len() <= before {
        return Err(unsupported(API, User32Case::CreateRefused));
    }
    let child = *dialog.children.last().ok_or(state("作り始めた子が無い"))?;
    ctx.dll_mut().dialogs.get_mut(&hwnd).ok_or(state("ダイアログのテンプレートが無い"))?.1 = Some(Building { next, child, blocks });
    Ok(reply)
}

/// ダイアログ `parent` が項目の子 `child` を作っている途中か。
#[must_use]
#[flux_rs::spec(fn(&User, Hwnd, Hwnd) -> bool)]
fn making(user: &User, parent: Hwnd, child: Hwnd) -> bool {
    matches!(user.dialogs.get(&parent), Some((_, Some(building))) if building.child == child)
}

/// 作り終えた子 `child` の親 `parent` へ戻る続き。
///
/// # 契約
/// - 後: ダイアログが `child` を作っている途中なら [`Done::DialogItem`]、そうでなければ子のハンドルを返す @test(sake::guests dlgownclass::the_default_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(&User, Hwnd, Hwnd) -> Done)]
pub(crate) fn done(user: &User, parent: Hwnd, child: Hwnd) -> Done {
    if making(user, parent, child) { Done::DialogItem(parent) } else { Done::Value(child.0) }
}

/// WM_NCCREATE か WM_CREATE で拒まれた子 `child` を壊してよいか確かめる。
///
/// # 契約
/// - 拒む: 子の一覧に載る窓と、ダイアログの作っている子なら `CreateRefused`。窓が無ければ内部の不変条件の違反
/// - 後: 他の子なら何もしない @test(sake::guests childwin::the_default_host_matches_windows)
pub(crate) fn refusable(user: &User, child: Hwnd) -> Result<(), End> {
    let family = user.windows.get(&child).ok_or(state("作成の途中のウィンドウが無い"))?.family;
    let item = matches!(family, Family::Child { parent, .. } if making(user, parent, child));
    if item || super::super::family::listed(family) {
        return Err(unsupported("CreateWindowExA", User32Case::CreateRefused));
    }
    Ok(())
}

/// ゲストのクラスの子を作り終えた後: 置いた文字列を返し、テンプレートの書体があれば子へ WM_SETFONT を送る。
///
/// # 契約
/// - 拒む: 作っている子が無ければ内部の不変条件の違反
/// - 後: WM_SETFONT (ダイアログの書体、描き直さない) を送る答え。戻れば [`ask_code`]。書体が無ければすぐ [`ask_code`] @test(sake::guests dlgownclass::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 文字列を返した後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Hwnd) -> Result<Reply, End>)]
pub(crate) fn built(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Reply, End> {
    let font = modal(ctx.dll(), hwnd).ok_or(state("ダイアログの状態が無い"))?.font;
    let Building { child, blocks, .. } = ctx.dll().dialogs.get(&hwnd).and_then(|(_, building)| *building).ok_or(state("作っている子が無い"))?;
    ctx.heap_return(blocks.0, "ダイアログの項目のクラスの名前")?;
    ctx.heap_return(blocks.1, "ダイアログの項目の題名")?;
    if font == 0 {
        return step(ctx, thread, hwnd, DialogStep::ItemFont, 0);
    }
    crate::api::send(ctx, child, control::WM_SETFONT, Arg::Value(font), Arg::Value(0), UserThen::Dialog { hwnd, step: DialogStep::ItemFont }.then())
}
