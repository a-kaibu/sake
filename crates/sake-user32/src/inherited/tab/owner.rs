//! 自分で描くタブ (TCS_OWNERDRAWFIXED) の寸法と、それを決め直すメッセージ ([`super`])。規則は [`sake_user32_core::tab::owner`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake_num::{Absent, OrAbsent};
use sake::win::api::{Dll, unsupported};
use sake::win::args::Hwnd;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake_gdi32::Hgdi;
use sake_save::Save;
use sake_user32_core::tab::body::{self, Side};
use sake_user32_core::tab::owner::{self, Font, Label, Padding};

use super::{API, NONE, count, state_of};
use crate::seq;
use super::view::fits_one_row;
use super::super::Holder;
use crate::User;
use crate::cases::User32Case;
use crate::needs;
use crate::then::UserThen;

pub(super) const TCM_GETIMAGELIST: u32 = 0x1302;
pub(super) const TCM_SETIMAGELIST: u32 = 0x1303;
pub(super) const TCM_SETITEMSIZE: u32 = 0x1329;
pub(super) const TCM_SETPADDING: u32 = 0x132B;
pub(super) const TCM_GETROWCOUNT: u32 = 0x132C;
pub(super) const TCM_SETMINTABWIDTH: u32 = 0x1331;

/// TCM_SETITEMSIZE の初めの幅 (guest/tabown.golden の setsize)。
const DEFAULT_WIDTH: u16 = 96;

/// 自分で描くタブの寸法の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Owner {
    /// TCM_SETPADDING の左右と上下の余白。
    padding: (u16, u16),
    /// TCM_SETITEMSIZE の幅と高さ。
    size: (u16, u16),
    /// 像の一覧 (0 は無い)。
    images: u32,
    /// 像の幅と高さ。
    icon: Option<(u32, u32)>,
    /// 決め直した見出しの幅の下限と高さ。
    cell: Option<(i32, i32)>,
    /// TCM_SETITEMSIZE で高さを決めた。
    fixed: bool,
    /// TCM_SETMINTABWIDTH で決めた幅の下限 (決めていなければ書体と余白の下限)。
    narrowest: Option<u16>,
}

impl Default for Owner {
    fn default() -> Self {
        let pad = Padding::default();
        Self { padding: (pad.x, pad.y), size: (DEFAULT_WIDTH, 0), images: 0, icon: None, cell: None, fixed: false, narrowest: None }
    }
}

impl Owner {
    /// 見出しの高さ (まだ決めていなければ `None`)。
    pub(super) fn height(self) -> Option<i32> {
        self.cell.map(|(_, height)| height)
    }

    /// 様式 `style` のタブの見出しの並べ方。
    pub(super) const fn strip(self, style: u32) -> owner::Strip {
        if style & sake_user32_core::tab::TCS_BUTTONS == 0 { owner::Strip::Tabs } else { owner::Strip::Buttons { fixed: self.fixed } }
    }

    /// 様式 `style` のタブの見出し一つの高さ (まだ決めていなければ `None`)。
    pub(super) fn row(self, style: u32) -> Option<i32> {
        self.height().and_then(|height| self.strip(style).row(height))
    }

    const fn pad(self) -> Padding {
        Padding { x: self.padding.0, y: self.padding.1 }
    }
}

/// 自分で描くタブの状態。違うタブなら `End`。
fn owner_of(ctx: &mut Ctx<'_, '_, User>, holder: Holder) -> Result<Owner, End> {
    state_of(ctx.dll_mut(), holder)?.owner.ok_or(unsupported(API, User32Case::UnmeasuredControlMessage))
}

fn store(ctx: &mut Ctx<'_, '_, User>, holder: Holder, owner: Owner) -> Result<(), End> {
    state_of(ctx.dll_mut(), holder)?.owner = Some(owner);
    Ok(())
}

/// 今の書体・像・余白で見出しの寸法を決め直す。書体が無ければ何もしない。
///
/// # 契約
/// - 拒む: 書体を測れないか、座標が 32 ビットを超えれば `End`
/// - 後: [`owner::cell`] の寸法 @test(sake::guests tabown::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 測るための DC を作った後で止まる
fn recompute(ctx: &mut Ctx<'_, '_, User>, holder: Holder, mut state: Owner) -> Result<(), End> {
    let font = state_of(ctx.dll_mut(), holder)?.font;
    if font != 0 {
        let cell = computed(ctx, state, font)?;
        state.cell = Some((state.narrowest.map(i32::from).absent(Absent::Omitted, cell.narrowest), cell.height));
    }
    store(ctx, holder, state)
}

/// 書体 `font` (0 はシステムの書体) と今の像と余白の寸法。
fn computed(ctx: &mut Ctx<'_, '_, User>, state: Owner, font: u32) -> Result<owner::Cell, End> {
    let (tall, average) = crate::msgbox::measured(ctx, Hgdi(font), |ctx, dc| needs::text_cell(ctx, API, dc.0))?;
    let icon = match state.icon {
        Some((_, height)) => Some(i32::try_from(height).map_err(|_| unsupported(API, User32Case::UnmeasuredControlFace))?),
        None => None,
    };
    owner::cell(Font { average, tall }, icon, state.pad()).ok_or(unsupported(API, User32Case::UnmeasuredControlFace))
}

/// WM_SETFONT: 書体を覚える。自分で描くタブは、書体が替われば寸法を決め直す (同じ書体では決め直さない)。
///
/// # 契約
/// - 拒む: [`recompute`] の拒むものと、TCM_SETITEMSIZE で高さを決めた後の書体の置き換えなら `End`
/// - 後: 書体を覚える @test(sake::guests tabown::the_default_host_matches_windows)
pub(super) fn set_font(ctx: &mut Ctx<'_, '_, User>, holder: Holder, font: u32) -> Result<(), End> {
    let tab = state_of(ctx.dll_mut(), holder)?;
    let (before, state) = (tab.font, tab.owner);
    tab.restyle(font);
    match state {
        Some(state) if before != font => {
            if state.size.1 != 0 {
                return Err(unsupported(API, User32Case::UnmeasuredControlFace));
            }
            recompute(ctx, holder, state)
        }
        Some(_) | None => Ok(()),
    }
}

/// TCM_SETPADDING・TCM_SETITEMSIZE・TCM_GETIMAGELIST・TCM_SETIMAGELIST・TCM_GETROWCOUNT。
///
/// # 契約
/// - 拒む: TCM_GETIMAGELIST の他は、自分で描くタブでないか、測っていない形なら `End`
/// - 後: guest/tabown.golden の答え @test(sake::guests tabown::the_default_host_matches_windows)
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, holder: Holder, message: u32, wparam: u32, lparam: u32) -> Result<Reply, End> {
    // 見出しが無ければ行も無く、書体や自分で描く様式が無くてもよい (guest/tabown.golden の vacant)。
    if message == TCM_GETROWCOUNT && wparam == 0 && state_of(ctx.dll_mut(), holder)?.items.is_empty() {
        return Ok(Reply::Return(0));
    }
    // 像の一覧を受けていないタブは 0 (guest/sheeticon.golden の list none)。
    if message == TCM_GETIMAGELIST {
        let images = match state_of(ctx.dll_mut(), holder)?.owner {
            Some(owner) => owner.images,
            None => 0,
        };
        return Ok(Reply::Return(images));
    }
    let mut state = owner_of(ctx, holder)?;
    let [low, high] = halves(lparam);
    match message {
        TCM_SETPADDING => {
            state.padding = (low, high);
            store(ctx, holder, state)?;
            Ok(Reply::Return(0))
        }
        TCM_SETITEMSIZE => {
            let previous = joined(state.size);
            state.size = (low, high);
            recompute(ctx, holder, state)?;
            let mut sized = owner_of(ctx, holder)?;
            if high != 0 {
                sized.fixed = true;
                sized.cell = sized.cell.map(|(narrowest, _)| (narrowest, i32::from(high)));
                store(ctx, holder, sized)?;
            }
            state_of(ctx.dll_mut(), holder)?.drawn(&[]);
            Ok(Reply::Return(previous))
        }
        TCM_SETMINTABWIDTH => set_narrowest(ctx, holder, state, lparam),
        TCM_SETIMAGELIST => set_images(ctx, holder, state, lparam),
        TCM_GETROWCOUNT if wparam == 0 => {
            let (items, _) = layout(ctx, holder)?;
            if items.is_empty() {
                return Err(unsupported(API, User32Case::DerivedControlState));
            }
            // 一行に入る形だけを測った (TCS_MULTILINE でないタブは常に一行)。
            fits_one_row(ctx, holder, &items)?;
            Ok(Reply::Return(1))
        }
        _ => Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
    }
}

/// TCM_SETMINTABWIDTH: 幅の下限を決め (-1 は書体と余白の下限へ戻す)、前の下限を答える (guest/tabbottom.golden)。
fn set_narrowest(ctx: &mut Ctx<'_, '_, User>, holder: Holder, mut state: Owner, width: u32) -> Result<Reply, End> {
    let refuse = || unsupported(API, User32Case::UnmeasuredControlMessage);
    // 書体を受ける前の下限は、システムの書体のもの (guest/tabbottom.golden の narrowed first)。
    let previous = if let Some((previous, _)) = state.cell {
        previous
    } else {
        let font = state_of(ctx.dll_mut(), holder)?.font;
        computed(ctx, state, font)?.narrowest
    };
    state.narrowest = match width {
        u32::MAX => None,
        _ => Some(u16::try_from(width).map_err(|_| refuse())?),
    };
    recompute(ctx, holder, state)?;
    state_of(ctx.dll_mut(), holder)?.drawn(&[]);
    Ok(Reply::Return(previous.cast_unsigned()))
}

/// lParam の下位と上位の 16 ビット。
const fn halves(value: u32) -> [u16; 2] {
    let [a, b, c, d] = value.to_le_bytes();
    [u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d])]
}

/// 下位と上位の 16 ビットを合わせる。
const fn joined((low, high): (u16, u16)) -> u32 {
    let ([a, b], [c, d]) = (low.to_le_bytes(), high.to_le_bytes());
    u32::from_le_bytes([a, b, c, d])
}

/// comctl32 を呼んだ続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct TabImages {
    /// タブ。
    tab: Hwnd,
    /// 与えた像の一覧。
    handle: u32,
    /// 大きさを受けたヒープ。
    buffer: u32,
    /// 前の像の一覧。
    old: u32,
}

/// TCM_SETIMAGELIST: 像の一覧を覚えて、像の大きさを comctl32 に問う。
fn set_images(ctx: &mut Ctx<'_, '_, User>, holder: Holder, mut state: Owner, handle: u32) -> Result<Reply, End> {
    if state.size.1 != 0 || handle == 0 {
        return Err(unsupported(API, User32Case::UnmeasuredControlFace));
    }
    let old = core::mem::replace(&mut state.images, handle);
    store(ctx, holder, state)?;
    let buffer = ctx.heap_alloc_zeroed(8)?.ok_or(unsupported(API, User32Case::TabItemForm))?;
    let args = vec![Arg::Value(handle), Arg::Value(buffer), Arg::Value(buffer.wrapping_add(4))];
    let target = needs::api_gate(ctx, Dll::Comctl32, "ImageList_GetIconSize")?;
    let then = TabImages { tab: holder.hwnd, handle, buffer, old };
    Ok(Reply::Call(Callback { target, args, then: UserThen::TabImages(then).then() }))
}

/// comctl32 から戻った: 像の大きさを覚えて寸法を決め直し、前の像の一覧を答える。
///
/// # 契約
/// - 拒む: 像の一覧でないハンドル (`result` が FALSE)、大きさを読めない、タブが無ければ `End`
/// - 後: 寸法を決め直して前の像の一覧 @test(sake::guests tabown::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ヒープを返した後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, TabImages, u32) -> Result<Reply, End>)]
pub(crate) fn images_returned(ctx: &mut Ctx<'_, '_, User>, then: TabImages, result: u32) -> Result<Reply, End> {
    let Ok([width, height]) = ctx.read_or_raise::<[u32; 2]>(Va::new(then.buffer))? else {
        return Err(unsupported(API, User32Case::UnreadableWritableMemory));
    };
    if !ctx.heap_free(then.buffer) {
        return Err(sake::win::state("像の大きさの入れ物を返せない"));
    }
    if result == 0 {
        return Err(unsupported(API, User32Case::TabItemForm));
    }
    let holder = super::super::holder(ctx.dll(), API, then.tab.0)?;
    let mut state = owner_of(ctx, holder)?;
    state.icon = Some((width, height));
    state_of(ctx.dll_mut(), holder)?.drawn(&[]);
    recompute(ctx, holder, state)?;
    Ok(Reply::Return(then.old))
}

/// 見出しの長方形と書体。
///
/// # 契約
/// - 拒む: 書体か寸法が無いか、ニーモニック (`&`) のある文字、幅を測れない文字、一行に入らない TCS_MULTILINE のタブなら `End`
/// - 後: [`owner::items`] の長方形 @test(sake::guests tabown::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 測る DC を作った後で止まる
pub(super) fn layout(ctx: &mut Ctx<'_, '_, User>, holder: Holder) -> Result<(Vec<[i32; 4]>, u32), End> {
    let refuse = || unsupported(API, User32Case::UnmeasuredControlFace);
    let tab = state_of(ctx.dll_mut(), holder)?;
    let (font, Some(state)) = (tab.font, tab.owner) else { return Err(refuse()) };
    let Some((narrowest, height)) = state.cell else { return Err(refuse()) };
    let labels = tab.items.iter().map(|item| (item.text.clone(), item.image != NONE)).collect::<Vec<_>>();
    let _ = count(tab)?;
    if labels.iter().any(|(text, _)| text.contains(&b'&')) {
        return Err(unsupported(API, User32Case::ControlTextMarks));
    }
    let widths = crate::msgbox::measured(ctx, Hgdi(font), |ctx, dc| {
        labels.iter().map(|(text, _)| needs::text_extent(ctx, API, dc.0, text).map(|(width, _)| width)).collect::<Result<Vec<_>, End>>()
    })?;
    let labels = widths.into_iter().zip(&labels).map(|(text, &(_, image))| Label { text, image }).collect::<Vec<_>>();
    let icon = match state.icon {
        Some((width, _)) => Some(i32::try_from(width).map_err(|_| refuse())?),
        None => None,
    };
    let items = owner::items(&labels, icon, state.pad(), owner::Cell { narrowest, height }, state.strip(holder.style)).ok_or_else(refuse)?;
    let items = match Side::of(holder.style) {
        Side::Top => items,
        Side::Bottom => {
            let client = i32::try_from(seq::window_bounds(ctx, holder.hwnd)?.bottom).map_err(|_| refuse())?;
            body::lowered(items, client).ok_or_else(refuse)?
        }
    };
    fits_one_row(ctx, holder, &items)?;
    Ok((items, font))
}
