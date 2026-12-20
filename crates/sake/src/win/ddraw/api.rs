//! ddraw の関数の表 (`DirectDrawCreateEx`)、オブジェクトを引くことと参照の数、IDirectDraw7 の方法。
//! 面・色表・クリッパの方法は [`super::surface`]、仮想関数の表は [`super::vtables`]。

use kome::Resource;

use super::blit::{Format, Plane, Rect};
use super::desc::{Caps2, Layout, PixelFormat, SurfaceDesc};
use super::{Chain, Clipper, Device, Kind, Object, Palette, Role, Surface};
use crate::end::End;
use crate::guest::{PAGE, Va, align_up, host_len};
use crate::win::api::{Api, At, api, unsupported};
use crate::win::com::Interface;
use crate::win::user::Hwnd;
use crate::win::{Env, Reply, Windows, state};

use super::legacy::direct_draw_create;
use super::vtables::{IDIRECTDRAW, IDIRECTDRAW7, IDIRECTDRAWCLIPPER, IDIRECTDRAWPALETTE, IDIRECTDRAWSURFACE7};
use super::surface::screen;

/// 実装している ddraw の関数。
pub static APIS: [Api; 2] = [
    api!("ddraw", "DirectDrawCreate", direct_draw_create, 3),
    api!("ddraw", "DirectDrawCreateEx", direct_draw_create_ex, 4),
];

pub(super) const DD_OK: u32 = 0;
pub(super) const E_NOTIMPL: u32 = 0x8000_4001;
pub(super) const E_INVALIDARG: u32 = 0x8007_0057;
pub(super) const CLASS_E_NOAGGREGATION: u32 = 0x8004_0110;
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
pub(super) const DDERR_NOCOLORKEY: u32 = 0x887600d7;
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

/// GUID の 16 バイト (Data1・Data2・Data3 は小さい桁から)。
///
/// # 契約
/// - 前: なし
/// - 後: Data1・Data2・Data3 を小さい桁から、Data4 をそのまま並べた 16 バイト
pub(super) const fn guid(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> [u8; 16] {
    let [a0, a1, a2, a3] = data1.to_le_bytes();
    let [b0, b1] = data2.to_le_bytes();
    let [c0, c1] = data3.to_le_bytes();
    let [d0, d1, d2, d3, d4, d5, d6, d7] = data4;
    [a0, a1, a2, a3, b0, b1, c0, c1, d0, d1, d2, d3, d4, d5, d6, d7]
}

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
/// - 前: なし
/// - 拒む: kome の失敗か、読めない場所なら `End`
/// - 後: `addr` からの `len` バイト
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
pub(super) fn read_in(win: &Windows, env: &mut Env<'_>, at: At, api: &'static str, addr: u32, len: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    let mut bytes = vec![0u8; host_len(len)];
    let _ = api;
    match env.mem(win.process, |mem| mem.read(Va::new(addr), &mut bytes))? {
        Ok(()) => Ok(Ok(bytes)),
        // 実機は読めない引数を access violation とする (membad プローブの comdd.qi_in*/pal_in*)。
        Err(fault) => Ok(Err(Reply::Raise(crate::win::access_violation(at.eip, fault)))),
    }
}

/// 種類の違うオブジェクトを欄の指し子として辿る連鎖の再現 — `addr` を読み、その中身の番地を読む。
/// 読めない番地は自然に access violation となる (membad プローブの comarg.bltfast_dd・comkind.getdm_surf)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 連鎖を二度とも読めれば `api` の `Unsupported` (辿った先が生きているとき)
/// - 後: 読めなかった所で access violation の答え
/// - 変える: env
/// - 失敗: 変えうる env — メモリを読む途中で止まる
pub(super) fn chain_crash(win: &Windows, env: &mut Env<'_>, at: At, api: &'static str, addr: u32) -> Result<Reply, End> {
    match read_in(win, env, at, api, addr, 4)? {
        Ok(field) => {
            let next = u32::from_le_bytes(field.as_slice().try_into().unwrap_or_default());
            match read_in(win, env, at, api, next, 4)? {
                Ok(_) => Err(unsupported(api, "種類の違う DirectDraw のオブジェクト")),
                Err(reply) => Ok(reply),
            }
        }
        Err(reply) => Ok(reply),
    }
}

/// ゲストのメモリへ書く。書けなければ扱わない使い方。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗か、書けない場所なら `End`
/// - 後: `addr` へ `bytes` を全て書いた
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn write_out(win: &Windows, env: &mut Env<'_>, api: &'static str, addr: u32, bytes: &[u8]) -> Result<bool, End> {
    // 実機は書けない出力先 (NULL・読み取り専用・野性・頁の縁) を access violation にせず
    // E_INVALIDARG で返す — 書く前に全部の範囲を検証する (membad プローブの comdd.gm_out*/qi_out*)。
    let _ = api;
    Ok(env.mem(win.process, |mem| mem.write(Va::new(addr), bytes))?.is_ok())
}

/// ゲストの 32 ビットの語を読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めない場所なら `End`
/// - 後: `addr` の小さい端の 32 ビットの語
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りる。ゲストの状態は変えない
pub(super) fn read_word(win: &Windows, env: &mut Env<'_>, at: At, api: &'static str, addr: u32) -> Result<Result<u32, Reply>, End> {
    let bytes = match read_in(win, env, at, api, addr, 4)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    let mut four = [0u8; 4];
    four.copy_from_slice(bytes.get(..4).ok_or(state("語の長さ"))?);
    Ok(Ok(u32::from_le_bytes(four)))
}

/// RECT を読む (NULL なら `None`)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めない場所なら `End`
/// - 後: NULL なら `None`、そうでなければ `addr` の RECT
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りる。ゲストの状態は変えない
pub(super) fn read_rect(win: &Windows, env: &mut Env<'_>, at: At, api: &'static str, addr: u32) -> Result<Result<Option<Rect>, Reply>, End> {
    if addr == 0 {
        return Ok(Ok(None));
    }
    let bytes = match read_in(win, env, at, api, addr, 16)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    let mut sixteen = [0u8; 16];
    sixteen.copy_from_slice(bytes.get(..16).ok_or(state("RECT の長さ"))?);
    Ok(Ok(Some(Rect::from_bytes(sixteen))))
}

/// 新しい COM の区画を作る。
///
/// # 契約
/// - 前: なし
/// - 拒む: COM の区画を作れなければ `End` (尽きれば `Limit`)
/// - 後: `interface` の区画を作り、参照 1 の `kind` のオブジェクトとして覚えて、その番地を返す
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 区画を作る途中で止まる。オブジェクトは覚えない
/// - 順序: 区画を作ってからオブジェクトを覚える
pub(super) fn new_object(win: &mut Windows, env: &mut Env<'_>, interface: &'static Interface, kind: Kind) -> Result<u32, End> {
    let addr = win.com_new(env, interface)?.map_err(End::Limit)?;
    win.ddraw.objects.insert(addr, Object { refs: 1, kind });
    Ok(addr)
}

/// オブジェクトの状態。DirectDraw のオブジェクトでなければ扱わない使い方。
///
/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw のオブジェクトでなければ `End`
/// - 後: そのオブジェクトの状態
/// - 失敗: 何も変えない
pub(super) fn kind<'a>(win: &'a Windows, api: &'static str, this: u32) -> Result<&'a Kind, End> {
    win.ddraw.objects.get(&this).map(|object| &object.kind).ok_or(unsupported(api, "DirectDraw のオブジェクトでないポインタ"))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw のオブジェクトでなければ `End`
/// - 後: そのオブジェクトの状態を書き換えられる形で返す (自らは変えない)
/// - 変える: win.ddraw
/// - 失敗: 何も変えない
pub(super) fn kind_mut<'a>(win: &'a mut Windows, api: &'static str, this: u32) -> Result<&'a mut Kind, End> {
    win.ddraw.objects.get_mut(&this).map(|object| &mut object.kind).ok_or(unsupported(api, "DirectDraw のオブジェクトでないポインタ"))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw のオブジェクトでないか、DirectDraw 本体でなければ `End`
/// - 後: その DirectDraw 本体の状態
/// - 失敗: 何も変えない
pub(super) fn device<'a>(win: &'a Windows, api: &'static str, this: u32) -> Result<&'a Device, End> {
    let Kind::Device(device) = kind(win, api, this)? else { return Err(unsupported(api, "種類の違う DirectDraw のオブジェクト")) };
    Ok(device)
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw のオブジェクトでないか、DirectDraw 本体でなければ `End`
/// - 後: その DirectDraw 本体の状態を書き換えられる形で返す (自らは変えない)
/// - 変える: win.ddraw
/// - 失敗: 何も変えない
pub(super) fn device_mut<'a>(win: &'a mut Windows, api: &'static str, this: u32) -> Result<&'a mut Device, End> {
    let Kind::Device(device) = kind_mut(win, api, this)? else { return Err(unsupported(api, "種類の違う DirectDraw のオブジェクト")) };
    Ok(device)
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw のオブジェクトでないか、面でなければ `End`
/// - 後: その面の状態
/// - 失敗: 何も変えない
pub(super) fn surface<'a>(win: &'a Windows, api: &'static str, this: u32) -> Result<&'a Surface, End> {
    let Kind::Surface(surface) = kind(win, api, this)? else { return Err(unsupported(api, "種類の違う DirectDraw のオブジェクト")) };
    Ok(surface)
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw のオブジェクトでないか、面でなければ `End`
/// - 後: その面の状態を書き換えられる形で返す (自らは変えない)
/// - 変える: win.ddraw
/// - 失敗: 何も変えない
pub(super) fn surface_mut<'a>(win: &'a mut Windows, api: &'static str, this: u32) -> Result<&'a mut Surface, End> {
    let Kind::Surface(surface) = kind_mut(win, api, this)? else { return Err(unsupported(api, "種類の違う DirectDraw のオブジェクト")) };
    Ok(surface)
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw のオブジェクトでないか、色表でなければ `End`
/// - 後: その色表の状態を書き換えられる形で返す (自らは変えない)
/// - 変える: win.ddraw
/// - 失敗: 何も変えない
pub(super) fn palette_mut<'a>(win: &'a mut Windows, api: &'static str, this: u32) -> Result<&'a mut Palette, End> {
    let Kind::Palette(palette) = kind_mut(win, api, this)? else { return Err(unsupported(api, "種類の違う DirectDraw のオブジェクト")) };
    Ok(palette)
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw のオブジェクトでないか、クリッパでなければ `End`
/// - 後: そのクリッパの状態を書き換えられる形で返す (自らは変えない)
/// - 変える: win.ddraw
/// - 失敗: 何も変えない
pub(super) fn clipper_mut<'a>(win: &'a mut Windows, api: &'static str, this: u32) -> Result<&'a mut Clipper, End> {
    let Kind::Clipper(clipper) = kind_mut(win, api, this)? else { return Err(unsupported(api, "種類の違う DirectDraw のオブジェクト")) };
    Ok(clipper)
}

/// 作った DirectDraw の子の数を一つ増やし、子の持つ本体の参照を一つ増やす。
///
/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`。子の数か参照があふれれば `Limit(Objects)`
/// - 後: DirectDraw 本体の参照と子の数を一つずつ増やした
/// - 変える: win.ddraw
/// - 失敗: 何も変えない
pub(super) fn adopt(win: &mut Windows, api: &'static str, this: u32) -> Result<(), End> {
    // 実機: 子 (面・色表・クリッパ・装置・頂点バッファ) は本体の参照を一つ持つ —
    // 作ると本体の参照の数が増える (comref2 プローブ: CreateSurface で 2 から 3)。
    {
        let device = device(win, api, this)?;
        device.children.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
        win.ddraw.objects.get(&this).ok_or(state("DirectDraw のオブジェクトが無い"))?.refs.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
    }
    // 上で検査したので失敗しない書き込み
    if let Some(object) = win.ddraw.objects.get_mut(&this) {
        object.refs = object.refs.wrapping_add(1);
        if let Kind::Device(device) = &mut object.kind {
            device.children = device.children.wrapping_add(1);
        }
    }
    Ok(())
}

/// 方法の名前 (扱わない使い方の報告に使う)。
///
/// # 契約
/// - 前: なし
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
/// - 前: なし
/// - 拒む: DirectDraw のオブジェクトでなければ `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: 参照を一つ増やし、増やした後の数を返す
/// - 変える: win.ddraw
/// - 失敗: 何も変えない
pub(super) fn add_ref(win: &mut Windows, _: &mut Env<'_>, _: At, [this]: [u32; 1]) -> Result<Reply, End> {
    // 実機はオブジェクトでないポインタ (NULL・野性・読み取り専用のどれでも) を検証し、エラーを変えずに 0 を返す (membad プローブの comdd.addref_null/one/ro/edge)。
    if !win.ddraw.objects.contains_key(&this) {
        return Ok(Reply::Return(0));
    }
    let api = win.ddraw.objects.get(&this).map_or(ANY_ADD_REF, |object| method_name(&object.kind, true));
    Ok(Reply::Return(retain(win, api, this)?))
}

/// オブジェクトでないポインタの AddRef・Release を報告するときの名前。
const ANY_ADD_REF: &str = "IDirectDraw7::AddRef";
const ANY_RELEASE: &str = "IDirectDraw7::Release";

/// 参照を一つ増やしてオブジェクトの番地を書き、DD_OK を返す。
///
/// # 契約
/// - 前: なし
/// - 拒む: オブジェクトでなければ `End`。書けない出力先なら E_INVALIDARG
/// - 後: 参照を増やして番地を書いて DD_OK
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 参照を増やした後で書けずに止まる
/// - 順序: 参照を増やしてから書く
pub(super) fn retained_answer(win: &mut Windows, env: &mut Env<'_>, api: &'static str, out: u32, addr: u32) -> Result<Reply, End> {
    retain(win, api, addr)?;
    if !write_out(win, env, api, out, &addr.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// 参照を一つ増やす。増やした後の数を返す。
///
/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw のオブジェクトでなければ `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: 参照を一つ増やし、増やした後の数を返す
/// - 変える: win.ddraw
/// - 失敗: 何も変えない
pub(super) fn retain(win: &mut Windows, api: &'static str, this: u32) -> Result<u32, End> {
    // 実機: IDirect3D7 のインターフェイスは本体と参照の数を分けない — AddRef/Release は本体の数を動かし、
    // 返り値も連続する (comref3 プローブ: d3d の addref で本体の数が 2 から 3 に動いた)。
    let this = match win.ddraw.objects.get(&this).map(|object| &object.kind) {
        Some(Kind::D3d7 { device }) => *device,
        _ => this,
    };
    let object = win.ddraw.objects.get_mut(&this).ok_or(unsupported(api, "DirectDraw のオブジェクトでないポインタ"))?;
    object.refs = object.refs.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
    Ok(object.refs)
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw のオブジェクトでなければ `End`。壊すときは `drop_ref` に従う
/// - 後: 参照を一つ減らし、残りの数を返す。0 になれば壊す
/// - 変える: env, win
/// - 失敗: 変えうる env, win — `drop_ref` に従う
pub(super) fn release(win: &mut Windows, env: &mut Env<'_>, _: At, [this]: [u32; 1]) -> Result<Reply, End> {
    // 実機はオブジェクトでないポインタを検証し、エラーを変えずに 0 を返す (membad プローブの comdd.release_null)。
    if !win.ddraw.objects.contains_key(&this) {
        return Ok(Reply::Return(0));
    }
    Ok(Reply::Return(drop_ref(win, env, this)?))
}

/// 参照を一つ減らし、0 になったら壊す。残りの数を返す。
///
/// # 契約
/// - 前: なし
/// - 拒む: オブジェクトが無いか参照が 0 なら `End` (内部の不変条件の違反)。子か古いインターフェイスが残る DirectDraw 本体、Lock したままの面を壊すなら `End`
/// - 後: IDirect3D7 のインターフェイスなら本体の参照に転送する。参照が残れば数を減らして返す。0 になれば、オブジェクトを外し、本体なら IDirect3D7 のインターフェイスを外して区画を解放し、古いインターフェイスなら本体の印を外し、面なら付けた色表とクリッパの参照を減らして主面の印を外すか画素のメモリを解放し、子なら本体の子の数を減らして本体の参照を減らし (尽きれば本体も壊す)、COM の区画を解放し 0 を返す
/// - 変える: env, win
/// - 失敗: 変えうる env, win — オブジェクトを外した後で、付けたものの解放やメモリの解放が止まる
/// - 順序: オブジェクトを外してから、付けたものの参照を減らし、メモリを解放し、子の数と本体の参照を減らし、最後に区画を解放する
pub(super) fn drop_ref(win: &mut Windows, env: &mut Env<'_>, this: u32) -> Result<u32, End> {
    // 実機: IDirect3D7 は本体と同じ参照の器 — 参照の操作は本体に転送する (comref3 プローブ)。
    if let Some(Kind::D3d7 { device }) = win.ddraw.objects.get(&this).map(|object| &object.kind) {
        return drop_ref(win, env, *device);
    }
    let object = win.ddraw.objects.get_mut(&this).ok_or(state("DirectDraw のオブジェクトが無い"))?;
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
            return Err(unsupported(api, "面・色表・クリッパか古いインターフェイスが残る DirectDraw の解放"));
        }
                Kind::Device(_) | Kind::Legacy { .. } | Kind::LegacyVersioned { .. } | Kind::Surface(_) | Kind::Palette(_) | Kind::Clipper(_) | Kind::D3d7 { .. } | Kind::Device7(_) | Kind::VertexBuffer7(_) => {}
    }
    let removed = win.ddraw.objects.remove(&this).ok_or(state("DirectDraw のオブジェクトが無い"))?;
    match removed.kind {
        Kind::Device(device) => {
            // 本体と参照の器を分かつ IDirect3D7 のインターフェイスは本体と共に壊れる — 参照の数が
            // 尽きた時点で利用者の参照は残っていない (数を分けるので)。drop_ref を通すと本体への
            // 転送で循環するので、外して区画を解放するだけにする。
            if let Some(d3d) = device.d3d {
                win.ddraw.objects.remove(&d3d);
                win.com_free(env, d3d)?;
            }
        }
        Kind::Legacy { device } => device_mut(win, api, device)?.legacy = None,
        // 版のある古いインターフェイスは本体と結ばない — 戻す場所が無い。
        Kind::LegacyVersioned { .. } => {}
        Kind::Surface(surface) => {
            for attached in [surface.palette, surface.clipper].into_iter().flatten() {
                drop_ref(win, env, attached)?;
            }
            match surface.role {
                Role::Primary => device_mut(win, api, surface.device)?.primary = None,
                Role::PrimaryChain { pixels, reserved: _ } => {
                    win.release(env, Va::new(pixels))?;
                    if device(win, api, surface.device)?.primary == Some(this) {
                        device_mut(win, api, surface.device)?.primary = None;
                    }
                }
                Role::Offscreen { pixels, reserved: _, video: _ } => {
                    if surface.owns_backing {
                        win.release(env, Va::new(pixels))?;
                    }
                }
            }
            orphan(win, env, api, surface.device)?;
        }
        Kind::Palette(Palette { device, caps: _, entries: _ }) | Kind::Clipper(Clipper { device, hwnd: _, rects: _ }) => orphan(win, env, api, device)?,
        Kind::D3d7 { device } => {
            device_mut(win, api, device)?.d3d = None;
        }
        Kind::Device7(device7) => {
            // 実機: 装置を解放しても IDirect3D7 の参照は減らない (d3d7dev.golden — 装置を全部解放した後でも
            // d7-addref は 3 を返す)。装置の作成で増えた参照はそのまま残る。
            let device = device7.device;
            let surface = device7.surface;
            if let Some(vb) = device7.vertex_buffer {
                drop_ref(win, env, vb)?;
            }
            drop_ref(win, env, surface)?;
            orphan(win, env, api, device)?;
        }
        Kind::VertexBuffer7(vb) => {
            win.release(env, Va::new(vb.memory))?;
            orphan(win, env, api, vb.device)?;
        }
    }
    win.com_free(env, this)?;
    Ok(0)
}

/// 作った DirectDraw の子の数を一つ減らし、子の持っていた本体の参照を返す。
///
/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でないか、子の数が 0 なら `End` (内部の不変条件の違反)。本体の参照を返す時は `drop_ref` に従う
/// - 後: DirectDraw 本体の子の数を一つ減らし、参照を一つ返した (尽きれば本体も壊す)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — `drop_ref` に従う
fn orphan(win: &mut Windows, env: &mut Env<'_>, api: &'static str, this: u32) -> Result<(), End> {
    {
        let device = device_mut(win, api, this)?;
        device.children = device.children.checked_sub(1).ok_or(state("DirectDraw の子の数"))?;
    }
    // 実機: 子の持っていた本体の参照を返す — 最後の子の破棄で本体の参照が尽きれば本体も壊れる
    // (comref4 プローブ: 面の参照が 0 になった時、本体の数が 2 から 1 に戻った)。
    drop_ref(win, env, this)?;
    Ok(())
}

/// # 契約
/// - 前: なし
/// - 拒む: 既定以外の表示装置、集約、読めない IID、書けない出力先なら `End`。IDirectDraw7 でない IID は E_INVALIDARG
/// - 後: 新しい DirectDraw 本体を作り、その番地を書いて DD_OK
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 本体を作った後で書けずに止まる
/// - 順序: 本体を作ってから番地を書く
fn direct_draw_create_ex(win: &mut Windows, env: &mut Env<'_>, at: At, [driver, out, iid, outer]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "DirectDrawCreateEx";
    if driver != 0 {
        return Err(unsupported(API, "既定以外の表示装置"));
    }
    if outer != 0 {
        // 実機は集約を CLASS_E_NOAGGREGATION で返す (membad プローブの agg.*)。
        return Ok(Reply::Return(CLASS_E_NOAGGREGATION));
    }
    let wanted = match read_in(win, env, at, API, iid, 16)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    if wanted != IID_IDIRECTDRAW7 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let addr = new_object(win, env, &IDIRECTDRAW7, Kind::Device(Device::default()))?;
    if !write_out(win, env, API, out, &addr.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でない、IDirectDraw7・IDirectDraw 以外、二度目の IDirectDraw、読めない IID か書けない出力先なら `End`
/// - 後: IDirectDraw7 なら参照を増やして自らを、IDirectDraw なら古いインターフェイスを作って本体に覚え、その番地を書いて DD_OK
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 参照を増やすか作った後で書けずに止まる
/// - 順序: 参照を増やすか作ってから番地を書く
pub(super) fn query_interface(win: &mut Windows, env: &mut Env<'_>, at: At, [this, iid, out]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::QueryInterface";
    // 実機は NULL の IID を E_INVALIDARG とする — 読む前に検査する (membad プローブの comdd.qi_innull)。
    if iid == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // 実機はオブジェクトでないポインタを E_INVALIDARG とする (membad プローブの comdd.qi_null)。
    if !win.ddraw.objects.contains_key(&this) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // 実機: IDirect3D7 に IID_IDirect3D7 を問い合わせると同じオブジェクトの参照を増やして返す
    // (d3d7dev.golden の d7-qi-self・d7-qi-same・d7-qi-release)。
    if matches!(win.ddraw.objects.get(&this).map(|object| &object.kind), Some(Kind::D3d7 { .. })) {
        let wanted = match read_in(win, env, at, API, iid, 16)? {
            Ok(wanted) => wanted,
            Err(reply) => return Ok(reply),
        };
        if wanted == IID_IDIRECT3D7 {
            return retained_answer(win, env, API, out, this);
        }
        // 実機: IDirect3D7 に IID_IDirectDraw7 を問い合わせると本体を返す (comref5 プローブの
        // d3d-qi-dd7 — hr=0 で本体と同じポインタ)。版の違う IID は E_NOINTERFACE (d3d-qi-dd4)。
        if wanted == IID_IDIRECTDRAW7 {
            let Some(Kind::D3d7 { device }) = win.ddraw.objects.get(&this).map(|object| &object.kind) else {
                return Err(unsupported(API, "DirectDraw のオブジェクトでないポインタ"));
            };
            return retained_answer(win, env, API, out, *device);
        }
        // 実機: 版の違う IID や未知の IID は E_NOINTERFACE (comref5 プローブの d3d-qi-dd4)。
        return Ok(Reply::Return(E_NOINTERFACE_DD));
    }
    // 実機: 装置に IID_IDirect3DDevice7 を問い合わせると同じオブジェクトを返し、
    // 未知の IID は E_NOINTERFACE (d3d7misc.golden の qidev・qiunk)
    if matches!(win.ddraw.objects.get(&this).map(|object| &object.kind), Some(Kind::Device7(_))) {
        const E_NOINTERFACE: u32 = 0x8000_4002;
        let wanted = match read_in(win, env, at, API, iid, 16)? {
            Ok(wanted) => wanted,
            Err(reply) => return Ok(reply),
        };
        if wanted != IID_IDIRECT3DDEVICE7 {
            return Ok(Reply::Return(E_NOINTERFACE));
        }
        return retained_answer(win, env, API, out, this);
    }
    // 実機: 頂点バッファに IID_IDirect3DVertexBuffer7 を問い合わせると同じオブジェクトを返し、
    // 装置や未知の IID は E_NOINTERFACE (d3d7load.golden の vbqi-self/dev/bogus)
    if matches!(win.ddraw.objects.get(&this).map(|object| &object.kind), Some(Kind::VertexBuffer7(_))) {
        const E_NOINTERFACE: u32 = 0x8000_4002;
        let wanted = match read_in(win, env, at, API, iid, 16)? {
            Ok(wanted) => wanted,
            Err(reply) => return Ok(reply),
        };
        if wanted != IID_IDIRECT3DVERTEXBUFFER7 {
            return Ok(Reply::Return(E_NOINTERFACE));
        }
        return retained_answer(win, env, API, out, this);
    }
    let legacy = device(win, API, this)?.legacy;
    let wanted = match read_in(win, env, at, API, iid, 16)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    let addr = if wanted == IID_IDIRECTDRAW7 {
        return retained_answer(win, env, API, out, this);
    } else if wanted == IID_IDIRECTDRAW {
        if legacy.is_some() {
            return Err(unsupported(API, "古い IDirectDraw を二度目に問い合わせる"));
        }
        let addr = new_object(win, env, &IDIRECTDRAW, Kind::Legacy { device: this })?;
        device_mut(win, API, this)?.legacy = Some(addr);
        addr
    } else if wanted == IID_IDIRECT3D7 {
        if device(win, API, this)?.d3d.is_some() {
            return Err(unsupported(API, "IDirect3D7 を二度目に問い合わせる"));
        }
        let addr = new_object(win, env, &super::vtables::IDIRECT3D7, Kind::D3d7 { device: this })?;
        // 実機: IDirect3D7 は本体と参照の数を分かつ — 問い合わせは本体の数を一つ増やす
        // (comref2 プローブ: QI の後で本体の数が 1 から 2)。
        retain(win, API, this)?;
        device_mut(win, API, this)?.d3d = Some(addr);
        addr
    } else if wanted == IID_IDIRECTDRAW4 {
        // 実機: v7 の本体に v4 を問い合わせると通る (ddver.golden の dd7-qi-dd4)。
        new_object(win, env, &super::vtables::IDIRECTDRAW4, Kind::LegacyVersioned { device: this, version: 4 })?
    } else if wanted == IID_IDIRECTDRAW2 {
        // 実機: v7 の本体に v2 を問い合わせると通る (ddver.golden の dd7-qi-dd2)。
        new_object(win, env, &super::vtables::IDIRECTDRAW2, Kind::LegacyVersioned { device: this, version: 2 })?
    } else {
        // 実機: 未知の IID は E_NOINTERFACE (ddver.golden の dd7-qi-bogus・dd4-qi-bogus)。
        return Ok(Reply::Return(E_NOINTERFACE_DD));
    };
    if !write_out(win, env, API, out, &addr.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: DDSCL_NORMAL 以外、ウィンドウでない hWnd、DirectDraw 本体でなければ `End`
/// - 後: 本体の協調レベルのウィンドウを覚えて DD_OK
/// - 変える: win.ddraw
/// - 失敗: 何も変えない
pub(super) fn set_cooperative_level(win: &mut Windows, _: &mut Env<'_>, _: At, [this, hwnd, flags]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::SetCooperativeLevel";
    // 実機 (membad プローブの cooplevel.*): レベルの検査は graceful に E_INVALIDARG。
    // DDSCL_NORMAL は修飾のビット (FULLSCREEN 1・ALLOWREBOOT 2・NOWINDOWCHANGES 4) を伴ってもよい
    // (normfs/normreboot/normc は DD_OK)。レベルのビットの無い組 (zero/exconly/fullonly/nowinb) は E_INVALIDARG。
    const DDSCL_NOWINDOWCHANGES: u32 = 0x4;
    const DDSCL_EXCLUSIVE_BIT: u32 = 0x10;
    // 実機: 0x20 (MULTITHREADED) は効く (norm20 は DD_OK) が、0x40・0x80 は E_INVALIDARG (norm40/norm80)。
    let known = DDSCL_NORMAL | DDSCL_EXCLUSIVE_BIT | DDSCL_FULLSCREEN | 0x2 | DDSCL_NOWINDOWCHANGES | 0x20;
    let normal = flags & DDSCL_NORMAL != 0;
    let exclusive = flags & DDSCL_EXCLUSIVE_BIT != 0;
    if flags & !known != 0 || normal == exclusive || (exclusive && flags & DDSCL_FULLSCREEN == 0) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // 実機: ウィンドウでない hWnd は E_INVALIDARG (cooplevel.norminvalid)。DDSCL_NORMAL なら hWnd は NULL でよい (ddpal.golden)。
    if hwnd != 0 && win.user.window(hwnd).is_none() {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // 実機: 排他レベルの NULL の hWnd は E_INVALIDARG (cooplevel.excnull)。
    if hwnd == 0 && exclusive {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let device = device_mut(win, API, this)?;
    device.level = Some(Hwnd(hwnd));
    device.exclusive = exclusive;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 面は失われないので DD_OK
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn restore_all_surfaces(win: &mut Windows, _: &mut Env<'_>, _: At, [this]: [u32; 1]) -> Result<Reply, End> {
    device(win, "IDirectDraw7::RestoreAllSurfaces", this)?;
    // システムメモリとビデオメモリの面は、表示の形式が変わらない限り失われない。
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でないか、協調レベルを決める前なら `End`
/// - 後: DD_OK
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn test_cooperative_level(win: &mut Windows, _: &mut Env<'_>, _: At, [this]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::TestCooperativeLevel";
    if device(win, API, this)?.level.is_none() {
        return Err(unsupported(API, "協調レベルを決める前の問い合わせ"));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: 作った子のオブジェクトが載っている
/// - 拒む: DirectDraw 本体でなければ `End`。書けない出力先なら E_INVALIDARG
/// - 後: 子に数えて番地を書いて DD_OK
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 数えた後で書けずに止まる
/// - 順序: 数えてから番地を書く
pub(super) fn hand_out(win: &mut Windows, env: &mut Env<'_>, api: &'static str, this: u32, addr: u32, out: u32) -> Result<Reply, End> {
    adopt(win, api, this)?;
    if !write_out(win, env, api, out, &addr.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でない、0 以外のフラグか集約、書けない出力先なら `End`。区画が尽きれば `Limit`
/// - 後: ウィンドウを決めていないクリッパを作って本体の子に数え、その番地を書いて DD_OK
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 作った後で書けずに止まる
/// - 順序: 作ってから子に数え、番地を書く
pub(super) fn create_clipper(win: &mut Windows, env: &mut Env<'_>, _: At, [this, flags, out, outer]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::CreateClipper";
    device(win, API, this)?;
    if outer != 0 {
        // 実機は集約を CLASS_E_NOAGGREGATION で返す (membad プローブの crclipper.outer*)。読まない
        return Ok(Reply::Return(CLASS_E_NOAGGREGATION));
    }
    if flags != 0 {
        // 実機は 0 以外の旗を E_INVALIDARG で返す (membad プローブの crclipper.flags1)
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let addr = new_object(win, env, &IDIRECTDRAWCLIPPER, Kind::Clipper(Clipper { device: this, hwnd: None, rects: None }))?;
    hand_out(win, env, API, this, addr, out)
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でない、知らないフラグか集約、読めない色、書けない出力先なら `End`。区画が尽きれば `Limit`。
///   深さが 1 つでない、PRIMARY、8 ビット以外の ALLOW256、8 ビットの 8BITENTRIES なら DDERR_INVALIDPARAMS
/// - 後: 深さに応じた色数を読んだ色表を作って本体の子に数え、その番地を書いて DD_OK。
///   8 ビットで ALLOW256 でなければ最初は黒・最後は白に強制される
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 色を読むために借りるか、作った後で書けずに止まる
/// - 順序: 色を読んでから作り、子に数えて番地を書く
pub(super) fn create_palette(win: &mut Windows, env: &mut Env<'_>, at: At, [this, flags, entries, out, outer]: [u32; 5]) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::CreatePalette";
    device(win, API, this)?;
    if outer != 0 {
        // 実機は集約を CLASS_E_NOAGGREGATION で返す (membad プローブの agg.*)。
        return Ok(Reply::Return(CLASS_E_NOAGGREGATION));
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
    let bytes = match read_in(win, env, at, API, entries, colors.wrapping_mul(4))? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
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
    let addr = new_object(win, env, &IDIRECTDRAWPALETTE, Kind::Palette(Palette { device: this, caps, entries }))?;
    hand_out(win, env, API, this, addr, out)
}

/// CreateSurface の DDSURFACEDESC2 が求める面。
enum Wanted {
    Primary,
    Offscreen { plane: Plane, video: bool, d3d: bool, texture: bool },
    /// Flip の連鎖 (先頭と `backs` 個の裏の面)。主面の連鎖は大きさを持たない。
    Chain { plane: Option<Plane>, backs: u32, primary: bool, video: bool },
    /// 面の種類の無い連鎖 (実機: DDERR_INVALIDCAPS)。
    InvalidCaps,
    /// z の面でない形式の指定 (実機: E_INVALIDARG)。
    InvalidParams,
    /// 深度の面 (16 ビット — 記憶は Rgb565 の並びを借りる)。
    Zbuffer { plane: Plane, video: bool },
}

/// DDSURFACEDESC2 を読んで、作る面を決める。
///
/// # 契約
/// - 前: なし
/// - 拒む: caps2・caps3・caps4 がある、主面とオフスクリーン面以外のフラグか性質、32 ビットの RGB と 8 ビットの色表以外の形式、0 か大きすぎる大きさなら `End`
/// - 後: 主面か、大きさと形式の並びとビデオメモリかのオフスクリーン面 (形式を指定しなければ 32 ビット)
/// - 失敗: 何も変えない
fn wanted(desc: &SurfaceDesc) -> Result<Wanted, End> {
    const API: &str = "IDirectDraw7::CreateSurface";
    const DDPF_ZBUFFER: u32 = 0x400;
    const DDSCAPS_ZBUFFER: u32 = 0x2_0000;
    let SurfaceDesc { flags, caps: Caps2 { caps, caps2, caps3, caps4 }, .. } = *desc;
    // 実機 (専用プローブ): 大きさを指定する面で幅か高さが 0・65535 を超えるときは E_INVALIDARG
    // (65535x1・1x65535・46341x46341 は作れ、65536x1・100000x100000・0x100 は E_INVALIDARG)。
    if flags & DDSD_WIDTH != 0 && flags & DDSD_HEIGHT != 0 && (desc.width == 0 || desc.height == 0 || desc.width > 0xffff || desc.height > 0xffff) {
        return Ok(Wanted::InvalidParams);
    }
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
        // 実機 (専用プローブ): 幅か高さが 0・65535 を超える大きさは E_INVALIDARG。
        let Some(plane) = plane_for(desc.width, desc.height, Format::Rgb565, video) else { return Ok(Wanted::InvalidParams) };
        return Ok(Wanted::Zbuffer { plane, video });
    }
    if [caps2, caps3, caps4] != [0; 3] {
        return Err(unsupported(API, "DDSCAPS2 の caps2・caps3・caps4"));
    }
    if flags == DDSD_CAPS && caps == super::DDSCAPS_PRIMARYSURFACE {
        return Ok(Wanted::Primary);
    }
    // Flip の連鎖: DDSCAPS_FLIP | DDSCAPS_COMPLEX と DDSD_BACKBUFFERCOUNT の裏の面の数。
    if caps & (super::DDSCAPS_FLIP | super::DDSCAPS_COMPLEX) == (super::DDSCAPS_FLIP | super::DDSCAPS_COMPLEX) {
        if flags & DDSD_BACKBUFFERCOUNT == 0 || desc.back_buffers == 0 {
            return Err(unsupported(API, "裏の面の数の無い連鎖"));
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
                return Err(unsupported(API, "主面の連鎖以外の DDSURFACEDESC2 のフラグ"));
            }
            return Ok(Wanted::Chain { plane: None, backs: desc.back_buffers, primary: true, video });
        }
        let sized = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_BACKBUFFERCOUNT;
        if flags != sized && flags != sized | DDSD_PIXELFORMAT {
            return Err(unsupported(API, "連鎖以外の DDSURFACEDESC2 のフラグ"));
        }
        if caps & !(super::DDSCAPS_FLIP | super::DDSCAPS_COMPLEX | super::DDSCAPS_OFFSCREENPLAIN | super::DDSCAPS_TEXTURE | super::DDSCAPS_3DDEVICE | super::DDSCAPS_SYSTEMMEMORY | super::DDSCAPS_VIDEOMEMORY) != 0 {
            return Err(unsupported(API, "連鎖の性質として知らない caps"));
        }
        let format = if flags & DDSD_PIXELFORMAT == 0 {
            Format::Rgb32
        } else {
            let PixelFormat { size, flags, four_cc, bits, masks } = desc.format;
            match (size, flags, four_cc, bits, masks) {
                (FORMAT_LEN, DDPF_RGB, 0, 32, [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0]) => Format::Rgb32,
                (FORMAT_LEN, flags, 0, 32, [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000]) if flags == DDPF_RGB | DDPF_ALPHAPIXELS => Format::Rgb32,
                (FORMAT_LEN, DDPF_RGB, 0, 16, [0xF800, 0x7E0, 0x1F, 0]) => Format::Rgb565,
                (FORMAT_LEN, flags, 0, 8, [0, 0, 0, 0]) if flags == DDPF_RGB | DDPF_PALETTEINDEXED8 => Format::Indexed8,
                _other => return Err(unsupported(API, "32 ビットと 16 ビット (565) の RGB と 8 ビットの色表以外の画素の形式")),
            }
        };
        // 実機 (専用プローブ): 幅か高さが 0・65535 を超える大きさは E_INVALIDARG。
        let Some(plane) = plane_for(desc.width, desc.height, format, video) else { return Ok(Wanted::InvalidParams) };
        return Ok(Wanted::Chain { plane: Some(plane), backs: desc.back_buffers, primary: false, video });
    }
    let sized = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    if flags != sized && flags != sized | DDSD_PIXELFORMAT {
        return Err(unsupported(API, "主面とオフスクリーン面以外の DDSURFACEDESC2 のフラグ"));
    }
    let d3d = caps & super::DDSCAPS_3DDEVICE != 0;
    let plain = caps & !super::DDSCAPS_3DDEVICE;
    let video = match plain {
        super::DDSCAPS_OFFSCREENPLAIN => true,
        both if both == super::DDSCAPS_OFFSCREENPLAIN | super::DDSCAPS_SYSTEMMEMORY => false,
        both if both == super::DDSCAPS_TEXTURE | super::DDSCAPS_SYSTEMMEMORY => false,
        super::DDSCAPS_TEXTURE => true,
        _other => return Err(unsupported(API, "DDSCAPS_OFFSCREENPLAIN と DDSCAPS_SYSTEMMEMORY と DDSCAPS_TEXTURE と DDSCAPS_3DDEVICE 以外の面の性質")),
    };
    let texture = caps & super::DDSCAPS_TEXTURE != 0;
    // 実機: 明示しないメモリ (ビデオメモリ側) のテクスチャは幅と高さが 2 のべき乗でなければ作れない。
    // SYSTEMMEMORY のテクスチャはこの制限が無い (d3d7load の切り分け)。
    if texture && video && (desc.width == 0 || desc.height == 0 || desc.width & desc.width.wrapping_sub(1) != 0 || desc.height & desc.height.wrapping_sub(1) != 0) {
        return Ok(Wanted::InvalidParams);
    }
    let format = if flags & DDSD_PIXELFORMAT == 0 {
        // 形式を指定しない面は表示の形式 (実機: 32 ビットの RGB)。
        Format::Rgb32
    } else {
        let PixelFormat { size, flags, four_cc, bits, masks } = desc.format;
        match (size, flags, four_cc, bits, masks) {
            (FORMAT_LEN, DDPF_RGB, 0, 32, [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0]) => Format::Rgb32,
            (FORMAT_LEN, flags, 0, 32, [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000]) if flags == DDPF_RGB | DDPF_ALPHAPIXELS => Format::Rgb32,
            (FORMAT_LEN, DDPF_RGB, 0, 16, [0xF800, 0x7E0, 0x1F, 0]) => Format::Rgb565,
            (FORMAT_LEN, flags, 0, 8, [0, 0, 0, 0]) if flags == DDPF_RGB | DDPF_PALETTEINDEXED8 => Format::Indexed8,
            _other => return Err(unsupported(API, "32 ビットと 16 ビット (565) の RGB と 8 ビットの色表以外の画素の形式")),
        }
    };
    // 実機 (専用プローブ): 幅か高さが 0・65535 を超える大きさは E_INVALIDARG。
        let Some(plane) = plane_for(desc.width, desc.height, format, video) else { return Ok(Wanted::InvalidParams) };
    Ok(Wanted::Offscreen { plane, video, d3d, texture })
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でない、集約、DDSURFACEDESC2 でない大きさ、`wanted` の拒む記述、読めない記述か書けない出力先なら `End`。場所が尽きれば `Limit`。協調レベルを決める前の面は DDERR_NOCOOPERATIVELEVELSET、二つ目の主面は DDERR_PRIMARYSURFACEALREADYEXISTS
/// - 後: 主面なら画面の大きさの面、オフスクリーンならページへ揃えた読み書きできるメモリを確保した面を作り、本体の子に数えて (主面なら本体に覚えて)、その番地を書いて DD_OK
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 記述を読むために借りるか、メモリを確保した後や面を作った後で止まる
/// - 順序: メモリを確保してから面を作り、子に数えて、主面を覚え、番地を書く
pub(super) fn create_surface(win: &mut Windows, env: &mut Env<'_>, at: At, [this, desc, out, outer]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::CreateSurface";
    device(win, API, this)?;
    if outer != 0 {
        // 実機は集約を CLASS_E_NOAGGREGATION で返す (membad プローブの agg.*)。
        return Ok(Reply::Return(CLASS_E_NOAGGREGATION));
    }
    let desc_len = match read_word(win, env, at, API, desc)? {
        Ok(desc_len) => desc_len,
        Err(reply) => return Ok(reply),
    };
    if desc_len != DESC_LEN {
        return Err(unsupported(API, "DDSURFACEDESC2 でない大きさ"));
    }
    let bytes = match read_in(win, env, at, API, desc, DESC_LEN)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let parsed = SurfaceDesc::read(&bytes)?;
    create_surface_inner(win, env, API, this, &parsed, out, &IDIRECTDRAWSURFACE7)
}

/// 記憶域に合う行の幅で面を作る — ビデオメモリ側なら 128 の倍数、SYSTEMMEMORY なら 8 の倍数
/// (実機: ddver.golden の pitch0-3 と ddlock.golden)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 大きさが 0 か、全体のバイト数が 32 ビットに収まらなければ `None`
/// - 後: 記憶域に合う行の幅の面
fn plane_for(width: u32, height: u32, format: Format, video: bool) -> Option<Plane> {
    if video { Plane::video(width, height, format) } else { Plane::surface(width, height, format) }
}

/// 面を作る本体 — DirectDraw の新しさ (v1・v7) で共用。記述は読み終わった形で受け取り、
/// 作る面の vtable を `vtable` で選ぶ。
///
/// # 契約
/// - 前: なし
/// - 拒む: DirectDraw 本体でなければ `End`。場所が尽きれば `Limit`
/// - 後: `wanted` の規則で面を作り、その番地を書いて DD_OK。失敗はそれぞれのエラー
/// - 変える: env, win
/// - 失敗: 変えうる env, win — メモリを確保した後や面を作った後で止まる
/// - 順序: メモリを確保してから面を作り、子に数え、主面を覚え、番地を書く
pub(super) fn create_surface_inner(win: &mut Windows, env: &mut Env<'_>, api: &'static str, this: u32, parsed: &SurfaceDesc, out: u32, vtable: &'static crate::win::com::Interface) -> Result<Reply, End> {
    let Device { level, primary, legacy: _, d3d: _, children: _, exclusive, mode: _ } = *device(win, api, this)?;
    match wanted(parsed)? {
        Wanted::InvalidCaps => Ok(Reply::Return(DDERR_INVALIDCAPS)),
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
                None => screen()?,
            };
            create_chain(win, env, this, ChainSpec { plane, backs, primary: chain_primary, video }, out)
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
                    let plane = screen()?;
                    Surface { device: this, uniqueness: 1, private_data: std::collections::BTreeMap::new(), role: Role::Primary, plane, locks: Vec::new(), key: None, palette: None, clipper: None, chain: Chain::None, dc: None, d3d: false, texture: false, zbuffer: false, zbuf: None, owns_backing: true }
                }
                Wanted::Offscreen { plane, video, d3d, texture } => {
                    // 実機: 協調レベルを決める前のオフスクリーン面も DDERR_NOCOOPERATIVELEVELSET (d3d7dev.golden の surface-nocoop)。
                    if level.is_none() {
                        return Ok(Reply::Return(DDERR_NOCOOPERATIVELEVELSET));
                    }
                    let reserved = align_up(plane.bytes(), PAGE).ok_or(unsupported(api, "バイト数が 32 ビットに収まらない面 (実機は作れる)"))?;
                    let base = win.allocate(env, reserved, crate::win::vm::Origin::Surface)?.map_err(End::Limit)?;
                    Surface { device: this, uniqueness: 1, private_data: std::collections::BTreeMap::new(), role: Role::Offscreen { pixels: base.get(), reserved, video }, plane, locks: Vec::new(), key: None, palette: None, clipper: None, chain: Chain::None, dc: None, d3d, texture, zbuffer: false, zbuf: None, owns_backing: true }
                }
                Wanted::Zbuffer { plane, video } => {
                    if level.is_none() {
                        return Ok(Reply::Return(DDERR_NOCOOPERATIVELEVELSET));
                    }
                    let reserved = align_up(plane.bytes(), PAGE).ok_or(unsupported(api, "バイト数が 32 ビットに収まらない面 (実機は作れる)"))?;
                    let base = win.allocate(env, reserved, crate::win::vm::Origin::Surface)?.map_err(End::Limit)?;
                    Surface { device: this, uniqueness: 1, private_data: std::collections::BTreeMap::new(), role: Role::Offscreen { pixels: base.get(), reserved, video }, plane, locks: Vec::new(), key: None, palette: None, clipper: None, chain: Chain::None, dc: None, d3d: false, texture: false, zbuffer: true, zbuf: None, owns_backing: true }
                }
                Wanted::Chain { .. } | Wanted::InvalidCaps | Wanted::InvalidParams => return Err(state("連鎖は先に捌いた")),
            };
            let is_primary = surface.role == Role::Primary;
            let addr = new_object(win, env, vtable, Kind::Surface(surface))?;
            adopt(win, api, this)?;
            if is_primary {
                device_mut(win, api, this)?.primary = Some(addr);
            }
            if !write_out(win, env, api, out, &addr.to_le_bytes())? {
                return Ok(Reply::Return(E_INVALIDARG));
            }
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
}

/// Flip の連鎖を作る: 先頭と `backs` 個の裏の面を輪につなぎ、それぞれ画素のメモリを持たせる。
///
/// # 契約
/// - 前: なし
/// - 拒む: メモリを確保できなければ `Limit`。輪の大きさが表せなければ `End` (内部の不変条件の違反)
/// - 後: 先頭 (主面の連鎖なら連鎖の主面) と裏の面を作り、輪の順につないで本体の子に数え、先頭の番地を書いて DD_OK
/// - 変える: env, win
/// - 失敗: 変えうる env, win — メモリの確保や面を作った後で止まる
/// - 順序: 面を順に作り、全部つないでから番地を書く
fn create_chain(win: &mut Windows, env: &mut Env<'_>, this: u32, spec: ChainSpec, out: u32) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::CreateSurface";
    let ChainSpec { plane, backs, primary, video } = spec;
    let count = backs.checked_add(1).ok_or(state("連鎖の面の数"))?;
    // 面を順に作る。画素は面ごとに確保する。
    let mut addrs = Vec::new();
    for position in 0..count {
        let reserved = align_up(plane.bytes(), PAGE).ok_or(unsupported(API, "バイト数が 32 ビットに収まらない面 (実機は作れる)"))?;
        let base = win.allocate(env, reserved, crate::win::vm::Origin::Surface)?.map_err(End::Limit)?;
        let role = if primary {
            Role::PrimaryChain { pixels: base.get(), reserved }
        } else {
            Role::Offscreen { pixels: base.get(), reserved, video }
        };
        let chain = if position == 0 {
            Chain::Front { next: 0, backs }
        } else {
            Chain::Back { next: 0 }
        };
        let surface = Surface { device: this, uniqueness: 1, private_data: std::collections::BTreeMap::new(), role, plane, locks: Vec::new(), key: None, palette: None, clipper: None, chain, dc: None, d3d: false, texture: false, zbuffer: false, zbuf: None, owns_backing: true };
        let addr = new_object(win, env, &IDIRECTDRAWSURFACE7, Kind::Surface(surface))?;
        adopt(win, API, this)?;
        addrs.push(addr);
    }
    // 輪につなぐ: 先頭は最初の裏の面へ、裏の面は次へ、最後は先頭へ。
    let mut ring: Vec<u32> = addrs.clone();
    ring.rotate_left(1);
    for (addr, next) in addrs.iter().zip(ring.iter()) {
        let surface = surface_mut(win, API, *addr)?;
        match &mut surface.chain {
            Chain::Front { next: n, backs: _ } | Chain::Back { next: n } => *n = *next,
            Chain::None => return Err(state("連鎖の面が連鎖を持たない")),
        }
    }
    if primary {
        device_mut(win, API, this)?.primary = addrs.first().copied();
    }
    let front = *addrs.first().ok_or(state("連鎖の先頭"))?;
    if !write_out(win, env, API, out, &front.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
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
            let Ok(Wanted::Offscreen { plane, video: false, d3d: false, texture: false }) = wanted(&staged) else { return Err(TestCaseError::fail("面にならない")) };
            prop_assert_eq!((plane.width(), plane.height()), (width, height));
        }
    }
}
