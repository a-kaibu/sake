//! ddraw の関数の表、オブジェクトを引くこと、DirectDraw の作る方法。版と問い合わせは [`super::ask`]、参照の数は [`super::refs`]。
//! 面・色表・クリッパの方法は [`super::surface`]、仮想関数の表は [`super::vtables`]。

mod codes;
mod guest;
use codes::DDERR_UNSUPPORTED;
pub(super) use codes::{DD_OK, E_NOTIMPL, E_OUTOFMEMORY, E_INVALIDARG, DDERR_INVALIDPARAMS, DDERR_INVALIDDIRECTDRAWGUID, DDERR_INVALIDRECT, DDERR_SURFACEBUSY, DDERR_NOCOOPERATIVELEVELSET, DDERR_NOEXCLUSIVEMODE, DDERR_PRIMARYSURFACEALREADYEXISTS, DDERR_NOPALETTEATTACHED, DDERR_NOTLOCKED, DDERR_NOTFLIPPABLE, DDERR_NODC, DDERR_DCALREADYCREATED, DDERR_INVALIDCAPS, DDERR_INVALIDPIXELFORMAT, DDERR_NOTFOUND, DDERR_MOREDATA, DDSCL_NORMAL, DDSCL_FULLSCREEN, DDSCL_EXCLUSIVE, DDFLIP_WAIT, DDFLIP_EVEN, DDFLIP_ODD, DDFLIP_NOVSYNC, DDFLIP_INTERVAL2, DDSD_CAPS, DDSD_HEIGHT, DDSD_WIDTH, DDSD_PITCH, DDSD_LINEARSIZE, DDSD_PIXELFORMAT, DDSD_BACKBUFFERCOUNT, DDLOCK_WAIT, DDLOCK_READONLY, DDLOCK_WRITEONLY, DDLOCK_NOSYSLOCK, DDLOCK_DONOTWAIT, DDERR_NOCOLORKEY, DDERR_BLTFASTCANTCLIP, DDERR_NOCLIPLIST, DDERR_NOCLIPPERATTACHED, DDBLTFAST_WAIT, DDCKEY_SRCBLT, DDCKEY_DESTBLT, DDCKEY_COLORSPACE, DDCKEY_DESTOVERLAY, DDCKEY_SRCOVERLAY, DDERR_NOCOLORKEYHW, CO_E_NOTINITIALIZED};
pub(super) use guest::{read_in, read_words, laid_out, write_words, write_out, read_word, read_rect};

use sake_ddraw_core::palette;
use sake::win::args::{ComObject, Flags, Param};
use crate::ddraw::cases::DdrawCase;
use sake::win::abi::{self, Guest};

use sake_raster::surface::plane::Rect;
use super::ask::{direct_draw_create, direct_draw_create_ex};
use super::refs::{core_of, new_object, owned_by};
use super::{Clipper, Device, Entries, Kind, Palette, Surface};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::ole32::com::CLASS_E_NOAGGREGATION;
use sake::guest::{Va, host_len};
use sake::win::api::{Api, api, unsupported};
use sake::run::CodePage;
use sake::win::callback::{Arg, Callback, Then};
use sake::win::{Reply, state};

use super::vtables::{IDIRECTDRAWCLIPPER, IDIRECTDRAWPALETTE};
use super::query::surface_from_dc;

/// 実装している ddraw の関数。
pub static APIS: [Api; 7] = [
    api!(Ddraw, "DirectDrawEnumerateA", direct_draw_enumerate_a),
    api!(Ddraw, "DirectDrawEnumerateW", direct_draw_enumerate_w),
    api!(Ddraw, "DirectDrawEnumerateExW", direct_draw_enumerate_ex_w),
    api!(Ddraw, "DirectDrawCreate", direct_draw_create, loads Unmeasured),
    api!(Ddraw, "DirectDrawCreateClipper", direct_draw_create_clipper, loads Unmeasured),
    api!(Ddraw, "DirectDrawCreateEx", direct_draw_create_ex, loads Unmeasured),
    api!(Ddraw, "GetSurfaceFromDC", surface_from_dc),
];

/// 最初の表示の装置の説明 (Windows 実機 guest/ddenuma.golden・ddenuma.ja-golden。日本語は CP932 の「プライマリ ディスプレイ ドライバー」)。
const PRIMARY_ENGLISH: &[u8] = b"Primary Display Driver\0";
const PRIMARY_JAPANESE: &[u8] = b"\x83\x76\x83\x89\x83\x43\x83\x7d\x83\x8a \x83\x66\x83\x42\x83\x58\x83\x76\x83\x8c\x83\x43 \x83\x68\x83\x89\x83\x43\x83\x6f\x81\x5b\0";
/// 最初の表示の装置の名前。
pub(super) const PRIMARY_NAME: &[u8] = b"display\0";

/// DirectDrawEnumerateW。呼び返しを呼ばず、呼び返しが NULL なら DDERR_INVALIDPARAMS、ほかは DDERR_UNSUPPORTED (guest/ddcom.golden)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (Va, Va)) -> Result<Reply, End>)]
const fn direct_draw_enumerate_w(_ctx: &mut Ctx<'_, '_, Ddraw>, (callback, _context): (Va, Va)) -> Result<Reply, End> {
    Ok(Reply::Return(if callback.get() == 0 { E_INVALIDARG } else { DDERR_UNSUPPORTED }))
}

/// DirectDrawEnumerateExW。引数に関わらず DDERR_UNSUPPORTED (guest/ddcom.golden)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (Va, Va, Flags)) -> Result<Reply, End>)]
const fn direct_draw_enumerate_ex_w(_ctx: &mut Ctx<'_, '_, Ddraw>, (_callback, _context, _flags): (Va, Va, Flags)) -> Result<Reply, End> {
    Ok(Reply::Return(DDERR_UNSUPPORTED))
}

/// コードページ `page` の Windows の、最初の表示の装置の説明 (終わりの 0 を含む)。
///
/// # 契約
/// - 後: 1252 は英語、932 は日本語 @test(sake::guests ddenuma::the_default_host_matches_windows) @kani(ddraw_primary_description)
pub(super) const fn primary_description(page: CodePage) -> &'static [u8] {
    match page {
        CodePage::Western => PRIMARY_ENGLISH,
        CodePage::Japanese => PRIMARY_JAPANESE,
    }
}

/// DirectDrawEnumerateA — 最初の表示の装置だけを呼び返しに渡す。
///
/// # 契約
/// - 後: 呼び返しが NULL なら DDERR_INVALIDPARAMS。他は GUID に NULL、プロセスのコードページの言語の説明、名前 display、`context` で一度だけ呼び、その答えに関わらず DD_OK。最後のエラーは変えない @test(sake::guests ddenuma::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (Va, Param)) -> Result<Reply, End>)]
fn direct_draw_enumerate_a(ctx: &mut Ctx<'_, '_, Ddraw>, (callback, context): (Va, Param)) -> Result<Reply, End> {
    if callback.get() == 0 {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    let description = primary_description(ctx.core().code_page);
    let args = vec![Arg::Value(0), Arg::Block(description.to_vec()), Arg::Block(PRIMARY_NAME.to_vec()), Arg::Value(context.0)];
    Ok(Reply::Call(Callback { target: callback.get(), args, then: Then::Value(DD_OK) }))
}

pub(super) use super::desc::FX_LEN;


/// オブジェクトの状態。DirectDraw のオブジェクトでなければ扱わない使い方。
pub(super) fn kind<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Kind, End> {
    ddraw.objects.get(&this).map(|object| &object.kind).ok_or(unsupported(api, DdrawCase::NotDirectDrawObject))
}

/// そのオブジェクトの状態を書き換えられる形で返す (自らは変えない)。
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Kind, End>)]
pub(super) fn kind_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Kind, End> {
    ddraw.objects.get_mut(&this).map(|object| &mut object.kind).ok_or(unsupported(api, DdrawCase::NotDirectDrawObject))
}

/// その DirectDraw の本体の状態。Initialize の前でも返すのは、QueryInterface と参照の数のように物の形だけを扱う所のため。
pub(super) fn body<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Device, End> {
    let core = core_of(ddraw, this);
    let Kind::Device(device) = kind(ddraw, api, core)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    Ok(device)
}

/// [`body`] を書き換えられる形で返す。
pub(super) fn body_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Device, End> {
    let core = core_of(ddraw, this);
    let Kind::Device(device) = kind_mut(ddraw, api, core)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    Ok(device)
}

/// その DirectDraw の本体の状態。
pub(super) fn device<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Device, End> {
    let device = body(ddraw, api, this)?;
    // Initialize の前に何を返すか測った方法は、[`not_initialized`] で先に答える。
    if device.pending {
        return Err(unsupported(api, DdrawCase::Uninitialized));
    }
    Ok(device)
}

/// CoCreateInstance で作って、Initialize をまだ呼んでいない DirectDraw かクリッパか。
pub(super) fn not_initialized(ddraw: &Ddraw, this: u32) -> bool {
    match ddraw.objects.get(&core_of(ddraw, this)).map(|object| &object.kind) {
        Some(Kind::Device(device)) => device.pending,
        Some(Kind::Clipper(clipper)) => clipper.pending,
        Some(_) | None => false,
    }
}

/// その DirectDraw の本体の状態を書き換えられる形で返す (自らは変えない)。
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Device, End>)]
pub(super) fn device_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Device, End> {
    let device = body_mut(ddraw, api, this)?;
    if device.pending {
        return Err(unsupported(api, DdrawCase::Uninitialized));
    }
    Ok(device)
}

/// その面の状態。
pub(super) fn surface<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Surface, End> {
    let core = core_of(ddraw, this);
    let Kind::Surface(surface) = kind(ddraw, api, core)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    Ok(surface)
}

/// その面の状態を書き換えられる形で返す (自らは変えない)。
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Surface, End>)]
pub(super) fn surface_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Surface, End> {
    let core = core_of(ddraw, this);
    let Kind::Surface(surface) = kind_mut(ddraw, api, core)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    Ok(surface)
}

/// その色表の状態を書き換えられる形で返す (自らは変えない)。
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Palette, End>)]
pub(super) fn palette_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Palette, End> {
    let Kind::Palette(palette) = kind_mut(ddraw, api, this)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    Ok(palette)
}

/// そのクリッパの状態を書き換えられる形で返す (自らは変えない)。
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Clipper, End>)]
pub(super) fn clipper_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Clipper, End> {
    let Kind::Clipper(clipper) = kind_mut(ddraw, api, this)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    if clipper.pending {
        return Err(unsupported(api, DdrawCase::Uninitialized));
    }
    Ok(clipper)
}

/// 面は失われないので DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn restore_all_surfaces(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    device(ctx.dll(), "IDirectDraw7::RestoreAllSurfaces", this.0)?;
    // システムメモリとビデオメモリの面は、表示の形式が変わらない限り失われない。
    Ok(Reply::Return(DD_OK))
}

/// DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn test_cooperative_level(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::TestCooperativeLevel";
    if device(ctx.dll(), API, this.0)?.level.is_none() {
        return Err(unsupported(API, DdrawCase::QueryBeforeCooperativeLevel));
    }
    Ok(Reply::Return(DD_OK))
}

/// ウィンドウを決めていないクリッパを作ったインターフェイスのものにし ([`owned_by`])、その番地を書いて DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, Va, ComObject)) -> Result<Reply, End>)]
pub(super) fn create_clipper(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, out, outer): (ComObject, Flags, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::CreateClipper";
    device(ctx.dll(), API, this.0)?;
    if flags.0 != 0 || outer.0 != 0 {
        return Err(unsupported(API, DdrawCase::OtherFlagsOrAggregation));
    }
    let owner = owned_by(ctx, API, this.0)?;
    let addr = new_object(ctx, &IDIRECTDRAWCLIPPER, Kind::Clipper(Clipper { owner: Some(owner), hwnd: None, list: None, pending: false }))?;
    write_out(ctx, API, out.get(), &addr.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// DirectDrawCreateClipper が作らずに返す答え。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ClipperRefusal {
    /// 出力先を書かない。
    Untouched(u32),
    /// 出力先へ NULL を書く。
    Cleared(u32),
}

/// DirectDrawCreateClipper の引数が受けられないときの答え。
///
/// # 契約
/// - 後: 集約 (`outer`) が先で、次に NULL の出力先、最後に旗。受けられれば `None` @test(sake::guests ddclipfree::the_default_host_matches_windows) @kani(ddraw_clipper_refusals)
pub(super) const fn clipper_refusal(flags: u32, out: u32, outer: u32) -> Option<ClipperRefusal> {
    match (outer, out, flags) {
        (1.., _, _) => Some(ClipperRefusal::Untouched(CLASS_E_NOAGGREGATION)),
        (0, 0, _) => Some(ClipperRefusal::Untouched(DDERR_INVALIDPARAMS)),
        (0, 1.., 1..) => Some(ClipperRefusal::Cleared(DDERR_INVALIDPARAMS)),
        (0, 1.., 0) => None,
    }
}

/// # 契約
/// - 拒む: 書けない出力先なら `End`。区画が尽きれば `Limit`
/// - 後: 集約なら (出力先を書かずに) CLASS_E_NOAGGREGATION、NULL の出力先は DDERR_INVALIDPARAMS、0 でないフラグは NULL を書いて DDERR_INVALIDPARAMS。他はどの DirectDraw の子でもないクリッパを参照 1 で作り、その番地を書いて DD_OK @test(sake::guests ddclipfree::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
/// - 順序: 作ってから番地を書く
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (Flags, Va, ComObject)) -> Result<Reply, End>)]
fn direct_draw_create_clipper(ctx: &mut Ctx<'_, '_, Ddraw>, (flags, out, outer): (Flags, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "DirectDrawCreateClipper";
    match clipper_refusal(flags.0, out.get(), outer.0) {
        Some(ClipperRefusal::Untouched(result)) => return Ok(Reply::Return(result)),
        Some(ClipperRefusal::Cleared(result)) => {
            write_out(ctx, API, out.get(), &0u32.to_le_bytes())?;
            return Ok(Reply::Return(result));
        }
        None => {}
    }
    let addr = new_object(ctx, &IDIRECTDRAWCLIPPER, Kind::Clipper(Clipper { owner: None, hwnd: None, list: None, pending: false }))?;
    write_out(ctx, API, out.get(), &addr.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// 深さに応じた色数を読んだ色表を作ったインターフェイスのものにし ([`owned_by`])、その番地を書いて DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, Va, Va, ComObject)) -> Result<Reply, End>)]
pub(super) fn create_palette(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, entries, out, outer): (ComObject, Flags, Va, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::CreatePalette";
    device(ctx.dll(), API, this.0)?;
    if outer.0 != 0 {
        return Err(unsupported(API, DdrawCase::Aggregation));
    }
    let Some(made) = palette::made(flags.0) else {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    };
    let length = palette::table_bytes(made, made.colors).ok_or(state("色表の長さ"))?;
    let given = read_in(ctx, API, entries.get(), length)?;
    let entries = if made.indexed {
        Entries::Indices(given)
    } else {
        let mut table = given.as_chunks::<4>().0.to_vec();
        // 実機: 8 ビットで ALLOW256 でなければ最初は黒・最後は白に強制される。
        palette::reserve_ends(made.caps, &mut table);
        Entries::Colors(table)
    };
    let caps = made.caps;
    let owner = owned_by(ctx, API, this.0)?;
    let addr = new_object(ctx, &IDIRECTDRAWPALETTE, Kind::Palette(Palette { owner, caps, entries }))?;
    write_out(ctx, API, out.get(), &addr.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}
