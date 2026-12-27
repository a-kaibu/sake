//! 自分で描くタブ (TCS_OWNERDRAWFIXED) の寸法と、それを決め直すメッセージ ([`super`])。規則は [`sake_user32_core::tab::owner`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Dll, unsupported};
use sake::win::args::Hwnd;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake_gdi32::Hgdi;
use sake_save::Save;
use sake_user32_core::tab::owner::{self, Label, Padding};

use super::{API, NONE, TCS_MULTILINE, count, state_of};
use super::super::Holder;
use crate::User;
use crate::cases::User32Case;
use crate::needs;
use crate::seq;
use crate::then::UserThen;

pub(super) const TCM_SETIMAGELIST: u32 = 0x1303;
pub(super) const TCM_SETITEMSIZE: u32 = 0x1329;
pub(super) const TCM_SETPADDING: u32 = 0x132B;
pub(super) const TCM_GETROWCOUNT: u32 = 0x132C;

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
}

impl Default for Owner {
    fn default() -> Self {
        let pad = Padding::default();
        Self { padding: (pad.x, pad.y), size: (DEFAULT_WIDTH, 0), images: 0, icon: None, cell: None }
    }
}

impl Owner {
    /// 見出しの高さ (まだ決めていなければ `None`)。
    pub(super) fn height(self) -> Option<i32> {
        self.cell.map(|(_, height)| height)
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
        let (tall, average) = crate::msgbox::measured(ctx, Hgdi(font), |ctx, dc| needs::text_cell(ctx, API, dc.0))?;
        let icon = match state.icon {
            Some((_, height)) => Some(i32::try_from(height).map_err(|_| unsupported(API, User32Case::UnmeasuredControlFace))?),
            None => None,
        };
        let cell = owner::cell(average, tall, icon, state.pad()).ok_or(unsupported(API, User32Case::UnmeasuredControlFace))?;
        state.cell = Some((cell.narrowest, cell.height));
    }
    store(ctx, holder, state)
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

/// TCM_SETPADDING・TCM_SETITEMSIZE・TCM_SETIMAGELIST・TCM_GETROWCOUNT。
///
/// # 契約
/// - 拒む: 自分で描くタブでないか、測っていない形なら `End`
/// - 後: guest/tabown.golden の答え @test(sake::guests tabown::the_default_host_matches_windows)
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, holder: Holder, message: u32, wparam: u32, lparam: u32) -> Result<Reply, End> {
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
                sized.cell = sized.cell.map(|(narrowest, _)| (narrowest, i32::from(high)));
                store(ctx, holder, sized)?;
            }
            state_of(ctx.dll_mut(), holder)?.drawn(&[]);
            Ok(Reply::Return(previous))
        }
        TCM_SETIMAGELIST => set_images(ctx, holder, state, lparam),
        TCM_GETROWCOUNT if wparam == 0 => {
            let (items, _) = layout(ctx, holder)?;
            if items.is_empty() {
                return Err(unsupported(API, User32Case::DerivedControlState));
            }
            let whole = seq::window_bounds(ctx, holder.hwnd)?;
            let width = i32::try_from(whole.right).map_err(|_| unsupported(API, User32Case::UnmeasuredControlFace))?;
            if !sake_user32_core::tab::one_row(&items, width) {
                return Err(unsupported(API, User32Case::UnmeasuredControlFace));
            }
            Ok(Reply::Return(1))
        }
        _ => Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
    }
}

/// lParam の下位と上位の 16 ビット。
fn halves(value: u32) -> [u16; 2] {
    let [a, b, c, d] = value.to_le_bytes();
    [u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d])]
}

/// 下位と上位の 16 ビットを合わせる。
fn joined((low, high): (u16, u16)) -> u32 {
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
    let items = owner::items(&labels, icon, state.pad(), owner::Cell { narrowest, height }).ok_or_else(refuse)?;
    if holder.style & TCS_MULTILINE != 0 {
        let whole = seq::window_bounds(ctx, holder.hwnd)?;
        let width = i32::try_from(whole.right).map_err(|_| refuse())?;
        if !sake_user32_core::tab::one_row(&items, width) {
            return Err(refuse());
        }
    }
    Ok((items, font))
}
