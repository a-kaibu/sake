//! 帯の作成、帯の追加、帯への問い合わせ。

use super::*;
use sake::win::api::TRUE;
use sake_comctl32_core::rebar::Band;

/// REBARINFO の大きさ。
const BAR_INFO: u32 = 12;
/// REBARBANDINFOW の大きさ (記録した形)。
const BAND_INFO: u32 = 0x50;
/// RBBIM_STYLE | RBBIM_CHILD | RBBIM_CHILDSIZE | RBBIM_SIZE。
const INSERTED: u32 = 0x71;
/// 上と RBBIM_HEADERSIZE。
const ASKED: u32 = 0x871;
/// RBBS_NOGRIPPER。
const NO_GRIPPER: u32 = 0x100;

/// RB_SETBARINFO。
///
/// # 契約
/// - 拒む: 大きさ 12・fMask 0 の他の REBARINFO なら `End`
/// - 後: TRUE @test(sake::guests rebar::the_default_host_matches_windows)
pub(super) fn information(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, info: u32) -> Result<Reply, End> {
    held(ctx.dll_mut(), hwnd)?;
    let [size, mask, _] = match ctx.read_or_raise::<[u32; 3]>(Va::new(info))? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if size != BAR_INFO || mask != 0 {
        return Err(unsupported(API, Comctl32Case::RebarMessage));
    }
    Ok(Reply::Return(TRUE))
}

/// RB_INSERTBANDW: `index` は -1 (終わりに足す) だけ。
///
/// # 契約
/// - 拒む: 記録した形でない REBARBANDINFOW、帯の子でないウィンドウなら `End`
/// - 後: 帯を足して並べ直し、TRUE @test(sake::guests rebar::the_default_host_matches_windows) @test(sake::guests rebar6::the_default_host_matches_windows)
pub(super) fn insert(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, index: u32, info: u32) -> Result<Reply, End> {
    held(ctx.dll_mut(), hwnd)?;
    let words = match ctx.read_or_raise::<[u32; 12]>(Va::new(info))? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    let [size, mask, style, _, _, _, _, _, child, width, height, wanted] = words;
    let refused = unsupported(API, Comctl32Case::RebarMessage);
    let (width, wanted) = (width.cast_signed(), wanted.cast_signed());
    // 欲しい幅の帯の後ろに足した帯は測っていない。
    if index != u32::MAX || size != BAND_INFO || mask != INSERTED || style != NO_GRIPPER || wanted < width || held(ctx.dll_mut(), hwnd)?.wanting() {
        return Err(refused);
    }
    let Some(sake_user32::Family::Child { parent, .. }) = ctx.under().user.window(child).map(|window| window.family) else {
        return Err(refused);
    };
    // 帯の子でないウィンドウは帯へ付け替える。付け替えの知らせを測ったのは comctl32 の ComboBoxEx32 だけ。
    if parent.0 != hwnd {
        if !ctx.dll().comboexes.contains_key(&child) {
            return Err(refused);
        }
        sake_user32::controls::adopt(&mut ctx.on::<sake_user32::User>(), sake_user32::controls::Adoption { child: sake::win::args::Hwnd(child), parent: sake::win::args::Hwnd(hwnd) })?;
    }
    let band = Band { child, style, width, wanted, height: height.cast_signed() };
    held(ctx.dll_mut(), hwnd)?.bands.push(band);
    walk::arrange(ctx, hwnd, false, TRUE)
}

/// RB_GETBANDINFOW。
///
/// # 契約
/// - 拒む: 無い帯、記録した形でない REBARBANDINFOW、書けない番地なら `End`
/// - 後: 欄を書いて TRUE @test(sake::guests rebar::the_default_host_matches_windows)
pub(super) fn band(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, index: u32, out: u32) -> Result<Reply, End> {
    let found = held(ctx.dll_mut(), hwnd)?.bands.get(sake::guest::host_len(index)).copied();
    let found = found.ok_or(unsupported(API, Comctl32Case::RebarMessage))?;
    let [size, mask] = match ctx.read_or_raise::<[u32; 2]>(Va::new(out))? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if size != BAND_INFO || mask != ASKED {
        return Err(unsupported(API, Comctl32Case::RebarMessage));
    }
    for (at, value) in rebar::information(&found, out) {
        write(ctx, at, [value])?;
    }
    Ok(Reply::Return(TRUE))
}

/// RB_GETRECT・RB_GETROWHEIGHT・RB_GETROWCOUNT の元の、今の置き方。
///
/// # 契約
/// - 拒む: 状態の無い帯なら `End`
/// - 後: 帯の置き方 @test(sake::guests rebar::the_default_host_matches_windows)
pub(super) fn placed(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<Vec<rebar::Placed>, End> {
    let bar = held(ctx.dll_mut(), hwnd)?;
    Ok(bar.place(bar.laid))
}

/// RB_GETRECT: `index` 番目の帯の長方形を `out` に書いて TRUE。
///
/// # 契約
/// - 拒む: 無い帯か書けない番地なら `End`
/// - 後: 長方形を書いて TRUE @test(sake::guests rebar::the_default_host_matches_windows)
pub(super) fn rectangle(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, index: u32, out: u32) -> Result<Reply, End> {
    let placed = placed(ctx, hwnd)?;
    let found = placed.get(sake::guest::host_len(index)).ok_or(unsupported(API, Comctl32Case::RebarMessage))?.band;
    write(ctx, out, [found.left, found.top, found.right, found.bottom].map(i32::cast_unsigned))?;
    Ok(Reply::Return(TRUE))
}
