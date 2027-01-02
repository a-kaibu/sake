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
use std::collections::VecDeque;

use kome::ThreadId;
use sake_geom::Point;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_user32_core::popup::self;
use sake_user32_core::track::{self, Chosen, Effect, Event, Finished, MenuId, Root, Slot, Spot, Start, Track, Tracked};

use sake::end::End;
use sake::run::PopupMenus;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::state;

use crate::cases::User32Case;
use crate::retrieve::{How, Out, Retrieve, retrieve_with};
use crate::seq::{self, Done, Send, Step, Expect};
use crate::{Filter, Hwnd, Message, Target, TickCount, User};

/// メニューの行の追跡を始める呼び出し。
const BAR_API: &str = "DefWindowProcA";
/// WS_SYSMENU。
const WS_SYSMENU: u32 = 0x0008_0000;

mod entry;
mod looping;
mod source;
mod windows;

pub use entry::APIS;
pub(crate) use looping::{deliver, idle};
pub(crate) use source::popup_layout;
use source::Source;
use windows::{hide, show};

const API: &str = "TrackPopupMenu";

/// 追跡が終わったか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Finishing {
    /// 続いている。
    Open,
    /// 終わった。実行する項目があれば持つ。
    Done(Option<Chosen>)}

/// 開いたポップアップ一つ。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct Popup {
    /// ウィンドウ。
    pub(crate) hwnd: Hwnd,
    /// メニュー。
    pub(crate) menu: MenuId,
    /// 見せたときの項目の長方形 (ウィンドウの左上から、位置の順)。
    pub(crate) rows: Vec<crate::Rect>}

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
    owner: Hwnd,
    track: Track,
    /// TPM_RETURNCMD があるか。
    returning: bool,
    /// TrackPopupMenu の指した点と揃え方の旗。
    at: (i32, i32),
    flags: u32,
    /// TrackPopupMenuEx の避ける画面の長方形。
    exclude: Option<[i32; 4]>,
    /// 開いたポップアップ (浅い方から)。
    popups: Vec<Popup>,
    /// これからすること。
    queue: VecDeque<Effect>,
    /// 終わったなら、実行する項目。
    finished: Finishing,
    /// 前にメッセージを取り出してから WM_ENTERIDLE を送ったか。
    idled: bool,
    /// メニューの行からの追跡 (`returning`・`at`・`flags` は使わない)。
    bar: bool}

/// 追跡を始めた形。
#[derive(Clone, Copy)]
enum Opening {
    /// メニューの行。
    Bar,
    /// TrackPopupMenu。指した点と揃え方の旗と、TPM_RETURNCMD があるか。
    Popup { returning: bool, at: (i32, i32), flags: u32 }}

impl Tracking {
    const fn opening(&self) -> Opening {
        if self.bar { Opening::Bar } else { Opening::Popup { returning: self.returning, at: self.at, flags: self.flags } }
    }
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

/// メニューの行の項目の長方形 (画面の座標、位置の順)。
fn bar_items(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Vec<(Slot, crate::Rect)>, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("メニューの行のウィンドウが無い"))?.window;
    let at = Point { x: window.left, y: window.top };
    let width = sake_num::Clamped::clamped(window.size().width);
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
    Alt}

/// メニューの行の追跡を始める (WM_SYSCOMMAND の SC_MOUSEMENU と SC_KEYMENU。guest/menubar.golden)。
///
/// # 契約
/// - 拒む: 絵を描けない実行、前面でないか捕まえられたマウスのある持ち主、二重の追跡、行の無いウィンドウ、項目でない点
/// - 後: 持ち主がマウスを捕まえ、WM_ENTERMENULOOP からの列を始める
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
    let bar = MenuId(user.bars.handle(hwnd).ok_or(unsupported(BAR_API, User32Case::KeyMenuWithoutBar))?);
    let captioned = window.style & WS_SYSMENU != 0;
    let system = if captioned { Some(MenuId(super::system::system_bar(ctx, BAR_API, hwnd)?)) } else { None };
    let (start, at) = match from {
        BarStart::Click(at) => {
            let slot = bar_items(ctx, hwnd)?.into_iter().find(|(_, rect)| rect.contains(at)).map(|(slot, _)| slot).ok_or(unsupported(BAR_API, User32Case::MenuBarOutsideItem))?;
            (Start::Click(slot), (at.x, at.y))
        }
        BarStart::Alt => (Start::Alt, (0, 0))};
    let user = ctx.dll_mut();
    let (track, effects) = Track::begin(Root::Bar { bar, system }, start, &Source(&user.menus));
    let tracking = Tracking { owner: hwnd, track, returning: false, at, flags: 0, popups: Vec::new(), queue: effects.into(), finished: Finishing::Open, idled: false, bar: true, exclude: None };
    user.tracking.insert(thread, tracking);
    user.desktop.capture = Some(hwnd);
    advance(ctx, thread)
}

/// 追跡のすることを順に行い、尽きれば次のメッセージを取り出すか、終わる。
///
/// # 契約
/// - 拒む: 測っていない操作と置き方、持ち主が壊された追跡
/// - 後: 送るメッセージがあれば送って戻りを待ち ([`Done::Menu`])、尽きれば取り出し直すか TrackPopupMenu の戻り値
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
                    send.check = seq::Check::Expect(Expect::Equals(0));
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
        Opening::Popup { returning: false, .. } => Tracked::Popup};
    let Finished { result, post } = track::finished(tracked, chosen);
    if let Some(told) = post {
        let message = Message { hwnd: owner.0, message: told.message, wparam: u64::from(told.wparam), lparam: sake_user32_core::message::signed(told.lparam), time: TickCount::at(ctx.now()), pt: ctx.dll().desktop.cursor };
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
        Err(unmeasured) => return Err(unsupported(API, User32Case::from(unmeasured)))};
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

