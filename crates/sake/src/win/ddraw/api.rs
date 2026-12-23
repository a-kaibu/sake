//! ddraw の関数の表、オブジェクトを引くこと、DirectDraw の作る方法。版と問い合わせは [`super::ask`]、参照の数は [`super::refs`]。
//! 面・色表・クリッパの方法は [`super::surface`]、仮想関数の表は [`super::vtables`]。

use crate::win::cases::DdrawCase;
use crate::win::abi::{self, Guest};

use super::plane::Rect;
use super::ask::{direct_draw_create, direct_draw_create_ex};
use super::refs::{core_of, new_object, owned_by};
use super::{Clipper, Device, Entries, Kind, Palette, Surface};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::win::dsound::api::CLASS_E_NOAGGREGATION;
use crate::guest::{Va, host_len};
use crate::win::api::{Api, api, unsupported};
use crate::run::CodePage;
use crate::win::callback::{Arg, Callback, Then};
use crate::win::user32::Hwnd;
use crate::win::{Reply, state};

use super::vtables::{IDIRECTDRAWCLIPPER, IDIRECTDRAWPALETTE};
use super::query::surface_from_dc;

/// 実装している ddraw の関数。
pub static APIS: [Api; 5] = [
    api!(Ddraw, "DirectDrawEnumerateA", direct_draw_enumerate_a),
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

/// コードページ `page` の Windows の、最初の表示の装置の説明 (終わりの 0 を含む)。
///
/// # 契約
/// - 後: 1252 は英語、932 は日本語 @test(sake::guests ddenuma::the_default_host_matches_windows) @kani(ddraw_primary_description)
///
/// 篩型で絞らない: コードページのどちらでも (選ぶだけ)
#[flux_rs::spec(fn(CodePage) -> &[u8])]
pub(super) const fn primary_description(page: CodePage) -> &'static [u8] {
    match page {
        CodePage::Western => PRIMARY_ENGLISH,
        CodePage::Japanese => PRIMARY_JAPANESE,
    }
}

/// DirectDrawEnumerateA — 最初の表示の装置だけを呼び返しに渡す。
///
/// # 契約
/// - 拒む: なし
/// - 後: 呼び返しが NULL なら DDERR_INVALIDPARAMS。他は GUID に NULL、プロセスのコードページの言語の説明、名前 display、`context` で一度だけ呼び、その答えに関わらず DD_OK。最後のエラーは変えない @test(sake::guests ddenuma::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
fn direct_draw_enumerate_a(ctx: &mut Ctx<'_, '_, Ddraw>, (callback, context): (u32, u32)) -> Result<Reply, End> {
    if callback == 0 {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    }
    let description = primary_description(ctx.core().code_page);
    let args = vec![Arg::Value(0), Arg::Block(description.to_vec()), Arg::Block(PRIMARY_NAME.to_vec()), Arg::Value(context)];
    Ok(Reply::Call(Callback { target: callback, args, then: Then::Value(DD_OK) }))
}

pub(super) const DD_OK: u32 = 0;
pub(super) const E_NOTIMPL: u32 = 0x8000_4001;
/// 表示装置か表示の合成が、写すための面を作れない。
pub(super) const E_OUTOFMEMORY: u32 = 0x8007_000e;
pub(super) const E_INVALIDARG: u32 = 0x8007_0057;
pub(super) const DDERR_INVALIDPARAMS: u32 = 0x8007_0057;
/// 参照機に無い装置の GUID。
pub(super) const DDERR_INVALIDDIRECTDRAWGUID: u32 = 0x8876_0231;
pub(super) const DDERR_INVALIDRECT: u32 = 0x8876_0096;
pub(super) const DDERR_SURFACEBUSY: u32 = 0x8876_01AE;
pub(super) const DDERR_NOCOOPERATIVELEVELSET: u32 = 0x8876_00D4;
pub(super) const DDERR_NOEXCLUSIVEMODE: u32 = 0x8876_00E1;
pub(super) const DDERR_PRIMARYSURFACEALREADYEXISTS: u32 = 0x8876_0234;
pub(super) const DDERR_NOPALETTEATTACHED: u32 = 0x8876_023C;
pub(super) const DDERR_NOTLOCKED: u32 = 0x8876_0248;
pub(super) const DDERR_NOTFLIPPABLE: u32 = 0x8876_0246;
pub(super) const DDERR_NODC: u32 = 0x8876_024A;
pub(super) const DDERR_DCALREADYCREATED: u32 = 0x8876_026C;
pub(super) const DDERR_INVALIDCAPS: u32 = 0x8876_0064;
pub(super) const DDERR_INVALIDPIXELFORMAT: u32 = 0x8876_0091;

pub(super) const DDERR_NOTFOUND: u32 = 0x8876_00FF;
pub(super) const DDERR_MOREDATA: u32 = 0x8876_02B2;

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
/// 行の幅の欄が全体のバイト数である。
pub(super) const DDSD_LINEARSIZE: u32 = 0x8_0000;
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

pub(super) use super::desc::FX_LEN;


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
