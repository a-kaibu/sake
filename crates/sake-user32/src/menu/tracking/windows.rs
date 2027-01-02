//! ポップアップのウィンドウ (#32768) を作って置くことと、消すこと。

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::state;
use kome::ThreadId;
use sake_geom::{Point, Size, Rect};
use sake_user32_core::insets::placed;
use sake_user32_core::popup::{self, Across, Anchor, Down, Layout};
use sake_user32_core::track::MenuId;

use super::{API, Opening, Popup, bar_items, origin, popup_layout, tracking, tracking_mut};
use crate::cases::User32Case;
use crate::control::SystemClass;
use crate::dialog::{Shape, insert};
use crate::{Family, Role, User};

/// ポップアップのウィンドウの様式と拡張の様式 (guest/menudraw.golden)。
const STYLE: u32 = 0x9480_0000;
const EX_STYLE: u32 = 0x189;
/// クライアントの、ウィンドウの内側の幅。
const EDGE: i32 = 3;

/// メニュー `menu` のポップアップのウィンドウを作る。初めは指した点に、サブメニューは親の項目の横に置く。
pub(super) fn show(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, menu: MenuId) -> Result<(), End> {
    let pages = ctx.core().code_page;
    let screen = {
        let (width, height) = ctx.dll().desktop.screen().size();
        Size { width, height }
    };
    let layout = popup_layout(ctx.dll(), pages, menu)?;
    let entry = tracking(ctx.dll(), thread)?;
    let avoided = entry.popups.is_empty().then_some(entry.exclude).flatten().map(|area| (area, popup::vertical(entry.flags)));
    let anchor = match entry.popups.last() {
        None => match entry.opening() {
            Opening::Popup { at, flags, .. } => popup::request_ex(flags, Point { x: at.0, y: at.1 }).ok_or(state("追跡の旗が扱えない"))?.anchor,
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
    let placed_at = match avoided {
        None => popup::place(anchor, layout.size, screen),
        Some(([left, top, right, bottom], vertical)) => {
            let work = crate::spi::work_area(ctx.dll().desktop.screen()).ok_or(state("作業の領域"))?;
            popup::exclude::place(anchor, layout.size, popup::exclude::Bounds { screen, work_bottom: work.bottom }, (Rect { left, top, right, bottom }, vertical))
        }
    };
    let at = match placed_at {
        Ok(at) => at,
        Err(popup::OffScreen) => return Err(unsupported(API, User32Case::PopupMenuOffScreen))};
    let window = placed(at, layout.size);
    let shape = Shape {
        class: SystemClass::PopupMenu,
        style: STYLE,
        ex_style: EX_STYLE,
        window,
        client: crate::dialog::inset(window, EDGE),
        text: sake::text::Wide::default(),
        family: Family::Top,
        role: Role::Screen};
    let hwnd = insert(ctx, 0, shape)?;
    // 見えるウィンドウにする。絵は描かないので、更新の領域は作らない。
    let (user, surfaces, _) = crate::needs::surfaces(ctx);
    crate::input::show::reveal_unpainted(user, surfaces, hwnd)?;
    let rows = layout.rows;
    tracking_mut(ctx.dll_mut(), thread)?.popups.push(Popup { hwnd, menu, rows });
    Ok(())
}

/// 一番深いポップアップのウィンドウを消す。クラスは CS_SAVEBITS で、下のウィンドウは描き直さない。
pub(super) fn hide(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Result<(), End> {
    let Popup { hwnd, .. } = tracking_mut(ctx.dll_mut(), thread)?.popups.pop().ok_or(state("消すポップアップが無い"))?;
    crate::props::forget_window(ctx, hwnd).ok_or(state("ポップアップのウィンドウが無い"))
}
