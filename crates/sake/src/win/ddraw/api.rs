//! ddraw の関数の表 (`DirectDrawCreateEx`)、オブジェクトを引くことと参照の数、IDirectDraw7 の方法。
//! 面・色表・クリッパの方法は [`super::surface`]、仮想関数の表は [`super::vtables`]。

use crate::win::cases::DdrawCase;
use crate::win::abi::{self, Guest};
use kome::Resource;

use super::blit::{Format, Plane, Rect};
use super::faces::Faces;
use super::memory::{self, Memory, Named, Shape, Shaped};
use super::desc::{Caps2, Layout, PixelFormat, SurfaceDesc};
use super::{Chain, Clipper, Device, Kind, Object, Palette, Role, Surface};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::win::dsound::api::CLASS_E_NOAGGREGATION;
use crate::guest::{PageLen, Va, host_len};
use crate::win::api::{Api, api, unsupported};
use crate::run::CodePage;
use crate::win::callback::{Arg, Callback, Then};
use crate::win::ole32::com::{Interface, guid};
use crate::win::user32::Hwnd;
use crate::win::{Reply, state};

use super::legacy::direct_draw_create;
use super::vtables::{IDIRECTDRAW, IDIRECTDRAW7, IDIRECTDRAWCLIPPER, IDIRECTDRAWPALETTE, IDIRECTDRAWSURFACE7};
use super::surface::screen;

/// 実装している ddraw の関数。
pub static APIS: [Api; 4] = [
    api!(Ddraw, "DirectDrawEnumerateA", direct_draw_enumerate_a),
    api!(Ddraw, "DirectDrawCreate", direct_draw_create),
    api!(Ddraw, "DirectDrawCreateClipper", direct_draw_create_clipper),
    api!(Ddraw, "DirectDrawCreateEx", direct_draw_create_ex),
];

/// 最初の表示の装置の説明 (Windows 実機 guest/ddenuma.golden・ddenuma.ja-golden。日本語は CP932 の「プライマリ ディスプレイ ドライバー」)。
const PRIMARY_ENGLISH: &[u8] = b"Primary Display Driver\0";
const PRIMARY_JAPANESE: &[u8] = b"\x83\x76\x83\x89\x83\x43\x83\x7d\x83\x8a \x83\x66\x83\x42\x83\x58\x83\x76\x83\x8c\x83\x43 \x83\x68\x83\x89\x83\x43\x83\x6f\x81\x5b\0";
/// 最初の表示の装置の名前。
const PRIMARY_NAME: &[u8] = b"display\0";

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
pub(super) const DDPF_PALETTEINDEXED8: u32 = 0x20;
pub(super) const DDPF_RGB: u32 = 0x40;
pub(super) const DDPF_ALPHAPIXELS: u32 = 0x1;
pub(super) const DDLOCK_WAIT: u32 = 0x1;
pub(super) const DDLOCK_READONLY: u32 = 0x10;
pub(super) const DDLOCK_WRITEONLY: u32 = 0x20;
pub(super) const DDBLT_COLORFILL: u32 = 0x400;
pub(super) const DDBLT_KEYDEST: u32 = 0x2000;
pub(super) const DDBLT_KEYSRC: u32 = 0x8000;
pub(super) const DDERR_NOBLTHW: u32 = 0x8876_00dc;
pub(super) const DDERR_NOCOLORKEY: u32 = 0x8876_00d7;
pub(super) const DDERR_BLTFASTCANTCLIP: u32 = 0x8876_023e;
pub(super) const DDERR_NOCLIPLIST: u32 = 0x8876_00cd;
pub(super) const DDERR_NOCLIPPERATTACHED: u32 = 0x8876_0238;
pub(super) const DDBLT_WAIT: u32 = 0x0100_0000;
pub(super) const DDBLTFAST_DESTCOLORKEY: u32 = 0x2;
pub(super) const DDBLTFAST_SRCCOLORKEY: u32 = 0x1;
pub(super) const DDBLTFAST_WAIT: u32 = 0x10;
pub(super) const DDCKEY_SRCBLT: u32 = 0x8;
pub(super) const DDCKEY_DESTBLT: u32 = 0x2;
const DDPCAPS_4BIT: u32 = 0x1;
const DDPCAPS_8BITENTRIES: u32 = 0x2;
const DDPCAPS_8BIT: u32 = 0x4;
const DDPCAPS_INITIALIZE: u32 = 0x8;
const DDPCAPS_PRIMARYSURFACE: u32 = 0x10;
const DDPCAPS_ALLOW256: u32 = 0x40;
const DDPCAPS_1BIT: u32 = 0x100;
const DDPCAPS_2BIT: u32 = 0x200;
const DDPCAPS_ALPHA: u32 = 0x400;

pub(super) use super::desc::{DESC_LEN, FORMAT_LEN, FX_LEN};

const IID_IDIRECTDRAW7: [u8; 16] = guid(0x15E6_5EC0, 0x3B9C, 0x11D2, [0xB9, 0x2F, 0x00, 0x60, 0x97, 0x97, 0xEA, 0x5B]);
const IID_IDIRECTDRAW: [u8; 16] = guid(0x6C14_DB80, 0xA733, 0x11CE, [0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60]);
pub(super) const IID_IDIRECTDRAW4: [u8; 16] = guid(0x9C59_509A, 0x39BD, 0x11D1, [0x8C, 0x4A, 0x00, 0xC0, 0x4F, 0xD9, 0x30, 0xC5]);
pub(super) const IID_IDIRECTDRAW2: [u8; 16] = guid(0xB3A6_F3E0, 0x2B43, 0x11CF, [0xA2, 0xDE, 0x00, 0xAA, 0x00, 0xB9, 0x33, 0x56]);
const E_NOINTERFACE_DD: u32 = 0x8000_4002;
const IID_IDIRECT3D7: [u8; 16] = guid(0xF504_9E77, 0x4861, 0x11D2, [0xA4, 0x07, 0x00, 0xA0, 0xC9, 0x06, 0x29, 0xA8]);
const IID_IDIRECT3DDEVICE7: [u8; 16] = guid(0xF504_9E79, 0x4861, 0x11D2, [0xA4, 0x07, 0x00, 0xA0, 0xC9, 0x06, 0x29, 0xA8]);
const IID_IDIRECT3DVERTEXBUFFER7: [u8; 16] = guid(0xF504_9E7D, 0x4861, 0x11D2, [0xA4, 0x07, 0x00, 0xA0, 0xC9, 0x06, 0x29, 0xA8]);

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

/// 新しい COM の区画を作る。
///
/// # 契約
/// - 拒む: COM の区画を作れなければ `End` (尽きれば `Limit`)
/// - 後: `interface` の区画を作り、参照 1 の `kind` のオブジェクトとして、作った順の番号を付けて覚え、その番地を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる。オブジェクトは覚えない
/// - 順序: 区画を作ってからオブジェクトを覚える
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &Interface, Kind) -> Result<u32, End>)]
pub(super) fn new_object(ctx: &mut Ctx<'_, '_, Ddraw>, interface: &'static Interface, kind: Kind) -> Result<u32, End> {
    let addr = ctx.com_object(interface)?;
    let ddraw = ctx.dll_mut();
    let serial = ddraw.made;
    ddraw.made = serial.saturating_add(1);
    ddraw.objects.insert(addr, Object { refs: 1, kind, serial });
    Ok(addr)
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
/// - 拒む: DirectDraw のオブジェクトでないか、DirectDraw 本体でなければ `End`
/// - 後: その DirectDraw 本体の状態
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Ddraw, &str, u32) -> Result<&Device, End>)]
pub(super) fn device<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Device, End> {
    let Kind::Device(device) = kind(ddraw, api, this)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    Ok(device)
}

/// # 契約
/// - 拒む: DirectDraw のオブジェクトでないか、DirectDraw 本体でなければ `End`
/// - 後: その DirectDraw 本体の状態を書き換えられる形で返す (自らは変えない)
/// - 変える: ddraw
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Device, End>)]
pub(super) fn device_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Device, End> {
    let Kind::Device(device) = kind_mut(ddraw, api, this)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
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
    let Kind::Surface(surface) = kind(ddraw, api, this)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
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
    let Kind::Surface(surface) = kind_mut(ddraw, api, this)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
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

/// 作った DirectDraw の子の数を一つ増やす。
///
/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`。子の数があふれれば `Limit(Objects)`
/// - 後: DirectDraw 本体の子の数を一つ増やした
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<(), End>)]
pub(super) fn adopt(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32) -> Result<(), End> {
    let device = device_mut(ctx.dll_mut(), api, this)?;
    device.children = device.children.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
    Ok(())
}

/// 方法の名前 (扱わない使い方の報告に使う)。
///
/// # 契約
/// - 後: オブジェクトの種類のインターフェイスの AddRef (`add`) か Release の名前
const fn method_name(kind: &Kind, add: bool) -> &'static str {
    match (kind, add) {
        (Kind::Device(_), true) => "IDirectDraw7::AddRef",
        (Kind::Device(_), false) => "IDirectDraw7::Release",
        (Kind::Legacy { .. }, true) => "IDirectDraw::AddRef",
        (Kind::Legacy { .. }, false) => "IDirectDraw::Release",
        (Kind::LegacyVersioned { version: 4, .. }, true) => "IDirectDraw4::AddRef",
        (Kind::LegacyVersioned { version: 4, .. }, false) => "IDirectDraw4::Release",
        (Kind::LegacyVersioned { .. }, true) => "IDirectDraw2::AddRef",
        (Kind::LegacyVersioned { .. }, false) => "IDirectDraw2::Release",
        (Kind::Surface(_), true) => "IDirectDrawSurface7::AddRef",
        (Kind::Surface(_), false) => "IDirectDrawSurface7::Release",
        (Kind::Palette(_), true) => "IDirectDrawPalette::AddRef",
        (Kind::Palette(_), false) => "IDirectDrawPalette::Release",
        (Kind::Clipper(_), true) => "IDirectDrawClipper::AddRef",
        (Kind::Clipper(_), false) => "IDirectDrawClipper::Release",
        (Kind::D3d7 { .. }, true) => "IDirect3D7::AddRef",
        (Kind::D3d7 { .. }, false) => "IDirect3D7::Release",
        (Kind::Device7(_), true) => "IDirect3DDevice7::AddRef",
        (Kind::Device7(_), false) => "IDirect3DDevice7::Release",
        (Kind::VertexBuffer7(_), true) => "IDirect3DVertexBuffer7::AddRef",
        (Kind::VertexBuffer7(_), false) => "IDirect3DVertexBuffer7::Release",
    }
}

/// # 契約
/// - 拒む: DirectDraw のオブジェクトでなければ `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: 参照を一つ増やし、増やした後の数を返す
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32,)) -> Result<Reply, End>)]
pub(super) fn add_ref(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (u32,)) -> Result<Reply, End> {
    let api = add_ref_name(ctx.dll(), this);
    Ok(Reply::Return(retain(ctx, api, this)?))
}

/// `this` の AddRef を報告するときの名前。オブジェクトでなければ [`ANY_ADD_REF`]。
///
/// # 契約
/// - 拒む: なし
/// - 後: オブジェクトの種類の AddRef の名前
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Ddraw, u32) -> &str)]
fn add_ref_name(ddraw: &Ddraw, this: u32) -> &'static str {
    ddraw.objects.get(&this).map_or(ANY_ADD_REF, |object| method_name(&object.kind, true))
}

/// オブジェクトでないポインタの AddRef・Release を報告するときの名前。
const ANY_ADD_REF: &str = "IDirectDraw7::AddRef";
const ANY_RELEASE: &str = "IDirectDraw7::Release";

/// 参照を一つ増やす。増やした後の数を返す。
///
/// # 契約
/// - 拒む: DirectDraw のオブジェクトでなければ `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: 参照を一つ増やし、増やした後の数を返す
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<u32, End>)]
pub(super) fn retain(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32) -> Result<u32, End> {
    let refs = retained(ctx.dll(), api, this)?;
    set_refs(ctx.dll_mut(), this, refs);
    Ok(refs)
}

/// 既にあるオブジェクト `object` をゲストへ渡す: 参照を一つ増やしてから番地を `out` へ書く (受け取った側が Release する COM の決まり)。
///
/// # 契約
/// - 拒む: DirectDraw のオブジェクトでないか書けない出力先なら `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: 参照が一つ増え、`out` に番地がある @test(sake::guests ddclipfree::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後の書き込みで止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32) -> Result<(), End>)]
pub(super) fn lend(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, out: u32, object: u32) -> Result<(), End> {
    retain(ctx, api, object)?;
    write_out(ctx, api, out, &object.to_le_bytes())
}

/// 参照を一つ増やした後の数 (まだ書かない)。
///
/// # 契約
/// - 拒む: DirectDraw のオブジェクトでなければ `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: 今の参照の数に 1 を足した数
///
/// 篩型で絞らない: 参照の数はゲストの AddRef の回数で決まり、u32 の全ての値をとる (あふれは `Limit` で拒む)
#[flux_rs::sig(fn(&Ddraw, &str, u32) -> Result<u32, End>)]
pub(super) fn retained(ddraw: &Ddraw, api: &'static str, this: u32) -> Result<u32, End> {
    let object = ddraw.objects.get(&this).ok_or(unsupported(api, DdrawCase::NotDirectDrawObject))?;
    lent(object.refs).ok_or(End::Limit(Resource::Objects))
}

/// 参照の数 `refs` のオブジェクトを一度渡した後の参照の数。
///
/// # 契約
/// - 拒む: 数があふれるなら `None`
/// - 後: 一つ多い数 @kani(ddraw_lending_adds_one_reference)
///
/// 篩型で絞らない: 参照の数はゲストの AddRef の回数で決まり、u32 の全ての値をとる (あふれは拒む)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
pub(super) const fn lent(refs: u32) -> Option<u32> {
    refs.checked_add(1)
}

/// [`retained`] で確かめた参照の数を書く (確かめた後なので失敗しない)。
///
/// # 契約
/// - 後: オブジェクト `this` があれば参照の数が `refs`
/// - 変える: ddraw
///
/// 篩型で絞らない: 参照の数はゲストの AddRef の回数で決まり、u32 の全ての値をとる
#[flux_rs::sig(fn(&mut Ddraw, u32, u32))]
pub(super) fn set_refs(ddraw: &mut Ddraw, this: u32, refs: u32) {
    if let Some(object) = ddraw.objects.get_mut(&this) {
        object.refs = refs;
    }
}

/// # 契約
/// - 拒む: DirectDraw のオブジェクトでなければ `End`。壊すときは `drop_ref` に従う
/// - 後: 参照を一つ減らし、残りの数を返す。0 になれば壊す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `drop_ref` に従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32,)) -> Result<Reply, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (u32,)) -> Result<Reply, End> {
    if !ctx.dll().objects.contains_key(&this) {
        return Err(unsupported(ANY_RELEASE, DdrawCase::NotDirectDrawObject));
    }
    Ok(Reply::Return(drop_ref(ctx, this)?))
}

/// 参照を一つ減らし、0 になったら壊す。残りの数を返す。
///
/// # 契約
/// - 拒む: オブジェクトが無いか参照が 0 なら `End` (内部の不変条件の違反)。子か古いインターフェイスが残る DirectDraw 本体、Lock したままの面を壊すなら `End`
/// - 後: 参照が残れば数を減らして返す。0 になれば、オブジェクトを外し、古いインターフェイスなら本体の印を外し、面なら付けた色表とクリッパの参照を減らして主面の印を外すか画素のメモリを解放し、面・色表・クリッパなら本体の子の数を減らして、COM の区画を解放し 0 を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを外した後で、付けたものの解放やメモリの解放が止まる
/// - 順序: オブジェクトを外してから、付けたものの参照を減らし、メモリを解放し、子の数を減らし、最後に区画を解放する
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32) -> Result<u32, End>)]
pub(super) fn drop_ref(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32) -> Result<u32, End> {
    // 実機: 本体の参照が尽きる時、本体の持つ IDirect3D7 の参照を先に手放す (d3dver.golden の dd7-rel=0)。
    // 手放すと子の数も減るので、あとの検査はその結果で進む。
    if let Some(object) = ctx.dll().objects.get(&this)
        && object.refs == 1
        && let Kind::Device(device) = &object.kind
        && let Some(d3d) = device.d3d
    {
        drop_ref(ctx, d3d)?;
    }
    let object = ctx.dll_mut().objects.get_mut(&this).ok_or(state("DirectDraw のオブジェクトが無い"))?;
    let refs = object.refs.checked_sub(1).ok_or(state("参照の数が 0 のオブジェクト"))?;
    if refs > 0 {
        object.refs = refs;
        return Ok(refs);
    }
    let api = method_name(&object.kind, false);
    match &object.kind {
        // 実機: 古いインターフェイスの残る本体は、v7 の参照が尽きても状態を残す
        // (ddlegacy.golden — qi-v7-rel で 0 を返すが、古い方はその後も動く)。
        Kind::Device(device) if device.legacy.is_some() && device.children == 0 => {
            object.refs = 0;
            return Ok(0);
        }
        Kind::Device(device) if device.children > 0 || device.legacy.is_some() => {
            return Err(unsupported(api, DdrawCase::ReleaseWithLiveChildren));
        }
        Kind::Device(_) | Kind::Legacy { .. } | Kind::LegacyVersioned { .. } | Kind::Surface(_) | Kind::Palette(_) | Kind::Clipper(_) | Kind::D3d7 { .. } | Kind::Device7(_) | Kind::VertexBuffer7(_) => {}
    }
    let removed = ctx.dll_mut().objects.remove(&this).ok_or(state("DirectDraw のオブジェクトが無い"))?;
    match removed.kind {
        Kind::Legacy { device } => device_mut(ctx.dll_mut(), api, device)?.legacy = None,
        // 版のある古いインターフェイスと DirectDrawCreateClipper のクリッパは本体と結ばない — 戻す場所が無い。
        Kind::Device(_) | Kind::LegacyVersioned { .. } | Kind::Clipper(Clipper { device: None, hwnd: _, rects: _ }) => {}
        Kind::Surface(surface) => {
            for attached in [surface.palette, surface.clipper].into_iter().flatten() {
                drop_ref(ctx, attached)?;
            }
            match surface.role {
                Role::Primary => device_mut(ctx.dll_mut(), api, surface.device)?.primary = None,
                Role::PrimaryChain { pixels, reserved: _ } => {
                    super::needs::release_pixels(ctx, Va::new(pixels))?;
                    if device(ctx.dll(), api, surface.device)?.primary == Some(this) {
                        device_mut(ctx.dll_mut(), api, surface.device)?.primary = None;
                    }
                }
                Role::Offscreen { pixels, .. } => {
                    if surface.owns_backing {
                        super::needs::release_pixels(ctx, Va::new(pixels))?;
                    }
                }
            }
            orphan(ctx, api, surface.device)?;
        }
        Kind::Palette(Palette { device, caps: _, entries: _ }) | Kind::Clipper(Clipper { device: Some(device), hwnd: _, rects: _ }) => orphan(ctx, api, device)?,
        Kind::D3d7 { device } => {
            device_mut(ctx.dll_mut(), api, device)?.d3d = None;
            orphan(ctx, api, device)?;
        }
        Kind::Device7(device7) => {
            // 実機: 装置を解放しても IDirect3D7 の参照は減らない (d3d7dev.golden — 装置を全部解放した後でも
            // d7-addref は 3 を返す)。装置の作成で増えた参照はそのまま残る。
            let device = device7.device;
            let surface = device7.surface;
            if let Some(vb) = device7.vertex_buffer {
                drop_ref(ctx, vb)?;
            }
            drop_ref(ctx, surface)?;
            orphan(ctx, api, device)?;
        }
        Kind::VertexBuffer7(vb) => {
            super::needs::release_pixels(ctx, Va::new(vb.memory))?;
            orphan(ctx, api, vb.device)?;
        }
    }
    ctx.free_com_object(this)?;
    Ok(0)
}

/// 作った DirectDraw の子の数を一つ減らす。
///
/// # 契約
/// - 拒む: DirectDraw 本体でないか、子の数が 0 なら `End` (内部の不変条件の違反)
/// - 後: DirectDraw 本体の子の数を一つ減らした
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<(), End>)]
fn orphan(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32) -> Result<(), End> {
    let device = device_mut(ctx.dll_mut(), api, this)?;
    device.children = device.children.checked_sub(1).ok_or(state("DirectDraw の子の数"))?;
    Ok(())
}

/// # 契約
/// - 拒む: 既定以外の表示装置、集約、読めない IID、書けない出力先なら `End`。IDirectDraw7 でない IID は E_INVALIDARG
/// - 後: 新しい DirectDraw 本体を作り、その番地を書いて DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 本体を作った後で書けずに止まる
/// - 順序: 本体を作ってから番地を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn direct_draw_create_ex(ctx: &mut Ctx<'_, '_, Ddraw>, (driver, out, iid, outer): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "DirectDrawCreateEx";
    if driver != 0 {
        return Err(unsupported(API, DdrawCase::OtherDisplayDevice));
    }
    if outer != 0 {
        return Err(unsupported(API, DdrawCase::Aggregation));
    }
    if read_in(ctx, API, iid, 16)? != IID_IDIRECTDRAW7 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let addr = new_object(ctx, &IDIRECTDRAW7, Kind::Device(Device::default()))?;
    write_out(ctx, API, out, &addr.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でない、IDirectDraw7・IDirectDraw 以外、二度目の IDirectDraw、読めない IID か書けない出力先なら `End`
/// - 後: IDirectDraw7 なら参照を増やして自らを、IDirectDraw なら古いインターフェイスを作って本体に覚え、その番地を書いて DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やすか作った後で書けずに止まる
/// - 順序: 参照を増やすか作ってから番地を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn query_interface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, iid, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::QueryInterface";
    // 実機: IDirect3D7 に IID_IDirect3D7 を問い合わせると同じオブジェクトの参照を増やして返す
    // (d3d7dev.golden の d7-qi-self・d7-qi-same・d7-qi-release)。
    if matches!(ctx.dll().objects.get(&this).map(|object| &object.kind), Some(Kind::D3d7 { .. })) {
        let wanted = read_in(ctx, API, iid, 16)?;
        if wanted != IID_IDIRECT3D7 {
            return Err(unsupported(API, DdrawCase::D3d7OtherInterface));
        }
        lend(ctx, API, out, this)?;
        return Ok(Reply::Return(DD_OK));
    }
    // 実機: 装置に IID_IDirect3DDevice7 を問い合わせると同じオブジェクトを返し、
    // 未知の IID は E_NOINTERFACE (d3d7misc.golden の qidev・qiunk)
    if matches!(ctx.dll().objects.get(&this).map(|object| &object.kind), Some(Kind::Device7(_))) {
        const E_NOINTERFACE: u32 = 0x8000_4002;
        let wanted = read_in(ctx, API, iid, 16)?;
        if wanted != IID_IDIRECT3DDEVICE7 {
            return Ok(Reply::Return(E_NOINTERFACE));
        }
        lend(ctx, API, out, this)?;
        return Ok(Reply::Return(DD_OK));
    }
    // 実機: 頂点バッファに IID_IDirect3DVertexBuffer7 を問い合わせると同じオブジェクトを返し、
    // 装置や未知の IID は E_NOINTERFACE (d3d7load.golden の vbqi-self/dev/bogus)
    if matches!(ctx.dll().objects.get(&this).map(|object| &object.kind), Some(Kind::VertexBuffer7(_))) {
        const E_NOINTERFACE: u32 = 0x8000_4002;
        let wanted = read_in(ctx, API, iid, 16)?;
        if wanted != IID_IDIRECT3DVERTEXBUFFER7 {
            return Ok(Reply::Return(E_NOINTERFACE));
        }
        lend(ctx, API, out, this)?;
        return Ok(Reply::Return(DD_OK));
    }
    let legacy = device(ctx.dll(), API, this)?.legacy;
    let wanted = read_in(ctx, API, iid, 16)?;
    let addr = if wanted == IID_IDIRECTDRAW7 {
        retain(ctx, API, this)?;
        this
    } else if wanted == IID_IDIRECTDRAW {
        if legacy.is_some() {
            return Err(unsupported(API, DdrawCase::OldDirectDrawQueriedTwice));
        }
        let addr = new_object(ctx, &IDIRECTDRAW, Kind::Legacy { device: this })?;
        device_mut(ctx.dll_mut(), API, this)?.legacy = Some(addr);
        addr
    } else if wanted == IID_IDIRECT3D7 {
        if device(ctx.dll(), API, this)?.d3d.is_some() {
            return Err(unsupported(API, DdrawCase::D3d7QueriedTwice));
        }
        let addr = new_object(ctx, &super::vtables::IDIRECT3D7, Kind::D3d7 { device: this })?;
        // 実機: 本体は IDirect3D7 の参照を一つ持つ — 利用者の参照が尽きても 1 で残り、
        // 本体が壊れる時に手放す (d3dver.golden の d3d7-rel=1)。
        retain(ctx, API, addr)?;
        let device = device_mut(ctx.dll_mut(), API, this)?;
        device.d3d = Some(addr);
        device.children = device.children.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
        addr
    } else if wanted == IID_IDIRECTDRAW4 {
        // 実機: v7 の本体に v4 を問い合わせると通る (ddver.golden の dd7-qi-dd4)。
        new_object(ctx, &super::vtables::IDIRECTDRAW4, Kind::LegacyVersioned { device: this, version: 4 })?
    } else if wanted == IID_IDIRECTDRAW2 {
        // 実機: v7 の本体に v2 を問い合わせると通る (ddver.golden の dd7-qi-dd2)。
        new_object(ctx, &super::vtables::IDIRECTDRAW2, Kind::LegacyVersioned { device: this, version: 2 })?
    } else {
        // 実機: 未知の IID は E_NOINTERFACE (ddver.golden の dd7-qi-bogus・dd4-qi-bogus)。
        return Ok(Reply::Return(E_NOINTERFACE_DD));
    };
    write_out(ctx, API, out, &addr.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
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
/// - 後: ウィンドウを決めていないクリッパを作って本体の子に数え、その番地を書いて DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
/// - 順序: 作ってから子に数え、番地を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_clipper(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, out, outer): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::CreateClipper";
    device(ctx.dll(), API, this)?;
    if flags != 0 || outer != 0 {
        return Err(unsupported(API, DdrawCase::OtherFlagsOrAggregation));
    }
    let addr = new_object(ctx, &IDIRECTDRAWCLIPPER, Kind::Clipper(Clipper { device: Some(this), hwnd: None, rects: None }))?;
    adopt(ctx, API, this)?;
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
    let addr = new_object(ctx, &IDIRECTDRAWCLIPPER, Kind::Clipper(Clipper { device: None, hwnd: None, rects: None }))?;
    write_out(ctx, API, out, &addr.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でない、知らないフラグか集約、読めない色、書けない出力先なら `End`。区画が尽きれば `Limit`。
///   深さが 1 つでない、PRIMARY、8 ビット以外の ALLOW256、8 ビットの 8BITENTRIES なら DDERR_INVALIDPARAMS
/// - 後: 深さに応じた色数を読んだ色表を作って本体の子に数え、その番地を書いて DD_OK。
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
    let bytes = read_in(ctx, API, entries, colors.wrapping_mul(4))?;
    let mut entries = bytes.as_chunks::<4>().0.to_vec();
    // 実機: 8 ビットで ALLOW256 でなければ最初は黒・最後は白に強制される。
    if flags & DDPCAPS_8BIT != 0 && flags & DDPCAPS_ALLOW256 == 0 {
        if let Some(first) = entries.first_mut() {
            *first = [0, 0, 0, first[3]];
        }
        if let Some(last) = entries.last_mut() {
            *last = [0xFF, 0xFF, 0xFF, last[3]];
        }
    }
    // 実機 (ddpal.golden): GetCaps は INITIALIZE と ALPHA を落とす。作るときに落としておく。
    let caps = flags & !(DDPCAPS_INITIALIZE | DDPCAPS_ALPHA);
    let addr = new_object(ctx, &IDIRECTDRAWPALETTE, Kind::Palette(Palette { device: this, caps, entries }))?;
    adopt(ctx, API, this)?;
    write_out(ctx, API, out, &addr.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// CreateSurface の DDSURFACEDESC2 が求める面。
enum Wanted {
    Primary,
    Offscreen { plane: Plane, memory: Memory, shape: Shape, d3d: bool },
    /// Flip の連鎖 (先頭と `backs` 個の裏の面)。主面の連鎖は大きさを持たない。
    Chain { plane: Option<Plane>, backs: u32, primary: bool, video: bool },
    /// 面の種類の無い連鎖か、ビデオメモリとシステムメモリの両方の面 (実機: DDERR_INVALIDCAPS)。
    InvalidCaps,
    /// z の面でない形式の指定 (実機: E_INVALIDARG)。
    InvalidParams,
    /// 深度の面 (16 ビット — 記憶は Rgb565 の並びを借りる)。
    Zbuffer { plane: Plane, video: bool },
}

/// DDSURFACEDESC2 を読んで、作る面を決める。
///
/// # 契約
/// - 拒む: caps2・caps3・caps4 がある、主面とオフスクリーン面以外のフラグか性質、32 ビットの RGB と 8 ビットの色表以外の形式、0 か大きすぎる大きさなら `End`
/// - 後: 主面か、大きさと形式の並びとビデオメモリかのオフスクリーン面 (形式を指定しなければ 32 ビット)。オフスクリーンの面の両方のメモリの指定は `InvalidCaps` @test(sake::guests ddvideo::the_default_host_matches_windows)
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
            return Ok(Wanted::InvalidParams);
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
        // 実機: 面の種類 (主面・オフスクリーン・テクスチャ) が無いか DDSCAPS_3DDEVICE だけなら DDERR_INVALIDCAPS。
        let primary = caps & super::DDSCAPS_PRIMARYSURFACE != 0;
        let typed = primary || caps & (super::DDSCAPS_OFFSCREENPLAIN | super::DDSCAPS_TEXTURE) != 0;
        if !typed {
            return Ok(Wanted::InvalidCaps);
        }
        let video = caps & super::DDSCAPS_SYSTEMMEMORY == 0;
        if primary {
            if flags != DDSD_CAPS | DDSD_BACKBUFFERCOUNT {
                return Err(unsupported(API, DdrawCase::OtherPrimaryChainFlags));
            }
            return Ok(Wanted::Chain { plane: None, backs: desc.back_buffers, primary: true, video });
        }
        let sized = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_BACKBUFFERCOUNT;
        if flags != sized && flags != sized | DDSD_PIXELFORMAT {
            return Err(unsupported(API, DdrawCase::OtherChainFlags));
        }
        if caps & !(super::DDSCAPS_FLIP | super::DDSCAPS_COMPLEX | super::DDSCAPS_OFFSCREENPLAIN | super::DDSCAPS_TEXTURE | super::DDSCAPS_3DDEVICE | super::DDSCAPS_SYSTEMMEMORY | super::DDSCAPS_VIDEOMEMORY) != 0 {
            return Err(unsupported(API, DdrawCase::UnknownChainCaps));
        }
        let format = if flags & DDSD_PIXELFORMAT == 0 {
            Format::Rgb32
        } else {
            requested_format(desc.format).ok_or(unsupported(API, DdrawCase::OtherPixelFormat))?
        };
        let plane = plane_for(desc.width, desc.height, format, video).ok_or(unsupported(API, DdrawCase::SurfaceZeroOrTooLarge))?;
        return Ok(Wanted::Chain { plane: Some(plane), backs: desc.back_buffers, primary: false, video });
    }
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
        requested_format(desc.format).ok_or(unsupported(API, DdrawCase::OtherPixelFormat))?
    };
    let plane = plane_for(desc.width, desc.height, format, video).ok_or(unsupported(API, DdrawCase::SurfaceZeroOrTooLarge))?;
    Ok(Wanted::Offscreen { plane, memory, shape, d3d })
}

/// # 契約
/// - 拒む: DirectDraw 本体でない、集約、DDSURFACEDESC2 でない大きさ、`wanted` の拒む記述、読めない記述か書けない出力先なら `End`。場所が尽きれば `Limit`。協調レベルを決める前の面は DDERR_NOCOOPERATIVELEVELSET、二つ目の主面は DDERR_PRIMARYSURFACEALREADYEXISTS
/// - 後: 主面なら画面の大きさの面、オフスクリーンならページへ揃えた読み書きできるメモリを確保した面を作り、本体の子に数えて (主面なら本体に覚えて)、その番地を書いて DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記述を読むために借りるか、メモリを確保した後や面を作った後で止まる
/// - 順序: メモリを確保してから面を作り、子に数えて、主面を覚え、番地を書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_surface(ctx: &mut Ctx<'_, '_, Ddraw>, (this, desc, out, outer): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::CreateSurface";
    device(ctx.dll(), API, this)?;
    if outer != 0 {
        return Err(unsupported(API, DdrawCase::Aggregation));
    }
    if read_word(ctx, API, desc)? != DESC_LEN {
        return Err(unsupported(API, DdrawCase::SurfaceDesc2WrongSize));
    }
    let bytes = read_in(ctx, API, desc, DESC_LEN)?;
    let parsed = SurfaceDesc::read(&bytes)?;
    create_surface_inner(ctx, API, this, &parsed, out, (&IDIRECTDRAWSURFACE7, Faces::Seventh))
}

/// 作る面に求められた DDPIXELFORMAT の形式。32 ビットの RGB (α のマスクは 0 か上の 8 ビット)、16 ビットの 5-6-5、
/// 8 ビットの色表のほかは `None`。
///
/// # 契約
/// - 拒む: 扱う形式でなければ `None` @test(sake::ddraw ddraw::the_ddraw_scenario_matches_windows)
/// - 後: 大きさ・旗・ビット数・マスクの合う形式 @test(sake::ddraw ddraw::the_ddraw_scenario_matches_windows)
fn requested_format(PixelFormat { size, flags, four_cc, bits, masks }: PixelFormat) -> Option<Format> {
    if size != FORMAT_LEN || four_cc != 0 {
        return None;
    }
    let rgb = |format: Format, alpha: u32| {
        let [red, green, blue] = format.mask_words();
        [red, green, blue, alpha]
    };
    match (flags, bits) {
        (DDPF_RGB, 32) if masks == rgb(Format::Rgb32, 0) => Some(Format::Rgb32),
        (flags, 32) if flags == DDPF_RGB | DDPF_ALPHAPIXELS && masks == rgb(Format::Rgb32, 0xFF00_0000) => Some(Format::Rgb32),
        (DDPF_RGB, 16) if masks == rgb(Format::Rgb565, 0) => Some(Format::Rgb565),
        (flags, 8) if flags == DDPF_RGB | DDPF_PALETTEINDEXED8 && masks == [0; 4] => Some(Format::Indexed8),
        _other => None,
    }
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

/// 面を作る本体 — DirectDraw の新しさ (v1・v7) で共用。記述は読み終わった形で受け取り、
/// 作る面の vtable を `vtable`、ゲストに渡す版を `faces` で選ぶ。
///
/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`。場所が尽きれば `Limit`
/// - 後: `wanted` の規則で面を作り、その番地を書いて DD_OK。失敗はそれぞれのエラー
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メモリを確保した後や面を作った後で止まる
/// - 順序: メモリを確保してから面を作り、子に数え、主面を覚え、番地を書く
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, &SurfaceDesc, u32, (&crate::win::ole32::com::Interface, Faces)) -> Result<Reply, End>)]
pub(super) fn create_surface_inner(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, parsed: &SurfaceDesc, out: u32, (vtable, faces): (&'static crate::win::ole32::com::Interface, Faces)) -> Result<Reply, End> {
    let Device { level, primary, legacy: _, d3d: _, children: _, exclusive, mode: _ } = *device(ctx.dll(), api, this)?;
    match wanted(parsed)? {
        Wanted::InvalidCaps => {
            write_out(ctx, api, out, &[0; 4])?;
            Ok(Reply::Return(DDERR_INVALIDCAPS))
        }
        Wanted::InvalidParams => Ok(Reply::Return(E_INVALIDARG_SURFACE)),
        Wanted::Chain { plane, backs, primary: chain_primary, video } => {
            if level.is_none() {
                return Ok(Reply::Return(DDERR_NOCOOPERATIVELEVELSET));
            }
            // 実機: 主面の連鎖は排他レベルでだけ作れる (レベルの検査は主面の有無の検査より先)。
            if chain_primary && !exclusive {
                return Ok(Reply::Return(DDERR_NOEXCLUSIVEMODE));
            }
            if chain_primary && primary.is_some() {
                return Ok(Reply::Return(DDERR_PRIMARYSURFACEALREADYEXISTS));
            }
            let plane = match plane {
                Some(plane) => plane,
                None => screen(super::needs::screen_size(ctx))?,
            };
            create_chain(ctx, this, ChainSpec { plane, backs, primary: chain_primary, video, faces }, out)
        }
        wanted @ (Wanted::Primary | Wanted::Offscreen { .. } | Wanted::Zbuffer { .. }) => {
            let surface = match wanted {
                Wanted::Primary => {
                    if level.is_none() {
                        return Ok(Reply::Return(DDERR_NOCOOPERATIVELEVELSET));
                    }
                    if primary.is_some() {
                        return Ok(Reply::Return(DDERR_PRIMARYSURFACEALREADYEXISTS));
                    }
                    let plane = screen(super::needs::screen_size(ctx))?;
                    Surface { device: this, uniqueness: 1, private_data: std::collections::BTreeMap::new(), role: Role::Primary, plane, locks: Vec::new(), key: None, palette: None, clipper: None, chain: Chain::None, dc: None, d3d: false, zbuffer: false, zbuf: None, owns_backing: true, faces }
                }
                Wanted::Offscreen { plane, memory, shape, d3d } => {
                    // 実機: 協調レベルを決める前のオフスクリーン面も DDERR_NOCOOPERATIVELEVELSET (d3d7dev.golden の surface-nocoop)。
                    if level.is_none() {
                        return Ok(Reply::Return(DDERR_NOCOOPERATIVELEVELSET));
                    }
                    let reserved = PageLen::covering(plane.bytes()).ok_or(unsupported(api, DdrawCase::SurfaceZeroOrTooLarge))?;
                    let base = super::needs::allocate_pixels(ctx, reserved)?;
                    Surface { device: this, uniqueness: 1, private_data: std::collections::BTreeMap::new(), role: Role::Offscreen { pixels: base.get(), reserved: reserved.get(), memory, shape }, plane, locks: Vec::new(), key: None, palette: None, clipper: None, chain: Chain::None, dc: None, d3d, zbuffer: false, zbuf: None, owns_backing: true, faces }
                }
                Wanted::Zbuffer { plane, video } => {
                    if level.is_none() {
                        return Ok(Reply::Return(DDERR_NOCOOPERATIVELEVELSET));
                    }
                    let reserved = PageLen::covering(plane.bytes()).ok_or(unsupported(api, DdrawCase::SurfaceZeroOrTooLarge))?;
                    let base = super::needs::allocate_pixels(ctx, reserved)?;
                    Surface { device: this, uniqueness: 1, private_data: std::collections::BTreeMap::new(), role: Role::Offscreen { pixels: base.get(), reserved: reserved.get(), memory: Memory::of(video), shape: Shape::Plain }, plane, locks: Vec::new(), key: None, palette: None, clipper: None, chain: Chain::None, dc: None, d3d: false, zbuffer: true, zbuf: None, owns_backing: true, faces }
                }
                Wanted::Chain { .. } | Wanted::InvalidCaps | Wanted::InvalidParams => return Err(state("連鎖は先に捌いた")),
            };
            let is_primary = surface.role == Role::Primary;
            let addr = new_object(ctx, vtable, Kind::Surface(surface))?;
            adopt(ctx, api, this)?;
            if is_primary {
                device_mut(ctx.dll_mut(), api, this)?.primary = Some(addr);
            }
            write_out(ctx, api, out, &addr.to_le_bytes())?;
            Ok(Reply::Return(DD_OK))
        }
    }
}

/// 連鎖の面の作り方 (create_chain の引数をまとめる)。
struct ChainSpec {
    plane: Plane,
    backs: u32,
    primary: bool,
    video: bool,
    faces: Faces,
}

/// Flip の連鎖を作る: 先頭と `backs` 個の裏の面を輪につなぎ、それぞれ画素のメモリを持たせる。
///
/// # 契約
/// - 拒む: メモリを確保できなければ `Limit`。輪の大きさが表せなければ `End` (内部の不変条件の違反)
/// - 後: 先頭 (主面の連鎖なら連鎖の主面) と裏の面を作り、輪の順につないで本体の子に数え、先頭の番地を書いて DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メモリの確保や面を作った後で止まる
/// - 順序: 面を順に作り、全部つないでから番地を書く
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32, ChainSpec, u32) -> Result<Reply, End>)]
fn create_chain(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, spec: ChainSpec, out: u32) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::CreateSurface";
    let ChainSpec { plane, backs, primary, video, faces } = spec;
    let count = backs.checked_add(1).ok_or(state("連鎖の面の数"))?;
    // 面を順に作る。画素は面ごとに確保する。
    let mut addrs = Vec::new();
    for position in 0..count {
        let reserved = PageLen::covering(plane.bytes()).ok_or(unsupported(API, DdrawCase::SurfaceZeroOrTooLarge))?;
        let base = super::needs::allocate_pixels(ctx, reserved)?;
        let role = if primary {
            Role::PrimaryChain { pixels: base.get(), reserved: reserved.get() }
        } else {
            Role::Offscreen { pixels: base.get(), reserved: reserved.get(), memory: Memory::of(video), shape: Shape::Plain }
        };
        let chain = if position == 0 {
            Chain::Front { next: 0, backs }
        } else {
            Chain::Back { next: 0 }
        };
        let surface = Surface { device: this, uniqueness: 1, private_data: std::collections::BTreeMap::new(), role, plane, locks: Vec::new(), key: None, palette: None, clipper: None, chain, dc: None, d3d: false, zbuffer: false, zbuf: None, owns_backing: true, faces };
        let addr = new_object(ctx, &IDIRECTDRAWSURFACE7, Kind::Surface(surface))?;
        adopt(ctx, API, this)?;
        addrs.push(addr);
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
    if primary {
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
