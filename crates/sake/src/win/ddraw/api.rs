//! ddraw の関数の表、オブジェクトを引くこと、DirectDraw の作る方法。版と問い合わせは [`super::ask`]、参照の数は [`super::refs`]。
//! 面・色表・クリッパの方法は [`super::surface`]、仮想関数の表は [`super::vtables`]。

use crate::win::cases::DdrawCase;
use crate::win::abi::{self, Guest};

use super::blit::{Format, Plane, Rect};
use super::ask::{direct_draw_create, direct_draw_create_ex};
use super::faces::{Maker, SurfaceVersion};
use super::memory::{self, Memory, Named, Shape, Shaped};
use super::desc::{Caps2, Layout, SurfaceDesc};
use super::refs::{core_of, d3d_face, draw_version, new_object, owned_by, retain};
use super::{Chain, Clipper, Device, Entries, Kind, Palette, Role, Surface};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::win::dsound::api::CLASS_E_NOAGGREGATION;
use crate::guest::{PageLen, Va, host_len};
use crate::win::api::{Api, api, unsupported};
use crate::win::user32::Hwnd;
use crate::win::{Reply, state};

use super::vtables::{IDIRECTDRAWCLIPPER, IDIRECTDRAWPALETTE};
use super::query::surface_from_dc;
use super::surface::screen;

/// 実装している ddraw の関数。
pub static APIS: [Api; 4] = [
    api!(Ddraw, "DirectDrawCreate", direct_draw_create),
    api!(Ddraw, "DirectDrawCreateClipper", direct_draw_create_clipper),
    api!(Ddraw, "DirectDrawCreateEx", direct_draw_create_ex),
    api!(Ddraw, "GetSurfaceFromDC", surface_from_dc),
];

pub(super) const DD_OK: u32 = 0;
pub(super) const E_NOTIMPL: u32 = 0x8000_4001;
pub(super) const E_INVALIDARG: u32 = 0x8007_0057;
pub(super) const DDERR_INVALIDPARAMS: u32 = 0x8007_0057;
pub(super) const DDERR_INVALIDRECT: u32 = 0x8876_0096;
pub(super) const DDERR_SURFACEBUSY: u32 = 0x8876_01AE;
const DDERR_NOCOOPERATIVELEVELSET: u32 = 0x8876_00D4;
pub(super) const DDERR_NOEXCLUSIVEMODE: u32 = 0x8876_00E1;
const DDERR_PRIMARYSURFACEALREADYEXISTS: u32 = 0x8876_0234;
pub(super) const DDERR_NOPALETTEATTACHED: u32 = 0x8876_023C;
pub(super) const DDERR_NOTLOCKED: u32 = 0x8876_0248;
pub(super) const DDERR_NOTFLIPPABLE: u32 = 0x8876_0246;
pub(super) const DDERR_NODC: u32 = 0x8876_024A;
pub(super) const DDERR_DCALREADYCREATED: u32 = 0x8876_026C;
const DDERR_INVALIDCAPS: u32 = 0x8876_0064;
pub(super) const DDERR_INVALIDPIXELFORMAT: u32 = 0x8876_0091;

/// 実機: z の面を作ろうとしたときの E_INVALIDARG (d3d7rt.golden)。
const E_INVALIDARG_SURFACE: u32 = 0x8007_0057;
pub(super) const DDERR_NOTFOUND: u32 = 0x8876_00FF;

const DDSCL_NORMAL: u32 = 0x8;
const DDSCL_FULLSCREEN: u32 = 0x1;
const DDSCL_EXCLUSIVE: u32 = 0x10;
pub(super) const DDFLIP_WAIT: u32 = 0x1;
pub(super) const DDFLIP_EVEN: u32 = 0x2;
pub(super) const DDFLIP_ODD: u32 = 0x4;
pub(super) const DDFLIP_NOVSYNC: u32 = 0x8;
pub(super) const DDFLIP_INTERVAL2: u32 = 0x0200_0000;
pub(super) const DDSD_CAPS: u32 = 0x1;
pub(super) const DDSD_HEIGHT: u32 = 0x2;
pub(super) const DDSD_WIDTH: u32 = 0x4;
pub(super) const DDSD_PITCH: u32 = 0x8;
pub(super) const DDSD_PIXELFORMAT: u32 = 0x1000;
pub(super) const DDSD_BACKBUFFERCOUNT: u32 = 0x20;
pub(super) const DDLOCK_WAIT: u32 = 0x1;
pub(super) const DDLOCK_READONLY: u32 = 0x10;
pub(super) const DDLOCK_WRITEONLY: u32 = 0x20;
pub(super) const DDLOCK_NOSYSLOCK: u32 = 0x800;
pub(super) const DDLOCK_DONOTWAIT: u32 = 0x4000;
pub(super) const DDBLT_COLORFILL: u32 = 0x400;
pub(super) const DDBLT_DDFX: u32 = 0x800;
pub(super) const DDBLT_KEYDEST: u32 = 0x2000;
pub(super) const DDBLT_KEYDESTOVERRIDE: u32 = 0x4000;
pub(super) const DDBLT_KEYSRC: u32 = 0x8000;
pub(super) const DDBLT_KEYSRCOVERRIDE: u32 = 0x1_0000;
pub(super) const DDBLTFX_MIRRORLEFTRIGHT: u32 = 0x2;
pub(super) const DDBLTFX_MIRRORUPDOWN: u32 = 0x4;
pub(super) const DDERR_NOCOLORKEY: u32 = 0x8876_00d7;
pub(super) const DDERR_BLTFASTCANTCLIP: u32 = 0x8876_023e;
pub(super) const DDERR_NOCLIPLIST: u32 = 0x8876_00cd;
pub(super) const DDERR_NOCLIPPERATTACHED: u32 = 0x8876_0238;
pub(super) const DDBLTFAST_DESTCOLORKEY: u32 = 0x2;
pub(super) const DDBLTFAST_SRCCOLORKEY: u32 = 0x1;
pub(super) const DDBLTFAST_WAIT: u32 = 0x10;
pub(super) const DDCKEY_SRCBLT: u32 = 0x8;
pub(super) const DDCKEY_DESTBLT: u32 = 0x2;
pub(super) const DDCKEY_COLORSPACE: u32 = 0x1;
pub(super) const DDCKEY_DESTOVERLAY: u32 = 0x4;
pub(super) const DDCKEY_SRCOVERLAY: u32 = 0x10;
pub(super) const DDERR_NOCOLORKEYHW: u32 = 0x8876_00dc;
const DDPCAPS_4BIT: u32 = 0x1;
const DDPCAPS_8BITENTRIES: u32 = 0x2;
const DDPCAPS_8BIT: u32 = 0x4;
const DDPCAPS_INITIALIZE: u32 = 0x8;
const DDPCAPS_PRIMARYSURFACE: u32 = 0x10;
const DDPCAPS_ALLOW256: u32 = 0x40;
const DDPCAPS_1BIT: u32 = 0x100;
const DDPCAPS_2BIT: u32 = 0x200;
const DDPCAPS_ALPHA: u32 = 0x400;

pub(super) use super::desc::{DESC_LEN, FX_LEN};


/// ゲストのメモリの `len` バイト。読めなければ扱わない使い方。
///
/// # 契約
/// - 拒む: kome の失敗か、読めない場所なら `End`
/// - 後: `addr` からの `len` バイト
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32) -> Result<Vec<u8>, End>)]
pub(super) fn read_in(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, addr: u32, len: u32) -> Result<Vec<u8>, End> {
    let mut bytes = vec![0u8; host_len(len)];
    match abi::read_into(ctx.core().process, ctx.env(), Va::new(addr), &mut bytes).or_fault()? {
        Ok(()) => Ok(bytes),
        Err(_) => Err(unsupported(api, DdrawCase::UnreadableArgs)),
    }
}

/// ゲストのメモリの `N` 個の 32 ビットの語 (小さい端)。読めなければ扱わない使い方。
///
/// # 契約
/// - 拒む: kome の失敗か、読めない場所なら `End`
/// - 後: `addr` からの `N` 個の語
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<[u32; N], End>)]
pub(super) fn read_words<const N: usize>(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, addr: u32) -> Result<[u32; N], End> {
    match abi::read_value::<[u32; N]>(ctx.core().process, ctx.env(), Va::new(addr)).or_fault()? {
        Ok(words) => Ok(words),
        Err(_) => Err(unsupported(api, DdrawCase::UnreadableArgs)),
    }
}

/// `N` バイトの構造を零で作り、`fields` の (バイトの位置, 語) を小さい端で置く。
///
/// # 契約
/// - 拒む: はみ出す位置は内部の不変条件の違反 (`End`)
/// - 後: 各位置に語を置いた構造。他のバイトは零
/// - 変える: なし
///
/// 篩型で絞らない: 位置と語は定数の表から (呼ぶ側で決まる)
#[flux_rs::spec(fn(&[(usize, u32)]) -> Result<[u8; N], End>)]
pub(super) fn laid_out<const N: usize>(fields: &[(usize, u32)]) -> Result<[u8; N], End> {
    let mut out = [0u8; N];
    for &(at, word) in fields {
        out.get_mut(at..at.saturating_add(4)).ok_or(state("構造の欄の位置"))?.copy_from_slice(&word.to_le_bytes());
    }
    Ok(out)
}

/// ゲストのメモリへ 32 ビットの語 `words` を小さい端で並べて書く。書けなければ扱わない使い方。
///
/// # 契約
/// - 拒む: kome の失敗か、書けない場所なら `End`
/// - 後: `addr` へ `words` を全て書いた
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, &[u32]) -> Result<(), End>)]
pub(super) fn write_words(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, addr: u32, words: &[u32]) -> Result<(), End> {
    let bytes: Vec<u8> = crate::guest::le_bytes(words);
    write_out(ctx, api, addr, &bytes)
}

/// ゲストのメモリへ書く。書けなければ扱わない使い方。
///
/// # 契約
/// - 拒む: kome の失敗か、書けない場所なら `End`
/// - 後: `addr` へ `bytes` を全て書いた
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, &[u8]) -> Result<(), End>)]
pub(super) fn write_out(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, addr: u32, bytes: &[u8]) -> Result<(), End> {
    match abi::write_bytes(ctx.core().process, ctx.env(), Va::new(addr), bytes).or_fault()? {
        Ok(()) => Ok(()),
        Err(_) => Err(unsupported(api, DdrawCase::UnwritableOut)),
    }
}

/// ゲストの 32 ビットの語を読む。
///
/// # 契約
/// - 拒む: 読めない場所なら `End`
/// - 後: `addr` の小さい端の 32 ビットの語
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<u32, End>)]
pub(super) fn read_word(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, addr: u32) -> Result<u32, End> {
    let bytes = read_in(ctx, api, addr, 4)?;
    let mut four = [0u8; 4];
    four.copy_from_slice(bytes.get(..4).ok_or(state("語の長さ"))?);
    Ok(u32::from_le_bytes(four))
}

/// RECT を読む (NULL なら `None`)。
///
/// # 契約
/// - 拒む: 読めない場所なら `End`
/// - 後: NULL なら `None`、そうでなければ `addr` の RECT
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<Option<Rect>, End>)]
pub(super) fn read_rect(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, addr: u32) -> Result<Option<Rect>, End> {
    if addr == 0 {
        return Ok(None);
    }
    let bytes = read_in(ctx, api, addr, 16)?;
    let mut sixteen = [0u8; 16];
    sixteen.copy_from_slice(bytes.get(..16).ok_or(state("RECT の長さ"))?);
    Ok(Some(Rect::from_bytes(sixteen)))
}

/// オブジェクトの状態。DirectDraw のオブジェクトでなければ扱わない使い方。
///
/// # 契約
/// - 拒む: DirectDraw のオブジェクトでなければ `End`
/// - 後: そのオブジェクトの状態
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Ddraw, &str, u32) -> Result<&Kind, End>)]
pub(super) fn kind<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Kind, End> {
    ddraw.objects.get(&this).map(|object| &object.kind).ok_or(unsupported(api, DdrawCase::NotDirectDrawObject))
}

/// # 契約
/// - 拒む: DirectDraw のオブジェクトでなければ `End`
/// - 後: そのオブジェクトの状態を書き換えられる形で返す (自らは変えない)
/// - 変える: ddraw
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Kind, End>)]
pub(super) fn kind_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Kind, End> {
    ddraw.objects.get_mut(&this).map(|object| &mut object.kind).ok_or(unsupported(api, DdrawCase::NotDirectDrawObject))
}

/// # 契約
/// - 拒む: DirectDraw のオブジェクトでないか、DirectDraw のインターフェイスでなければ `End`
/// - 後: その DirectDraw の本体の状態
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Ddraw, &str, u32) -> Result<&Device, End>)]
pub(super) fn device<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Device, End> {
    let core = core_of(ddraw, this);
    let Kind::Device(device) = kind(ddraw, api, core)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    Ok(device)
}

/// # 契約
/// - 拒む: DirectDraw のオブジェクトでないか、DirectDraw のインターフェイスでなければ `End`
/// - 後: その DirectDraw の本体の状態を書き換えられる形で返す (自らは変えない)
/// - 変える: ddraw
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Device, End>)]
pub(super) fn device_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Device, End> {
    let core = core_of(ddraw, this);
    let Kind::Device(device) = kind_mut(ddraw, api, core)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    Ok(device)
}

/// # 契約
/// - 拒む: DirectDraw のオブジェクトでないか、面でなければ `End`
/// - 後: その面の状態
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Ddraw, &str, u32) -> Result<&Surface, End>)]
pub(super) fn surface<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Surface, End> {
    let core = core_of(ddraw, this);
    let Kind::Surface(surface) = kind(ddraw, api, core)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    Ok(surface)
}

/// # 契約
/// - 拒む: DirectDraw のオブジェクトでないか、面でなければ `End`
/// - 後: その面の状態を書き換えられる形で返す (自らは変えない)
/// - 変える: ddraw
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Surface, End>)]
pub(super) fn surface_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Surface, End> {
    let core = core_of(ddraw, this);
    let Kind::Surface(surface) = kind_mut(ddraw, api, core)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    Ok(surface)
}

/// # 契約
/// - 拒む: DirectDraw のオブジェクトでないか、色表でなければ `End`
/// - 後: その色表の状態を書き換えられる形で返す (自らは変えない)
/// - 変える: ddraw
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Palette, End>)]
pub(super) fn palette_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Palette, End> {
    let Kind::Palette(palette) = kind_mut(ddraw, api, this)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    Ok(palette)
}

/// # 契約
/// - 拒む: DirectDraw のオブジェクトでないか、クリッパでなければ `End`
/// - 後: そのクリッパの状態を書き換えられる形で返す (自らは変えない)
/// - 変える: ddraw
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Clipper, End>)]
pub(super) fn clipper_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Clipper, End> {
    let Kind::Clipper(clipper) = kind_mut(ddraw, api, this)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    Ok(clipper)
}

/// # 契約
/// - 拒む: DDSCL_NORMAL 以外、ウィンドウでない hWnd、DirectDraw 本体でなければ `End`
/// - 後: 本体の協調レベルのウィンドウを覚えて DD_OK
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_cooperative_level(ctx: &mut Ctx<'_, '_, Ddraw>, (this, hwnd, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::SetCooperativeLevel";
    // 実機: DDSCL_NORMAL と DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN はどちらも受け付け、何度でも決め直せる。
    let exclusive = match flags {
        DDSCL_NORMAL => false,
        f if f == DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN => true,
        _ => return Err(unsupported(API, DdrawCase::OtherCooperativeLevel)),
    };
    // 実機: DDSCL_NORMAL なら hWnd は NULL でよい (ddpal.golden)。
    if hwnd != 0 && super::needs::window_of(ctx, Hwnd(hwnd)).is_none() {
        return Err(unsupported(API, DdrawCase::NotWindow));
    }
    if hwnd == 0 && exclusive {
        return Err(unsupported(API, DdrawCase::ExclusiveNullWindow));
    }
    let device = device_mut(ctx.dll_mut(), API, this)?;
    device.level = Some(Hwnd(hwnd));
    device.exclusive = exclusive;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 面は失われないので DD_OK
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32,)) -> Result<Reply, End>)]
pub(super) fn restore_all_surfaces(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (u32,)) -> Result<Reply, End> {
    device(ctx.dll(), "IDirectDraw7::RestoreAllSurfaces", this)?;
    // システムメモリとビデオメモリの面は、表示の形式が変わらない限り失われない。
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でないか、協調レベルを決める前なら `End`
/// - 後: DD_OK
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32,)) -> Result<Reply, End>)]
pub(super) fn test_cooperative_level(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (u32,)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::TestCooperativeLevel";
    if device(ctx.dll(), API, this)?.level.is_none() {
        return Err(unsupported(API, DdrawCase::QueryBeforeCooperativeLevel));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でない、0 以外のフラグか集約、書けない出力先なら `End`。区画が尽きれば `Limit`
/// - 後: ウィンドウを決めていないクリッパを作ったインターフェイスのものにし ([`owned_by`])、その番地を書いて DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
/// - 順序: 作ったインターフェイスの参照を増やしてから作り、番地を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_clipper(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, out, outer): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::CreateClipper";
    device(ctx.dll(), API, this)?;
    if flags != 0 || outer != 0 {
        return Err(unsupported(API, DdrawCase::OtherFlagsOrAggregation));
    }
    let owner = owned_by(ctx, API, this)?;
    let addr = new_object(ctx, &IDIRECTDRAWCLIPPER, Kind::Clipper(Clipper { owner: Some(owner), hwnd: None, list: None }))?;
    write_out(ctx, API, out, &addr.to_le_bytes())?;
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
/// - 拒む: なし
/// - 後: 集約 (`outer`) が先で、次に NULL の出力先、最後に旗。受けられれば `None` @test(sake::guests ddclipfree::the_default_host_matches_windows) @kani(ddraw_clipper_refusals)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32, u32) -> Option<ClipperRefusal>)]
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
/// - 順序: 作ってから番地を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
fn direct_draw_create_clipper(ctx: &mut Ctx<'_, '_, Ddraw>, (flags, out, outer): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "DirectDrawCreateClipper";
    match clipper_refusal(flags, out, outer) {
        Some(ClipperRefusal::Untouched(result)) => return Ok(Reply::Return(result)),
        Some(ClipperRefusal::Cleared(result)) => {
            write_out(ctx, API, out, &0u32.to_le_bytes())?;
            return Ok(Reply::Return(result));
        }
        None => {}
    }
    let addr = new_object(ctx, &IDIRECTDRAWCLIPPER, Kind::Clipper(Clipper { owner: None, hwnd: None, list: None }))?;
    write_out(ctx, API, out, &addr.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でない、知らないフラグか集約、読めない色、書けない出力先なら `End`。区画が尽きれば `Limit`。
///   深さが 1 つでない、PRIMARY、8 ビット以外の ALLOW256、8 ビットの 8BITENTRIES なら DDERR_INVALIDPARAMS
/// - 後: 深さに応じた色数を読んだ色表を作ったインターフェイスのものにし ([`owned_by`])、その番地を書いて DD_OK。
///   8 ビットで ALLOW256 でなければ最初は黒・最後は白に強制される
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 色を読むために借りるか、作った後で書けずに止まる
/// - 順序: 色を読んでから作り、子に数えて番地を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_palette(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, entries, out, outer): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::CreatePalette";
    device(ctx.dll(), API, this)?;
    if outer != 0 {
        return Err(unsupported(API, DdrawCase::Aggregation));
    }
    const DEPTHS: u32 = DDPCAPS_1BIT | DDPCAPS_2BIT | DDPCAPS_4BIT | DDPCAPS_8BIT;
    // 実機 (ddpal.golden): 深さは 1 つだけ要る。PRIMARY は常に、ALLOW256 は 8 ビット以外で、
    // 8BITENTRIES は 8 ビットで DDERR_INVALIDPARAMS。知らない旗も同じく DDERR_INVALIDPARAMS
    // (ddver.golden — 0x800 のみの呼び出しは v4・v2 とも 0x80070057)。
    const KNOWN: u32 = DEPTHS | DDPCAPS_8BITENTRIES | DDPCAPS_INITIALIZE | DDPCAPS_PRIMARYSURFACE | DDPCAPS_ALLOW256 | DDPCAPS_ALPHA;
    let depths = flags & DEPTHS;
    let invalid = flags & !KNOWN != 0
        || depths.count_ones() != 1
        || flags & DDPCAPS_PRIMARYSURFACE != 0
        || (flags & DDPCAPS_ALLOW256 != 0 && flags & DDPCAPS_8BIT == 0)
        || (flags & DDPCAPS_8BITENTRIES != 0 && flags & DDPCAPS_8BIT != 0);
    if invalid {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    let colors = Palette::colors(flags);
    let entries = if flags & DDPCAPS_8BITENTRIES != 0 {
        Entries::Indices(read_in(ctx, API, entries, colors)?)
    } else {
        let mut table = read_in(ctx, API, entries, colors.wrapping_mul(4))?.as_chunks::<4>().0.to_vec();
        // 実機: 8 ビットで ALLOW256 でなければ最初は黒・最後は白に強制される。
        if !Palette::writes(flags, 0) {
            if let Some(first) = table.first_mut() {
                *first = [0, 0, 0, first[3]];
            }
            if let Some(last) = table.last_mut() {
                *last = [0xFF, 0xFF, 0xFF, last[3]];
            }
        }
        Entries::Colors(table)
    };
    // 実機 (ddpal.golden): GetCaps は INITIALIZE と ALPHA を落とす。作るときに落としておく。
    let caps = flags & !(DDPCAPS_INITIALIZE | DDPCAPS_ALPHA);
    let owner = owned_by(ctx, API, this)?;
    let addr = new_object(ctx, &IDIRECTDRAWPALETTE, Kind::Palette(Palette { owner, caps, entries }))?;
    write_out(ctx, API, out, &addr.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// 連鎖の面の種類。
#[derive(Clone, Copy)]
enum Links {
    /// 画面の大きさの主面。
    Primary,
    /// 大きさと種類を決めた面。
    Offscreen { plane: Plane, memory: Memory, shape: Shape, d3d: bool },
}

/// CreateSurface の DDSURFACEDESC2 が求める面。
enum Wanted {
    Primary,
    Offscreen { plane: Plane, memory: Memory, shape: Shape, d3d: bool },
    /// Flip の連鎖 (先頭と `backs` 個の裏の面)。
    Chain { links: Links, backs: u32 },
    /// 面の種類の無い連鎖 (実機: DDERR_INVALIDCAPS)。
    InvalidCaps,
    /// 作れない形式の、返すエラー。
    Refused(u32),
    /// 深度の面 (16 ビット — 記憶は Rgb565 の並びを借りる)。
    Zbuffer { plane: Plane, video: bool },
}

/// DDSURFACEDESC2 を読んで、作る面を決める。
///
/// # 契約
/// - 拒む: caps2・caps3・caps4 がある、主面とオフスクリーン面以外のフラグか性質、32 ビットの RGB と 8 ビットの色表以外の形式、0 か大きすぎる大きさなら `End`
/// - 後: 主面か、大きさと形式の並びとビデオメモリかのオフスクリーン面 (形式を指定しなければ 32 ビット)
/// - 失敗: 何も変えない
fn wanted(desc: &SurfaceDesc) -> Result<Wanted, End> {
    const API: &str = "IDirectDraw7::CreateSurface";
    const DDPF_ZBUFFER: u32 = 0x400;
    const DDSCAPS_ZBUFFER: u32 = 0x2_0000;
    let SurfaceDesc { flags, caps: Caps2 { caps, caps2, caps3, caps4 }, .. } = *desc;
    // 深度の面 — 列挙される形式 (16 ビット) のみ。実機: 形式の指定が違えば E_INVALIDARG
    // (d3d7zbuf.golden の zcreate — 列挙の形式をそのまま写したものは作れる)
    if caps & DDSCAPS_ZBUFFER != 0 || flags & DDSD_PIXELFORMAT != 0 && desc.format.flags & DDPF_ZBUFFER != 0 {
        // 形式は列挙されるものと厳密に一致する必要がある — zmask 0・stencildepth 0xffff の
        // 並びで、赤マスクの位置に 0xffff を置いた手組みの形式は実機も E_INVALIDARG
        // (d3d7rt.golden の z-early)
        let ok = caps & DDSCAPS_ZBUFFER != 0
            && flags & DDSD_PIXELFORMAT != 0
            && desc.format.flags == DDPF_ZBUFFER
            && desc.format.four_cc == 0
            && desc.format.bits == 16
            && desc.format.masks == [0, 0xffff, 0, 0]
            && desc.width != 0
            && desc.height != 0;
        if !ok {
            return Ok(Wanted::Refused(E_INVALIDARG_SURFACE));
        }
        let video = caps & super::DDSCAPS_SYSTEMMEMORY == 0;
        let plane = plane_for(desc.width, desc.height, Format::Rgb565, video).ok_or(unsupported(API, DdrawCase::SurfaceZeroOrTooLarge))?;
        return Ok(Wanted::Zbuffer { plane, video });
    }
    if [caps2, caps3, caps4] != [0; 3] {
        return Err(unsupported(API, DdrawCase::Caps2To4));
    }
    if flags == DDSD_CAPS && caps == super::DDSCAPS_PRIMARYSURFACE {
        return Ok(Wanted::Primary);
    }
    // Flip の連鎖: DDSCAPS_FLIP | DDSCAPS_COMPLEX と DDSD_BACKBUFFERCOUNT の裏の面の数。
    if caps & (super::DDSCAPS_FLIP | super::DDSCAPS_COMPLEX) == (super::DDSCAPS_FLIP | super::DDSCAPS_COMPLEX) {
        if flags & DDSD_BACKBUFFERCOUNT == 0 || desc.back_buffers == 0 {
            return Err(unsupported(API, DdrawCase::ChainWithoutBackCount));
        }
        if caps & super::DDSCAPS_PRIMARYSURFACE != 0 {
            if flags != DDSD_CAPS | DDSD_BACKBUFFERCOUNT {
                return Err(unsupported(API, DdrawCase::OtherPrimaryChainFlags));
            }
            return Ok(Wanted::Chain { links: Links::Primary, backs: desc.back_buffers });
        }
        let sized = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_BACKBUFFERCOUNT;
        if flags != sized && flags != sized | DDSD_PIXELFORMAT {
            return Err(unsupported(API, DdrawCase::OtherChainFlags));
        }
        let single = SurfaceDesc { flags: flags & !DDSD_BACKBUFFERCOUNT, caps: Caps2 { caps: caps & !(super::DDSCAPS_FLIP | super::DDSCAPS_COMPLEX), ..desc.caps }, ..*desc };
        return Ok(match sized_surface(&single)? {
            // 実機: 面の種類が無いか DDSCAPS_3DDEVICE だけの連鎖は DDERR_INVALIDCAPS (kikizake ddflip)。
            Wanted::Offscreen { shape: Shape::Untyped, .. } => Wanted::InvalidCaps,
            Wanted::Offscreen { plane, memory, shape, d3d } => Wanted::Chain { links: Links::Offscreen { plane, memory, shape, d3d }, backs: desc.back_buffers },
            other @ (Wanted::Primary | Wanted::Chain { .. } | Wanted::InvalidCaps | Wanted::Refused(_) | Wanted::Zbuffer { .. }) => other,
        });
    }
    sized_surface(desc)
}

/// 大きさを決めた一つの面 (連鎖ならその一枚)。
///
/// # 契約
/// - 拒む: 大きさと形式以外のフラグか、測っていない性質、扱わない形式、0 か大きすぎる大きさなら `End`
/// - 後: 大きさと形式の並びと、メモリの場所と種類の面 (形式を指定しなければ 32 ビット)。作れない組はそのエラー
/// - 失敗: 何も変えない
fn sized_surface(desc: &SurfaceDesc) -> Result<Wanted, End> {
    const API: &str = "IDirectDraw7::CreateSurface";
    let SurfaceDesc { flags, caps: Caps2 { caps, .. }, .. } = *desc;
    let sized = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    if flags != sized && flags != sized | DDSD_PIXELFORMAT {
        return Err(unsupported(API, DdrawCase::OtherPrimaryOrOffscreenFlags));
    }
    let d3d = caps & super::DDSCAPS_3DDEVICE != 0;
    let memory = match memory::named(caps) {
        Named::At(memory) => memory,
        Named::Invalid => return Ok(Wanted::InvalidCaps),
        Named::Unmeasured => return Err(unsupported(API, DdrawCase::OtherSurfaceCaps)),
    };
    let kind = caps & !super::DDSCAPS_3DDEVICE & !memory::PLACES;
    let shape = match memory::shaped(kind) {
        Shaped::As(shape) => shape,
        Shaped::Invalid => return Ok(Wanted::InvalidCaps),
        Shaped::Unmeasured => return Err(unsupported(API, DdrawCase::OtherSurfaceCaps)),
    };
    let video = memory != Memory::System;
    let format = if flags & DDSD_PIXELFORMAT == 0 {
        // 形式を指定しない面は表示の形式 (実機: 32 ビットの RGB)。
        Format::Rgb32
    } else {
        desc.format.wanted().ok_or(unsupported(API, DdrawCase::OtherPixelFormat))?
    };
    // 実機: ビデオメモリに 24 ビットの面は作れない (kikizake ddlock の vid-24)。
    if video && format == Format::Rgb24 {
        return Ok(Wanted::Refused(E_NOTIMPL));
    }
    let plane = plane_for(desc.width, desc.height, format, video).ok_or(unsupported(API, DdrawCase::SurfaceZeroOrTooLarge))?;
    Ok(Wanted::Offscreen { plane, memory, shape, d3d })
}

/// 面を作る。記述は、作る面の版の形 ([`SurfaceVersion::form`])。
///
/// # 契約
/// - 拒む: DirectDraw 本体でない、集約、`wanted` の拒む記述、読めない記述か書けない出力先なら `End`。場所が尽きれば `Limit`。記述の大きさが違えば E_INVALIDARG、協調レベルを決める前の面は DDERR_NOCOOPERATIVELEVELSET、二つ目の主面は DDERR_PRIMARYSURFACEALREADYEXISTS
/// - 後: 主面なら画面の大きさの面、オフスクリーンならページへ揃えた読み書きできるメモリを確保した面を作り、作ったインターフェイスのものにして (主面なら本体に覚えて)、その番地を書いて DD_OK @test(sake::guests ddver::the_default_host_matches_windows) @test(sake::guests ddfaces::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記述を読むために借りるか、メモリを確保した後や面を作った後で止まる
/// - 順序: メモリを確保してから面を作り、主面を覚え、番地を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, desc, out, outer): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::CreateSurface";
    let version = draw_version(ctx.dll(), API, this)?.surface();
    if outer != 0 {
        return Err(unsupported(API, DdrawCase::Aggregation));
    }
    let size = version.form().size();
    if read_word(ctx, API, desc)? != size {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // DDSURFACEDESC は DDSURFACEDESC2 の先頭と同じ並びなので、後ろの欄を 0 にして読む。
    let mut bytes = read_in(ctx, API, desc, size)?;
    bytes.resize(host_len(DESC_LEN), 0);
    let parsed = SurfaceDesc::read(&bytes)?;
    create_wanted(ctx, API, this, &parsed, out)
}

/// 記憶域に合う行の幅で面を作る — ビデオメモリ側なら 128 の倍数、SYSTEMMEMORY なら 8 の倍数
/// (実機: ddver.golden の pitch0-3 と ddlock.golden)。
///
/// # 契約
/// - 拒む: 大きさが 0 か、全体のバイト数が 32 ビットに収まらなければ `None`
/// - 後: 記憶域に合う行の幅の面
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, u32, Format, bool) -> Option<Plane>)]
fn plane_for(width: u32, height: u32, format: Format, video: bool) -> Option<Plane> {
    if video { Plane::video(width, height, format) } else { Plane::surface(width, height, format) }
}

/// 読み終わった記述 `parsed` の面を作る。
///
/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`。場所が尽きれば `Limit`
/// - 後: `wanted` の規則で面を作り、その番地を書いて DD_OK。失敗はそれぞれのエラー
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メモリを確保した後や面を作った後で止まる
/// - 順序: メモリを確保してから面を作り、主面を覚え、番地を書く
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, &SurfaceDesc, u32) -> Result<Reply, End>)]
fn create_wanted(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, parsed: &SurfaceDesc, out: u32) -> Result<Reply, End> {
    let Device { level, primary, d3d: _, faces: _, maker: _, exclusive, screen_dc: _, mode: _ } = device(ctx.dll(), api, this)?;
    let (level, primary, exclusive) = (*level, *primary, *exclusive);
    match wanted(parsed)? {
        Wanted::InvalidCaps => {
            write_out(ctx, api, out, &[0; 4])?;
            Ok(Reply::Return(DDERR_INVALIDCAPS))
        }
        Wanted::Refused(hr) => Ok(Reply::Return(hr)),
        Wanted::Chain { links, backs } => {
            if level.is_none() {
                return Ok(Reply::Return(DDERR_NOCOOPERATIVELEVELSET));
            }
            let chain_primary = matches!(links, Links::Primary);
            // 実機: 主面の連鎖は排他レベルでだけ作れる (レベルの検査は主面の有無の検査より先)。
            if chain_primary && !exclusive {
                return Ok(Reply::Return(DDERR_NOEXCLUSIVEMODE));
            }
            if chain_primary && primary.is_some() {
                return Ok(Reply::Return(DDERR_PRIMARYSURFACEALREADYEXISTS));
            }
            create_chain(ctx, this, links, backs, out)
        }
        wanted @ (Wanted::Primary | Wanted::Offscreen { .. } | Wanted::Zbuffer { .. }) => {
            let made = match wanted {
                Wanted::Primary => {
                    if level.is_none() {
                        return Ok(Reply::Return(DDERR_NOCOOPERATIVELEVELSET));
                    }
                    if primary.is_some() {
                        return Ok(Reply::Return(DDERR_PRIMARYSURFACEALREADYEXISTS));
                    }
                    let plane = screen(super::needs::screen_size(ctx))?;
                    Made { d3d: false, zbuffer: false, chain: Chain::None, role: Role::Primary, plane }
                }
                Wanted::Offscreen { plane, memory, shape, d3d } => {
                    // 実機: 協調レベルを決める前のオフスクリーン面も DDERR_NOCOOPERATIVELEVELSET (d3d7dev.golden の surface-nocoop)。
                    if level.is_none() {
                        return Ok(Reply::Return(DDERR_NOCOOPERATIVELEVELSET));
                    }
                    let reserved = PageLen::covering(plane.bytes()).ok_or(unsupported(api, DdrawCase::SurfaceZeroOrTooLarge))?;
                    let base = super::needs::allocate_pixels(ctx, reserved)?;
                    Made { d3d, zbuffer: false, chain: Chain::None, role: Role::Offscreen { pixels: base.get(), reserved: reserved.get(), memory, shape }, plane }
                }
                Wanted::Zbuffer { plane, video } => {
                    if level.is_none() {
                        return Ok(Reply::Return(DDERR_NOCOOPERATIVELEVELSET));
                    }
                    let reserved = PageLen::covering(plane.bytes()).ok_or(unsupported(api, DdrawCase::SurfaceZeroOrTooLarge))?;
                    let base = super::needs::allocate_pixels(ctx, reserved)?;
                    Made { d3d: false, zbuffer: true, chain: Chain::None, role: Role::Offscreen { pixels: base.get(), reserved: reserved.get(), memory: Memory::of(video), shape: Shape::Plain }, plane }
                }
                Wanted::Chain { .. } | Wanted::InvalidCaps | Wanted::Refused(_) => return Err(state("連鎖は先に捌いた")),
            };
            let is_primary = made.role == Role::Primary;
            let addr = new_surface(ctx, api, this, made)?;
            if is_primary {
                device_mut(ctx.dll_mut(), api, this)?.primary = Some(addr);
            }
            write_out(ctx, api, out, &addr.to_le_bytes())?;
            Ok(Reply::Return(DD_OK))
        }
    }
}

/// 作る面のうち、面ごとに違うところ。
struct Made {
    role: Role,
    plane: Plane,
    chain: Chain,
    d3d: bool,
    zbuffer: bool,
}

/// 面 `made` を、作ったインターフェイス `this` の版で作る。
///
/// # 契約
/// - 拒む: DirectDraw でなければ `End`。区画か参照の数が尽きれば `Limit`
/// - 後: `this` のものになった参照 1 の面の番地。DirectDrawCreateEx の DirectDraw のテクスチャは IDirect3D7 の参照も一つ持つ @test(sake::guests ddowner::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で区画が尽きる
/// - 順序: 参照を増やしてから面を作る
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, Made) -> Result<u32, End>)]
fn new_surface(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, made: Made) -> Result<u32, End> {
    let version: SurfaceVersion = draw_version(ctx.dll(), api, this)?.surface();
    let maker = device(ctx.dll(), api, this)?.maker;
    let owner = owned_by(ctx, api, this)?;
    let Made { role, plane, chain, d3d, zbuffer } = made;
    let mut surface = Surface { chain, d3d, zbuffer, ..Surface::new(owner, role, plane, version) };
    if maker == Maker::Ex && surface.is_texture() {
        let face = d3d_face(ctx, api, this)?;
        retain(ctx, api, face)?;
        surface.d3d7 = Some(face);
    }
    new_object(ctx, version.interface(), Kind::Surface(surface))
}

/// Flip の連鎖を作る: 先頭と `backs` 個の裏の面を輪につなぎ、それぞれ画素のメモリを持たせる。
///
/// # 契約
/// - 拒む: メモリを確保できなければ `Limit`。輪の大きさが表せなければ `End` (内部の不変条件の違反)
/// - 後: 先頭 (主面の連鎖なら連鎖の主面) と裏の面を作り、輪の順につないで作ったインターフェイスのものにし、先頭の番地を書いて DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メモリの確保や面を作った後で止まる
/// - 順序: 面を順に作り、全部つないでから番地を書く
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32, Links, u32, u32) -> Result<Reply, End>)]
fn create_chain(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, links: Links, backs: u32, out: u32) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::CreateSurface";
    let (plane, d3d) = match links {
        Links::Primary => (screen(super::needs::screen_size(ctx))?, false),
        Links::Offscreen { plane, d3d, memory: _, shape: _ } => (plane, d3d),
    };
    let count = backs.checked_add(1).ok_or(state("連鎖の面の数"))?;
    // 面を順に作る。画素は面ごとに確保する。
    let mut addrs = Vec::new();
    for position in 0..count {
        let reserved = PageLen::covering(plane.bytes()).ok_or(unsupported(API, DdrawCase::SurfaceZeroOrTooLarge))?;
        let base = super::needs::allocate_pixels(ctx, reserved)?;
        let role = match links {
            Links::Primary => Role::PrimaryChain { pixels: base.get(), reserved: reserved.get() },
            Links::Offscreen { memory, shape, plane: _, d3d: _ } => Role::Offscreen { pixels: base.get(), reserved: reserved.get(), memory, shape },
        };
        let chain = if position == 0 {
            Chain::Front { next: 0, backs }
        } else {
            Chain::Back { next: 0 }
        };
        addrs.push(new_surface(ctx, API, this, Made { role, plane, chain, d3d, zbuffer: false })?);
    }
    // 輪につなぐ: 先頭は最初の裏の面へ、裏の面は次へ、最後は先頭へ。
    let mut ring: Vec<u32> = addrs.clone();
    ring.rotate_left(1);
    for (addr, next) in addrs.iter().zip(ring.iter()) {
        let surface = surface_mut(ctx.dll_mut(), API, *addr)?;
        match &mut surface.chain {
            Chain::Front { next: n, backs: _ } | Chain::Back { next: n } => *n = *next,
            Chain::None => return Err(state("連鎖の面が連鎖を持たない")),
        }
    }
    if matches!(links, Links::Primary) {
        device_mut(ctx.dll_mut(), API, this)?.primary = addrs.first().copied();
    }
    let front = *addrs.first().ok_or(state("連鎖の先頭"))?;
    write_out(ctx, API, out, &front.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}


#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// システムメモリのオフスクリーン面 (幅 `width`・高さ `height`) を求める記述。
    fn offscreen(width: u32, height: u32) -> SurfaceDesc {
        let caps = Caps2 { caps: super::super::DDSCAPS_OFFSCREENPLAIN | super::super::DDSCAPS_SYSTEMMEMORY, ..Caps2::default() };
        SurfaceDesc { size: DESC_LEN, flags: DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT, width, height, caps, ..SurfaceDesc::default() }
    }

    proptest! {
        /// DDSCAPS2 の caps2・caps3・caps4 のどれかが 0 でなければ扱わない使い方で、
        /// dwTextureStage (DDSD_TEXTURESTAGE が無ければ読まない欄) は面を変えない。
        #[test]
        fn each_extra_caps_word_is_refused_and_the_texture_stage_is_ignored(which in 0usize..3, value in 1u32.., stage in any::<u32>(), width in 1u32..64, height in 1u32..64) {
            let mut desc = offscreen(width, height);
            match which {
                0 => desc.caps.caps2 = value,
                1 => desc.caps.caps3 = value,
                _ => desc.caps.caps4 = value,
            }
            prop_assert!(matches!(wanted(&desc), Err(End::Unsupported(_))));
            let staged = SurfaceDesc { texture_stage: stage, ..offscreen(width, height) };
            let Ok(Wanted::Offscreen { plane, memory: Memory::System, shape: Shape::Plain, d3d: false }) = wanted(&staged) else { return Err(TestCaseError::fail("面にならない")) };
            prop_assert_eq!((plane.width(), plane.height()), (width, height));
        }
    }
}
