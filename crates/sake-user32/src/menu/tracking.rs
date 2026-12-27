//! 開いたメニューの追跡 (TrackPopupMenu)。決まりは [`sake_user32_core::track`]、ここは持ち主の窓への知らせ、ポップアップの
//! ウィンドウ (#32768)、追跡の中のメッセージの輪をつなぐ。
//!
//! Windows 実機 (guest/menupopup.golden):
//! - 追跡の間は持ち主がマウスを捕まえ、キーの入力は持ち主のものになって、輪が取り出して追跡に渡す (手続きには届かない)。
//! - 輪は取り出すものが無くなるたびに、持ち主へ WM_ENTERIDLE (MSGF_MENU、一番深いポップアップのウィンドウ) を送って待つ。
//! - 他のメッセージは宛先の手続きへ送る。
//!
//! ポップアップの絵はまだ Windows と同じ画素で描けないので、[`PopupMenus::Undrawn`] の実行でだけ開く。

use crate::seq::Words;
use sake_user32_core::insets::placed;
use std::collections::VecDeque;

use kome::ThreadId;
use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_user32_core::popup::{self, Across, Anchor, Down, Gutter, Layout, Row, mnemonic};
use sake_user32_core::track::{self, Chosen, Effect, Event, Finished, Key, MenuId, Menus, Opened, Pick, Root, Slot, Spot, Start, Track, Tracked};

use sake::end::End;
use sake::run::PopupMenus;
use sake::win::Reply;
use sake::win::api::{Api, unsupported};
use sake::guest::Va;
use sake::win::args::{Coord, Extent, Flags, Hmenu};
use sake::win::ctx::Ctx;
use sake::win::state;

use super::font::MenuFont;
use super::item::{Item, MFS_CHECKED, MFS_DEFAULT, MFT_SEPARATOR};
use crate::cases::User32Case;
use crate::control::SystemClass;
use crate::dialog::modal::WM_ENTERIDLE;
use crate::dialog::{Shape, insert};
use crate::msg::Dispatcher;
use crate::retrieve::{How, Out, Retrieve, retrieve_with};
use crate::seq::{self, Done, Send, Step};
use crate::{Family, Filter, Hwnd, Message, Role, Target, TickCount, User, WM_QUIT};

/// メニューの行の追跡を始める呼び出し。
const BAR_API: &str = "DefWindowProcA";
/// WS_SYSMENU。
const WS_SYSMENU: u32 = 0x0008_0000;
/// WM_LBUTTONDBLCLK。
const WM_LBUTTONDBLCLK: u32 = 0x0203;

pub static APIS: [Api; 1] = [row!(User32, "TrackPopupMenu", track_popup_menu)];

const API: &str = "TrackPopupMenu";

/// MSGF_MENU。
const MSGF_MENU: u32 = 2;
const WM_KEYDOWN: u32 = 0x0100;
const WM_KEYUP: u32 = 0x0101;
const WM_CHAR: u32 = 0x0102;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WM_SYSKEYUP: u32 = 0x0105;
const WM_SYSCHAR: u32 = 0x0106;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
/// 右と中のボタン、ホイールのメッセージ。
const OTHER_BUTTONS: core::ops::RangeInclusive<u32> = 0x0204..=0x020E;
const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;

/// ポップアップのウィンドウの様式と拡張の様式 (guest/menudraw.golden)。
const STYLE: u32 = 0x9480_0000;
const EX_STYLE: u32 = 0x189;
/// クライアントの、ウィンドウの内側の幅。
const EDGE: i32 = 3;

/// 追跡が終わったか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Finishing {
    /// 続いている。
    #[save(1)]
    Open,
    /// 終わった。実行する項目があれば持つ。
    #[save(2)]
    Done(#[save(1)] Option<Chosen>),
}

/// 開いたポップアップ一つ。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct Popup {
    /// ウィンドウ。
    #[save(1)]
    pub(crate) hwnd: Hwnd,
    /// メニュー。
    #[save(2)]
    pub(crate) menu: MenuId,
    /// 見せたときの項目の長方形 (ウィンドウの左上から、位置の順)。
    #[save(3)]
    pub(crate) rows: Vec<crate::Rect>,
}

impl Tracking {
    /// 開いたポップアップ (浅い方から)。
    pub(crate) fn popups(&self) -> &[Popup] {
        &self.popups
    }
}

/// 一つのスレッドの追跡。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct Tracking {
    /// メッセージを受けるウィンドウ。
    #[save(1)]
    owner: Hwnd,
    #[save(2)]
    track: Track,
    /// TPM_RETURNCMD があるか。
    #[save(3)]
    returning: bool,
    /// TrackPopupMenu の指した点と揃え方の旗。
    #[save(4)]
    at: (i32, i32),
    #[save(5)]
    flags: u32,
    /// 開いたポップアップ (浅い方から)。
    #[save(6)]
    popups: Vec<Popup>,
    /// これからすること。
    #[save(7)]
    queue: VecDeque<Effect>,
    /// 終わったなら、実行する項目。
    #[save(8)]
    finished: Finishing,
    /// 前にメッセージを取り出してから WM_ENTERIDLE を送ったか。
    #[save(9)]
    idled: bool,
    /// メニューの行からの追跡 (`returning`・`at`・`flags` は使わない)。
    #[save(10, absent = false)]
    bar: bool,
}

/// 追跡を始めた形。
#[derive(Clone, Copy)]
enum Opening {
    /// メニューの行。
    Bar,
    /// TrackPopupMenu。指した点と揃え方の旗と、TPM_RETURNCMD があるか。
    Popup { returning: bool, at: (i32, i32), flags: u32 },
}

impl Tracking {
    const fn opening(&self) -> Opening {
        if self.bar { Opening::Bar } else { Opening::Popup { returning: self.returning, at: self.at, flags: self.flags } }
    }
}

/// user32 のメニューを追跡の決まりが読む形。
struct Source<'a>(&'a super::Menus);

impl Menus for Source<'_> {
    fn items(&self, menu: MenuId) -> Vec<track::Item> {
        let Some(menu) = self.0.get(menu.0) else { return Vec::new() };
        menu.items.iter().map(tracked_item).collect()
    }
}

fn tracked_item(item: &Item) -> track::Item {
    let pick = match item.sub {
        _ if item.kind.has(MFT_SEPARATOR) => Pick::Separator,
        Some(sub) => Pick::Popup(MenuId(sub)),
        None => Pick::Command(item.id),
    };
    track::Item { pick, state: popup::select_state(item.state.bits()), mnemonic: item.text.as_deref().and_then(mnemonic) }
}

/// メニュー `menu` のポップアップの並び。
///
/// # 契約
/// - 拒む: メニューでないハンドル、大きさを測っていない項目 (絵・持ち主が描くもの・改段・丸の印・印・既定の項目)、幅を測っていない文字
pub(crate) fn popup_layout(user: &User, pages: sake::run::CodePage, menu: MenuId) -> Result<Layout, End> {
    let items = &user.menus.get(menu.0).ok_or(state("追跡するメニューが無い"))?.items;
    let font = MenuFont::of(pages);
    let mut rows = Vec::with_capacity(items.len());
    for item in items {
        if item.kind.has(MFT_SEPARATOR) {
            rows.push(Row::Separator);
            continue;
        }
        if item.kind.bits() != 0 || item.state.has(MFS_CHECKED | MFS_DEFAULT) || item.bitmap != 0 || item.picture {
            return Err(unsupported(API, User32Case::UnmeasuredPopupItem));
        }
        let text = item.text.as_deref().ok_or(unsupported(API, User32Case::UnmeasuredPopupItem))?;
        let mut parts = text.split(|unit| *unit == u16::from(b'\t'));
        let name = font.text_width(parts.next().absent(Absent::Empty, &[]))?;
        let accelerator = match parts.next() {
            Some(accelerator) => Some(font.text_width(accelerator)?),
            None => None,
        };
        rows.push(Row::Entry { name, accelerator });
    }
    popup::layout(&rows, Gutter::Plain).ok_or(state("ポップアップの大きさが座標に収まらない"))
}

impl User {
    /// スレッド `thread` がメニューを追跡しているか。
    pub(crate) fn tracks_menu(&self, thread: ThreadId) -> bool {
        self.tracking.contains_key(&thread)
    }

    /// メニューの絵を描かずに開く実行か。
    pub(crate) fn draws_no_menus(&self) -> bool {
        self.popup_menus == PopupMenus::Undrawn
    }

    /// メニュー `menu` を見せているポップアップ。
    pub(crate) fn popup_showing(&self, menu: u32) -> Option<&Popup> {
        self.tracking.values().flat_map(Tracking::popups).find(|popup| popup.menu == MenuId(menu))
    }

    /// ポップアップのウィンドウ `hwnd` で選んでいる項目の位置 (区切りも数える)。
    pub(crate) fn popup_selected(&self, hwnd: Hwnd) -> Option<u32> {
        for tracking in self.tracking.values() {
            let Some(popup) = tracking.popups.iter().find(|popup| popup.hwnd == hwnd) else { continue };
            return tracking.track.levels().find(|(menu, _)| *menu == popup.menu).and_then(|(_, selected)| selected);
        }
        None
    }

    /// ウィンドウ `hwnd` が開いたポップアップなら、その中身。
    pub(crate) fn popup_menu(&self, hwnd: Hwnd) -> Option<&Popup> {
        self.tracking.values().flat_map(Tracking::popups).find(|popup| popup.hwnd == hwnd)
    }
}

fn tracking(user: &User, thread: ThreadId) -> Result<&Tracking, End> {
    user.tracking.get(&thread).ok_or(state("メニューの追跡が無い"))
}

fn tracking_mut(user: &mut User, thread: ThreadId) -> Result<&mut Tracking, End> {
    user.tracking.get_mut(&thread).ok_or(state("メニューの追跡が無い"))
}

/// ウィンドウの左上 (画面の座標)。
fn origin(user: &User, hwnd: Hwnd) -> Result<Point<i32>, End> {
    let window = user.window(hwnd.0).ok_or(state("メニューのウィンドウが無い"))?;
    Ok(Point { x: window.window.left, y: window.window.top })
}

fn track_popup_menu(ctx: &mut Ctx<'_, '_, User>, (Hmenu(menu), Flags(flags), Coord(x), Coord(y), Extent(reserved), hwnd, rect): (Hmenu, Flags, Coord, Coord, Extent, Hwnd, Va)) -> Result<Reply, End> {
    let thread = ctx.thread();
    let user = ctx.dll();
    if user.popup_menus == PopupMenus::Unsupported {
        return Err(unsupported(API, User32Case::UndrawnPopupMenu));
    }
    let Some(request) = popup::request(flags, Point { x, y }).filter(|_| reserved == 0 && rect.get() == 0) else {
        return Err(unsupported(API, User32Case::PopupMenuArgument));
    };
    if user.menus.get(menu).is_none() {
        return Err(unsupported(API, User32Case::PopupMenuArgument));
    }
    let window = user.window(hwnd.0).ok_or(unsupported(API, User32Case::PopupMenuArgument))?;
    if window.thread != thread || user.tracking.contains_key(&thread) || user.desktop.capture.is_some() || user.desktop.activation.foreground() != Some(hwnd) {
        return Err(unsupported(API, User32Case::PopupMenuOwner));
    }
    let root = Root::Popup { menu: MenuId(menu), notify: request.notify };
    let (track, effects) = Track::begin(root, Start::Popup, &Source(&user.menus));
    let tracking = Tracking { owner: hwnd, track, returning: request.returning, at: (x, y), flags, popups: Vec::new(), queue: effects.into(), finished: Finishing::Open, idled: false, bar: false };
    let user = ctx.dll_mut();
    user.tracking.insert(thread, tracking);
    user.desktop.capture = Some(hwnd);
    advance(ctx, thread)
}

/// メニューの行の項目の長方形 (画面の座標、位置の順)。
fn bar_items(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Vec<(Slot, crate::Rect)>, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("メニューの行のウィンドウが無い"))?.window;
    let at = Point { x: window.left, y: window.top };
    let width = sake_num::Clamped::clamped(window.size().0);
    let (_, rows, _) = super::rect::bar_layout(ctx, hwnd, width)?;
    let mut items = Vec::with_capacity(rows.len());
    for (position, row) in (0u32..).zip(rows) {
        items.push((Slot::Item(position), popup::on_screen(at, row)));
    }
    Ok(items)
}

/// メニューの行の追跡の始め方。
#[derive(Clone, Copy, Debug)]
pub(crate) enum BarStart {
    /// 画面の点の項目をマウスで押した (SC_MOUSEMENU)。
    Click(Point<i32>),
    /// Alt を離した (SC_KEYMENU)。
    Alt,
}

/// メニューの行の追跡を始める (WM_SYSCOMMAND の SC_MOUSEMENU と SC_KEYMENU。guest/menubar.golden)。
///
/// # 契約
/// - 拒む: 絵を描けない実行、前面でないか捕まえられたマウスのある持ち主、二重の追跡、行の無いウィンドウ、項目でない点
/// - 後: 持ち主がマウスを捕まえ、WM_ENTERMENULOOP からの列を始める
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
pub(crate) fn bar_track(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, from: BarStart) -> Result<Reply, End> {
    let thread = ctx.thread();
    let user = ctx.dll();
    if user.popup_menus == PopupMenus::Unsupported {
        return Err(unsupported(BAR_API, User32Case::UndrawnPopupMenu));
    }
    let window = user.window(hwnd.0).ok_or(state("メニューの行のウィンドウが無い"))?;
    if window.thread != thread || user.tracking.contains_key(&thread) || user.desktop.capture.is_some() || user.desktop.activation.foreground() != Some(hwnd) {
        return Err(unsupported(BAR_API, User32Case::PopupMenuOwner));
    }
    let bar = MenuId(window.menu.as_ref().ok_or(unsupported(BAR_API, User32Case::KeyMenuWithoutBar))?.handle);
    let captioned = window.style & WS_SYSMENU != 0;
    let system = if captioned { Some(MenuId(super::system::system_bar(ctx, BAR_API, hwnd)?)) } else { None };
    let (start, at) = match from {
        BarStart::Click(at) => {
            let slot = bar_items(ctx, hwnd)?.into_iter().find(|(_, rect)| rect.contains(at)).map(|(slot, _)| slot).ok_or(unsupported(BAR_API, User32Case::MenuBarOutsideItem))?;
            (Start::Click(slot), (at.x, at.y))
        }
        BarStart::Alt => (Start::Alt, (0, 0)),
    };
    let user = ctx.dll_mut();
    let (track, effects) = Track::begin(Root::Bar { bar, system }, start, &Source(&user.menus));
    let tracking = Tracking { owner: hwnd, track, returning: false, at, flags: 0, popups: Vec::new(), queue: effects.into(), finished: Finishing::Open, idled: false, bar: true };
    user.tracking.insert(thread, tracking);
    user.desktop.capture = Some(hwnd);
    advance(ctx, thread)
}

/// 追跡のすることを順に行い、尽きれば次のメッセージを取り出すか、終わる。
///
/// # 契約
/// - 拒む: 測っていない操作と置き方、持ち主が壊された追跡
/// - 後: 送るメッセージがあれば送って戻りを待ち ([`Done::Menu`])、尽きれば取り出し直すか TrackPopupMenu の戻り値
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
pub(crate) fn advance(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Result<Reply, End> {
    loop {
        let entry = tracking_mut(ctx.dll_mut(), thread)?;
        let owner = entry.owner;
        let Some(effect) = entry.queue.pop_front() else { break };
        if ctx.dll().window(owner.0).is_none() {
            return Err(unsupported(API, User32Case::PopupMenuOwner));
        }
        match effect {
            Effect::Show(menu) => show(ctx, thread, menu)?,
            Effect::Hide(_) => hide(ctx, thread)?,
            Effect::SelectFirst => feed(ctx, thread, Event::SelectFirst)?,
            Effect::Finish(chosen) => tracking_mut(ctx.dll_mut(), thread)?.finished = Finishing::Done(chosen),
            Effect::Replay => return Err(unsupported(API, User32Case::PopupMenuClickOutside)),
            Effect::EnterLoop { .. }
            | Effect::ExitLoop { .. }
            | Effect::ReleaseCapture
            | Effect::InitMenu(_)
            | Effect::InitPopup { .. }
            | Effect::Uninit { .. }
            | Effect::Select { .. }
            | Effect::MenuChar { .. } => {
                if effect == Effect::ReleaseCapture {
                    ctx.dll_mut().desktop.capture = None;
                }
                let told = effect.told().ok_or(state("知らせるメッセージが無い"))?;
                let mut send = Send::values(owner, Words { message: told.message, wparam: told.wparam, lparam: told.lparam });
                if matches!(effect, Effect::MenuChar { .. }) {
                    // WM_MENUCHAR の 0 (MNC_IGNORE) でない答えは測っていない。
                    send.check = seq::Check::Equals(0);
                }
                return seq::run(ctx, thread, vec![Step::Send(send)], Done::Menu);
            }
        }
    }
    let entry = tracking(ctx.dll(), thread)?;
    let Finishing::Done(chosen) = entry.finished else {
        return retrieve_with(ctx, thread, Retrieve::new(Out::Menu, Filter { target: Target::Any, range: None }, How::Get));
    };
    let (owner, opening) = (entry.owner, entry.opening());
    ctx.dll_mut().tracking.remove(&thread);
    let tracked = match opening {
        Opening::Bar => Tracked::Bar,
        Opening::Popup { returning: true, .. } => Tracked::PopupReturning,
        Opening::Popup { returning: false, .. } => Tracked::Popup,
    };
    let Finished { result, post } = track::finished(tracked, chosen);
    if let Some(told) = post {
        let message = Message { hwnd: owner.0, message: told.message, wparam: told.wparam, lparam: told.lparam, time: TickCount::at(ctx.now()), pt: ctx.dll().desktop.cursor };
        let (user, _, env) = ctx.parts();
        crate::msg::post(user, env, thread, message)?;
    }
    // メニューの行の追跡は SC_MOUSEMENU の DefWindowProc の 0 を返す。
    Ok(Reply::Return(result.absent(Absent::Unset, 0)))
}

/// 追跡に `event` を与え、することを先に行う列の頭へ足す。
fn feed(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, event: Event) -> Result<(), End> {
    let user = ctx.dll_mut();
    let entry = user.tracking.get_mut(&thread).ok_or(state("メニューの追跡が無い"))?;
    let effects = match entry.track.step(event, &Source(&user.menus)) {
        Ok(effects) => effects,
        Err(unmeasured) => return Err(unsupported(API, User32Case::unmeasured_menu(unmeasured))),
    };
    if entry.track.bar_slot() == Some(Slot::System) {
        return Err(unsupported(BAR_API, User32Case::SystemMenuTracking));
    }
    for effect in effects.into_iter().rev() {
        entry.queue.push_front(effect);
    }
    // マウスで指したサブメニューは、時間が過ぎると開く。その時間の扱いは測っていない。
    let points_at_submenu = matches!(event, Event::Move(Spot::Entry { .. }))
        && entry.track.levels().last().is_some_and(|(menu, selected)| {
            let item = selected.and_then(|position| user.menus.item(menu.0, sake::guest::host_len(position)));
            item.is_some_and(|item| item.sub.is_some())
        });
    if points_at_submenu {
        return Err(unsupported(API, User32Case::PopupMenuHoverSubmenu));
    }
    Ok(())
}

/// メニュー `menu` のポップアップのウィンドウを作る。初めは指した点に、サブメニューは親の項目の横に置く。
fn show(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, menu: MenuId) -> Result<(), End> {
    let pages = ctx.core().code_page;
    let screen = {
        let (width, height) = ctx.dll().desktop.screen().size();
        Size { width, height }
    };
    let layout = popup_layout(ctx.dll(), pages, menu)?;
    let entry = tracking(ctx.dll(), thread)?;
    let anchor = match entry.popups.last() {
        None => match entry.opening() {
            Opening::Popup { at, flags, .. } => popup::request(flags, Point { x: at.0, y: at.1 }).ok_or(state("追跡の旗が扱えない"))?.anchor,
            // 行の項目の下に左をそろえて開く (guest/menubar.golden)。
            Opening::Bar => {
                let selected = entry.track.bar_slot().ok_or(state("行で選んでいる項目が無い"))?;
                let (_, item) = bar_items(ctx, entry.owner)?.into_iter().find(|(slot, _)| *slot == selected).ok_or(state("行の項目が無い"))?;
                Anchor { at: Layout::below(item), across: Across::Left, down: Down::Top }
            }
        },
        Some(&Popup { hwnd: parent, menu: above, ref rows }) => {
            let selected = entry.track.levels().find(|(of, _)| *of == above).and_then(|(_, selected)| selected).ok_or(state("親のメニューで選んでいる項目が無い"))?;
            let row = rows.get(sake::guest::host_len(selected)).ok_or(state("親のメニューの項目が無い"))?;
            let at = origin(ctx.dll(), parent)?;
            Anchor { at: Layout::beside(popup::on_screen(at, *row)), across: Across::Left, down: Down::Top }
        }
    };
    let at = match popup::place(anchor, layout.size, screen) {
        Ok(at) => at,
        Err(popup::OffScreen) => return Err(unsupported(API, User32Case::PopupMenuOffScreen)),
    };
    let window = placed(at, layout.size);
    let shape = Shape {
        class: SystemClass::PopupMenu,
        style: STYLE,
        ex_style: EX_STYLE,
        window,
        client: crate::dialog::inset(window, EDGE),
        text: sake::text::Wide::default(),
        family: Family::Top,
        role: Role::Screen,
    };
    let hwnd = insert(ctx, 0, shape)?;
    // 見えるウィンドウにする。絵は描かないので、更新の領域は作らない。
    let (user, surfaces, _) = crate::needs::surfaces(ctx);
    crate::input::show::reveal_unpainted(user, surfaces, hwnd)?;
    let rows = layout.rows;
    tracking_mut(ctx.dll_mut(), thread)?.popups.push(Popup { hwnd, menu, rows });
    Ok(())
}

/// 一番深いポップアップのウィンドウを消す。クラスは CS_SAVEBITS で、下のウィンドウは描き直さない。
fn hide(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Result<(), End> {
    let Popup { hwnd, .. } = tracking_mut(ctx.dll_mut(), thread)?.popups.pop().ok_or(state("消すポップアップが無い"))?;
    let (user, surfaces, _) = crate::needs::surfaces(ctx);
    user.forget(surfaces, hwnd).ok_or(state("ポップアップのウィンドウが無い"))?;
    Ok(())
}

/// 追跡の輪がメッセージを取り出せなくなった: 前のメッセージからまだなら、持ち主へ WM_ENTERIDLE を送る段。
pub(crate) fn idle(user: &mut User, thread: ThreadId) -> Option<Step> {
    let entry = user.tracking.get_mut(&thread)?;
    if entry.idled {
        return None;
    }
    entry.idled = true;
    // 行だけを選んでいるときの lParam は 0 (guest/menubar.golden)。
    let menu_window = entry.popups.last().map(|popup| popup.hwnd.0).absent(Absent::Empty, 0);
    Some(Step::Send(Send::values(entry.owner, Words { message: WM_ENTERIDLE, wparam: MSGF_MENU, lparam: menu_window })))
}

/// 取り出したメッセージ `message` を追跡の輪として扱う。
///
/// # 契約
/// - 拒む: WM_QUIT と左の他のボタン、測っていない操作
/// - 後: キーとマウスは追跡に渡し、他は宛先の手続きへ送る。どちらも [`advance`] へ続く
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
pub(crate) fn deliver(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, message: Message) -> Result<Reply, End> {
    tracking_mut(ctx.dll_mut(), thread)?.idled = false;
    let event = match message.message {
        WM_QUIT => return Err(unsupported(API, User32Case::PopupMenuQuit)),
        WM_KEYDOWN => {
            let key = match message.wparam {
                VK_RETURN => Some(Key::Enter),
                VK_ESCAPE => Some(Key::Escape),
                VK_LEFT => Some(Key::Left),
                VK_UP => Some(Key::Up),
                VK_RIGHT => Some(Key::Right),
                VK_DOWN => Some(Key::Down),
                _ => None,
            };
            if key.is_none() {
                crate::input::api::translate(ctx, message)?;
            }
            key.map(Event::Key)
        }
        // 二度目の押しは何もしない: 開いたメニューは開いたまま (guest/menubar.golden の bar.reclick)。
        WM_KEYUP | WM_LBUTTONDBLCLK => None,
        WM_CHAR => Some(Event::Char(sake_num::Clamped::clamped(message.wparam))),
        WM_MOUSEMOVE => Some(Event::Move(pointed(ctx, thread, message)?)),
        WM_LBUTTONDOWN => Some(Event::Press(pointed(ctx, thread, message)?)),
        WM_LBUTTONUP => Some(Event::Release(pointed(ctx, thread, message)?)),
        WM_SYSKEYDOWN | WM_SYSKEYUP | WM_SYSCHAR => return Err(unsupported(API, User32Case::PopupMenuAltKey)),
        other if OTHER_BUTTONS.contains(&other) => return Err(unsupported(API, User32Case::PopupMenuOtherButton)),
        _ => {
            return match crate::msg::dispatch(ctx, message, Dispatcher::Menu)? {
                Reply::Return(_) => advance(ctx, thread),
                reply @ (Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_) | Reply::Fiber(_)) => Ok(reply),
            };
        }
    };
    if let Some(event) = event {
        feed(ctx, thread, event)?;
    }
    advance(ctx, thread)
}

/// メッセージの位置の指す所。
fn pointed(ctx: &Ctx<'_, '_, User>, thread: ThreadId, message: Message) -> Result<Spot, End> {
    let entry = tracking(ctx.dll(), thread)?;
    let bar = match entry.opening() {
        Opening::Bar => bar_items(ctx, entry.owner)?,
        Opening::Popup { .. } => Vec::new(),
    };
    let mut placed = Vec::new();
    for popup in &entry.popups {
        let window = ctx.dll().window(popup.hwnd.0).ok_or(state("メニューのウィンドウが無い"))?.window;
        let rows = popup.rows.clone();
        placed.push((Point { x: window.left, y: window.top }, Layout::of(window, rows)));
    }
    let opened: Vec<_> = placed.iter().map(|(origin, layout)| Opened { origin: *origin, layout }).collect();
    Ok(track::spot(Point { x: message.pt.x, y: message.pt.y }, &opened, &bar))
}
