//! システムのクラスの項目の子と、項目の欄。

use sake::end::End;
use sake::text::Wide;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_geom::Point;
use sake_user32_core::dialog::layout::{self, ComboEdit, Laid};
use sake_user32_core::template::{ItemClass, Styles};
use super::super::super::control::{self, Control, Kind, SystemClass};
use super::super::super::{Family, Hwnd, Role};
use super::super::{Shape, Units, base, insert, modal, modal_mut, to_pixels};
use super::API;
use crate::User;
use crate::cases::User32Case;

/// 項目の、子を作るのに要る欄。
pub(super) struct Item<'a> {
    pub id: u32,
    pub class: &'a ItemClass,
    pub style: u32,
    pub ex_style: u32,
    pub at: (i16, i16),
    pub extent: (i16, i16),
    /// 文字の欄の資源の番号 (文字列なら `None`)。
    pub resource: Option<u16>,
}

impl Item<'_> {
    /// ダイアログの単位の基準 `units` での位置と大きさ (画素)。
    pub(super) fn pixels(&self, units: (i32, i32)) -> [i32; 4] {
        to_pixels(Units { x: i32::from(self.at.0), y: i32::from(self.at.1), cx: i32::from(self.extent.0), cy: i32::from(self.extent.1) }, base(units))
    }
}

/// システムのクラスの子を作る (WM_SETFONT はフォントを覚えるだけと同じ)。
///
/// # 契約
/// - 拒む: 測っていない項目 ([`control::plan`] の拒むもの) なら `End`
/// - 後: 子を作り (コンボボックスは中の Edit も)、既定の押しボタンの番号を覚え、項目の済ませる一度だけの準備を済ませる @test(sake::guests dialog::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 子を作った後で止まる
pub(super) fn child(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, item: &Item<'_>, text: Wide) -> Result<(), End> {
    let (instance, origin) = ctx.dll().window(hwnd.0).map(|window| (window.instance, (window.client().left, window.client().top))).ok_or(state("ダイアログが無い"))?;
    let modal = modal(ctx.dll(), hwnd).ok_or(state("ダイアログの状態が無い"))?;
    let (units, font) = (modal.units, modal.font);
    let around = control::bar::surroundings(ctx, item.class, text.is_empty())?;
    let plan = control::plan(item.class, Styles { style: item.style, ex_style: item.ex_style }, around).map_err(|case| unsupported(API, case))?;
    let icon_static = matches!(plan.kind, Kind::IconStatic { .. });
    if item.resource.is_some() && !icon_static {
        return Err(unsupported(API, User32Case::ControlTextResourceId));
    }
    let found = if icon_static { control::iconstatic::resolve(ctx, instance, item.resource, text.units())? } else { 0 };
    let out = layout::laid(layout::Item { plan, pixels: item.pixels(units), down: units.1, origin: Point { x: origin.0, y: origin.1 }, icon: found });
    let Laid { class, kind, style, window, client, ex_style } = out;
    if matches!(kind, Kind::PushButton { default: true, .. }) {
        let modal = modal_mut(ctx.dll_mut(), hwnd)?;
        (modal.def_id, modal.def_chosen) = (item.id, true);
    }
    let created_error = kind.created_error();
    let prepares = kind.prepares(item.style);
    let combo = matches!(kind, Kind::ComboBox { .. });
    let control_font = if kind.takes_font() { font } else { 0 };
    let (own_text, edit_text) = if combo { (Wide::default(), text) } else { (text, Wide::default()) };
    let shape = Shape {
        class, style, ex_style, window, client, text: own_text,
        family: Family::Child { parent: hwnd, id: item.id },
        role: Role::Control(Control::new(kind, control_font)),
    };
    let child = insert(ctx, instance, shape)?;
    if combo {
        let ComboEdit { at, style: edit_style } = layout::combo_edit(Styles { style, ex_style }, window);
        let shape = Shape {
            class: SystemClass::Edit, style: edit_style, ex_style: 0, window: at, client: at, text: edit_text,
            family: Family::Child { parent: child, id: control::COMBO_EDIT_ID },
            role: Role::Control(Control::new(Kind::Edit { multiline: false, in_combo: true, selection: sake_user32_core::selection::Selection::default() }, font)),
        };
        insert(ctx, instance, shape)?;
    }
    ctx.dll_mut().local.metrics.control_created(prepares);
    if let Some(error) = created_error {
        ctx.set_last_error(error)?;
    }
    Ok(())
}
