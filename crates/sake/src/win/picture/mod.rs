//! OLE の絵: ole32 の `CreateStreamOnHGlobal` (HGLOBAL の上の IStream) と、oleaut32 の `OleLoadPicture`
//! (JPEG を読んだ IPicture)。
//!
//! 全て Windows 実機 (guest/olepicture.golden) で測った。
//! - CreateStreamOnHGlobal(動かせるブロック, TRUE, &流れ): S_OK で最後のエラーを 0 にする。流れの参照は 1。HGLOBAL の
//!   鍵の数は変えない (GlobalFlags は流れを作った後も絵を読んだ後も 0)。
//! - OleLoadPicture(流れ, 0, FALSE, IID_IPicture, &絵): 流れの全てを JPEG として読み ([`jpeg`])、S_OK で最後の
//!   エラーを 0 にする。流れの参照は増やさない (後の Release が 0 を返す)。絵は下から上の 24 ビットの DIB の
//!   ビットマップ (灰色の JPEG も 24 ビットで B=G=R) で、HIMETRIC の大きさは画素の数を 96 DPI で換算して丸めた値
//!   (MulDiv(画素, 2540, 96))。
//! - IPicture の get_Type は PICTYPE_BITMAP (1)、get_Width・get_Height は HIMETRIC の大きさ、get_Handle は
//!   ビットマップのハンドル。
//! - Render は、絵と同じ画素の大きさで上下を返さない二つの形 (転送先の上下を返して転送元をそのまま、または
//!   転送先をそのままで転送元の上下を返す) を測り、どちらも絵をそのまま写して S_OK、最後のエラーは変えない。
//! - 流れの Release は参照が 0 になると HGLOBAL を解放し (後の GlobalSize は 0 と ERROR_INVALID_HANDLE)、最後の
//!   エラーを 0 にする。絵の Release は参照が 0 になるとビットマップを消し (後の GetObjectA は 0)、最後のエラーは変えない。get_* も最後の
//!   エラーを変えない。

pub mod jpeg;

use sake_cpu::integer::{low_u32};
use std::collections::BTreeMap;

use super::api::{Api, At, api, unsupported};
use super::com::{Interface, Slot};
use super::error::WinError;
use super::gdi::Hgdi;
use super::{Env, Reply, Windows, global, state};
use crate::end::End;
use crate::guest::Va;

/// OLE の絵の関数。
pub static APIS: [Api; 2] = [
    api!("ole32", "CreateStreamOnHGlobal", create_stream_on_hglobal, 3),
    api!("oleaut32", "OleLoadPicture", ole_load_picture, 5),
];

/// IStream (objidl.h の宣言の順)。
pub static ISTREAM: Interface = Interface {
    module: "ole32",
    name: "IStream",
    slots: &[
        Slot::Missing("IStream::QueryInterface"),
        Slot::Missing("IStream::AddRef"),
        Slot::Api(api!("ole32", "IStream::Release", stream_release, 1)),
        Slot::Api(api!("ole32", "IStream::Read", stream_read, 4)),
        Slot::Missing("IStream::Write"),
        Slot::Missing("IStream::Seek"),
        Slot::Missing("IStream::SetSize"),
        Slot::Missing("IStream::CopyTo"),
        Slot::Missing("IStream::Commit"),
        Slot::Missing("IStream::Revert"),
        Slot::Missing("IStream::LockRegion"),
        Slot::Missing("IStream::UnlockRegion"),
        Slot::Missing("IStream::Stat"),
        Slot::Missing("IStream::Clone"),
    ],
};

/// IPicture (ocidl.h の宣言の順)。
pub static IPICTURE: Interface = Interface {
    module: "oleaut32",
    name: "IPicture",
    slots: &[
        Slot::Missing("IPicture::QueryInterface"),
        Slot::Missing("IPicture::AddRef"),
        Slot::Api(api!("oleaut32", "IPicture::Release", picture_release, 1)),
        Slot::Api(api!("oleaut32", "IPicture::get_Handle", get_handle, 2)),
        Slot::Missing("IPicture::get_hPal"),
        Slot::Api(api!("oleaut32", "IPicture::get_Type", get_type, 2)),
        Slot::Api(api!("oleaut32", "IPicture::get_Width", get_width, 2)),
        Slot::Api(api!("oleaut32", "IPicture::get_Height", get_height, 2)),
        Slot::Api(api!("oleaut32", "IPicture::Render", render, 11)),
        Slot::Missing("IPicture::set_hPal"),
        Slot::Missing("IPicture::get_CurDC"),
        Slot::Missing("IPicture::SelectPicture"),
        Slot::Missing("IPicture::get_KeepOriginalFormat"),
        Slot::Missing("IPicture::put_KeepOriginalFormat"),
        Slot::Missing("IPicture::PictureChanged"),
        Slot::Missing("IPicture::SaveAsFile"),
        Slot::Missing("IPicture::get_Attributes"),
    ],
};

/// S_OK。
const S_OK: u32 = 0;
/// PICTYPE_BITMAP。
const PICTYPE_BITMAP: u32 = 1;
/// IID_IPicture {7BF80980-BF32-101A-8BBB-00AA00300CAB} の 16 バイト。
const IID_IPICTURE: [u8; 16] = [0x80, 0x09, 0xF8, 0x7B, 0x32, 0xBF, 0x1A, 0x10, 0x8B, 0xBB, 0x00, 0xAA, 0x00, 0x30, 0x0C, 0xAB];
/// HIMETRIC の 1 インチ (0.01 mm の数)。
const HIMETRIC_INCH: i32 = 2540;
/// 画面の DPI (GetDeviceCaps の LOGPIXELSX・LOGPIXELSY)。
const SCREEN_DPI: i32 = 96;

/// 読んだ絵。
#[derive(Clone, Copy, Debug)]
struct Picture {
    /// DIB のビットマップ。
    bitmap: Hgdi,
    /// 画素の幅と高さ。
    pixels: (u32, u32),
    /// HIMETRIC の幅と高さ。
    himetric: (i32, i32),
}

/// オブジェクトの種類。
#[derive(Clone, Copy, Debug)]
enum Kind {
    /// HGLOBAL の上の流れ。
    Stream {
        /// 動かせるブロックの手。
        global: u32,
        /// Release で HGLOBAL を解放するか (CreateStreamOnHGlobal の fDeleteOnRelease)。
        delete_on_release: bool,
        /// 読み書きの位置 (ブロックの初めからのバイト)。
        position: u64,
    },
    /// 絵。
    Picture(Picture),
}

/// 一つのオブジェクト。
#[derive(Clone, Copy, Debug)]
struct Object {
    /// 参照の数。
    refs: u32,
    /// 種類。
    kind: Kind,
}

/// 作った流れと絵 (COM の区画の番地から)。
#[derive(Debug, Default)]
pub struct Pictures {
    objects: BTreeMap<u32, Object>,
}

/// 画素の数を HIMETRIC にする。
///
/// # 契約
/// - 前: なし
/// - 拒む: 大きすぎる数なら `End`
/// - 後: MulDiv(画素, 2540, 96) (0 から遠い側へ丸める) @test(sake::olepicture olepicture::the_default_host_matches_windows)
fn himetric(api: &'static str, pixels: u32) -> Result<i32, End> {
    let pixels = i32::try_from(pixels).map_err(|_| unsupported(api, "大きすぎる絵"))?;
    let value = super::muldiv::mul_div(pixels, HIMETRIC_INCH, SCREEN_DPI);
    if value < 0 {
        return Err(unsupported(api, "大きすぎる絵"));
    }
    Ok(value)
}

/// ゲストへ書く。書けなければ扱わない使い方。
///
/// # 契約
/// - 前: なし
/// - 拒む: 書けなければ `End` (Windows で測っていない)
/// - 後: `addr` へ `bytes` を書いた
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn put(win: &Windows, env: &mut Env<'_>, at: At, _api: &'static str, addr: u32, bytes: &[u8], null_answer: u32) -> Result<Result<(), Reply>, End> {
    // 実機: NULL の出力先は graceful な失敗 — oleaut32 は E_POINTER (membad プローブの ipic.width_outnull/oleload.nullout)、
    // ole32 の CreateStreamOnHGlobal は E_INVALIDARG (cstream.outnull)。
    if addr == 0 {
        return Ok(Err(Reply::Return(null_answer)));
    }
    // 実機: 書けない出力先は access violation (membad プローブの ipic.width_outwild)。
    if let Err(fault) = env.mem(win.process, |mem| mem.write(Va::new(addr), bytes))? {
        return Ok(Err(Reply::Raise(super::access_violation(at.eip, fault))));
    }
    Ok(Ok(()))
}

/// 新しいオブジェクトを作る。
///
/// # 契約
/// - 前: なし
/// - 拒む: COM の区画を作れなければ `End` (尽きれば `Limit`)
/// - 後: `interface` の区画を作り、参照 1 の `kind` として覚えて、その番地を返す
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 区画を作る途中で止まる。オブジェクトは覚えない
fn new_object(win: &mut Windows, env: &mut Env<'_>, interface: &'static Interface, kind: Kind) -> Result<u32, End> {
    let addr = win.com_new(env, interface)?.map_err(End::Limit)?;
    win.pictures.objects.insert(addr, Object { refs: 1, kind });
    Ok(addr)
}

/// # 契約
/// - 前: なし
/// - 拒む: NULL の HGLOBAL (新しく確保する)、動かせるブロックでない手 (Windows で測っていない)、
///   NULL か書けない出力先なら `End`。区画が尽きれば `Limit`
/// - 後: 参照 1 の流れを作って出力先へ書き、最後のエラーを 0 にして S_OK @test(sake::olepicture olepicture::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 流れを作った後で書けずに止まる (流れは残る)
fn create_stream_on_hglobal(win: &mut Windows, env: &mut Env<'_>, at: At, [memory, delete, out]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "CreateStreamOnHGlobal";
    if memory == 0 {
        return Err(unsupported(API, "NULL の HGLOBAL (新しく確保する)"));
    }
    // 実機は fDeleteOnRelease が FALSE でも流れを作る — 解放するかどうかの違いだけ (membad プローブの
    // istream.control は 0 で作っても S_OK)。
    global::moveable_contents(win, API, memory)?;
    let stream = new_object(win, env, &ISTREAM, Kind::Stream { global: memory, delete_on_release: delete != 0, position: 0 })?;
    match put(win, env, at, API, out, &stream.to_le_bytes(), 0x8007_0057)? {
        Ok(()) => {}
        Err(reply) => return Ok(reply),
    }
    win.set_last_error(env, at.thread, WinError::SUCCESS)?;
    Ok(Reply::Return(S_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 流れでない、lSize が 0 でない、fRunmode が TRUE、IID_IPicture でない (Windows で測っていない)、読めない IID、
///   JPEG として扱えない中身 ([`jpeg::decode`] の理由)、NULL か書けない出力先なら `End`。場所やオブジェクトが尽きれば `Limit`
/// - 後: 流れの HGLOBAL の全てを JPEG として読み、下から上の 24 ビットの DIB のビットマップの絵を参照 1 で作って出力先へ書き、
///   最後のエラーを 0 にして S_OK。流れの参照は変えない @test(sake::olepicture olepicture::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — ビットマップや絵を作った後で書けずに止まる
fn ole_load_picture(win: &mut Windows, env: &mut Env<'_>, at: At, [stream, size, run_mode, iid, out]: [u32; 5]) -> Result<Reply, End> {
    const API: &str = "OleLoadPicture";
    // 実機: NULL の流れは E_POINTER (membad プローブの oleload.nullstream)。
    if stream == 0 {
        return Ok(Reply::Return(0x8000_4003));
    }
    // 実機: NULL の出力先は中身を読む前に E_POINTER (membad プローブの oleload.nullout)。
    if out == 0 {
        return Ok(Reply::Return(0x8000_4003));
    }
    let Some(Object { kind: Kind::Stream { global: memory, .. }, .. }) = win.pictures.objects.get(&stream).copied() else {
        return Err(unsupported(API, "CreateStreamOnHGlobal の流れでない IStream"));
    };
    if size != 0 {
        return Err(unsupported(API, "0 でない lSize"));
    }
    if run_mode != 0 {
        return Err(unsupported(API, "fRunmode が TRUE"));
    }
    let mut guid = [0u8; 16];
    if env.mem(win.process, |mem| mem.read(Va::new(iid), &mut guid))?.is_err() {
        return Err(unsupported(API, "読めない IID"));
    }
    if guid != IID_IPICTURE {
        return Err(unsupported(API, "IID_IPicture でない IID"));
    }
    let (data, len) = global::moveable_contents(win, API, memory)?;
    let mut bytes = vec![0u8; crate::guest::host_len(len)];
    if env.mem(win.process, |mem| mem.read(Va::new(data), &mut bytes))?.is_err() {
        return Err(state("動かせるブロックの中身を読めない"));
    }
    // 実機: 画像として読めない中身は 0x800a01e1 (membad プローブの oleload.notimage)。
    // BMP・GIF など JPEG でなくても OLE の読める形式は扱わない使い方のまま — まじないの無いものだけ graceful に失敗させる。
    let looks_like_image = bytes.get(..2) == Some(&[0xFF, 0xD8])
        || bytes.get(..2) == Some(&[0x42, 0x4D])
        || bytes.get(..3) == Some(&[0x47, 0x49, 0x46])
        || bytes.get(..4) == Some(&[0x89, 0x50, 0x4E, 0x47])
        || bytes.get(..4) == Some(&[0x01, 0x00, 0x00, 0x00])
        || bytes.get(..4) == Some(&[0xD7, 0xCD, 0xC6, 0x9A]);
    if !looks_like_image {
        return Ok(Reply::Return(0x800a_01e1));
    }
    let image = jpeg::decode(&bytes).map_err(|refusal| match refusal {
        jpeg::Refusal::Unsupported(why) => unsupported(API, why),
        jpeg::Refusal::Invariant(why) => state(why),
    })?;
    let bitmap = super::gdi::api::picture_dib(win, env, API, image.width, image.height, &image.bgr)?;
    let picture = Picture { bitmap, pixels: (image.width, image.height), himetric: (himetric(API, image.width)?, himetric(API, image.height)?) };
    let addr = new_object(win, env, &IPICTURE, Kind::Picture(picture))?;
    match put(win, env, at, API, out, &addr.to_le_bytes(), 0x8000_4003)? {
        Ok(()) => {}
        Err(reply) => return Ok(reply),
    }
    win.set_last_error(env, at.thread, WinError::SUCCESS)?;
    Ok(Reply::Return(S_OK))
}

/// 参照を一つ減らし、0 になったらオブジェクトを外して区画を空ける。
///
/// # 契約
/// - 前: なし
/// - 拒む: このモジュールのオブジェクトでないか参照が 0 なら `End`
/// - 後: 残りの数と、0 になったなら外したオブジェクトの種類
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 外した後で区画を空ける途中で止まる
fn drop_ref(win: &mut Windows, env: &mut Env<'_>, api: &'static str, this: u32) -> Result<(u32, Option<Kind>), End> {
    let object = win.pictures.objects.get_mut(&this).ok_or(unsupported(api, "流れか絵でないポインタ"))?;
    let refs = object.refs.checked_sub(1).ok_or(state("参照の数が 0 のオブジェクト"))?;
    if refs > 0 {
        object.refs = refs;
        return Ok((refs, None));
    }
    let removed = win.pictures.objects.remove(&this).ok_or(state("流れか絵が無い"))?;
    win.com_free(env, this)?;
    Ok((0, Some(removed.kind)))
}

/// # 契約
/// - 前: なし
/// - 拒む: 流れでなければ `End`
/// - 後: 参照を一つ減らして残りの数を返す。0 になれば HGLOBAL を解放して最後のエラーを 0 にする @test(sake::olepicture olepicture::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 外した後で解放か最後のエラーを書く途中で止まる
fn stream_release(win: &mut Windows, env: &mut Env<'_>, at: At, [this]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "IStream::Release";
    if !matches!(win.pictures.objects.get(&this), Some(Object { kind: Kind::Stream { .. }, .. })) {
        return Err(unsupported(API, "流れでないポインタ"));
    }
    let (refs, removed) = drop_ref(win, env, API, this)?;
    if let Some(Kind::Stream { global: memory, delete_on_release: true, .. }) = removed {
        global::free_moveable(win, env, at, API, memory)?;
        win.set_last_error(env, at.thread, WinError::SUCCESS)?;
    }
    Ok(Reply::Return(refs))
}

/// 流れの this を検査する。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めるが登録の無いポインタか、流れでないオブジェクトなら `End`
/// - 後: 流れなら `Ok` の内側。読めないメモリなら access violation の答え
/// - 変える: env, win
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
fn stream_checked(win: &mut Windows, env: &mut Env<'_>, at: At, api: &'static str, this: u32) -> Result<Result<(), Reply>, End> {
    // 実機 (ole32) は登録の無い this でも流れの中の欄を指し子として辿り、辿った先を読めなければ
    // access violation となる (membad プローブの istream.null/zeros — zeros では先が 0 で潰れる)。
    // 再現は深さ 1 の連鎖: 欄を読み、その値の先を読む。両方読める中身は仕組まれた縁で Unsupported に残す。
    if !win.pictures.objects.contains_key(&this) {
        let field = match crate::win::api::read_bytes::<4>(win, env, at, this.wrapping_add(4))? {
            Ok(bytes) => u32::from_le_bytes(bytes),
            Err(reply) => return Ok(Err(reply)),
        };
        match crate::win::api::read_bytes::<4>(win, env, at, field)? {
            Ok(_) => return Err(unsupported(api, "読めるが流れか絵でないポインタ")),
            Err(reply) => return Ok(Err(reply)),
        }
    }
    if !matches!(win.pictures.objects.get(&this), Some(Object { kind: Kind::Stream { .. }, .. })) {
        return Err(unsupported(api, "流れでないポインタ"));
    }
    Ok(Ok(()))
}

/// 流れの位置を書き換えられる形で貸す。
///
/// # 契約
/// - 前: [`stream_checked`] を通った this
/// - 拒む: 流れが無ければ `End` (前を守れば起きない)
/// - 後: (ブロックの手、位置を書き換えられる形)
/// - 変える: win.pictures
/// - 失敗: 何も変えない
fn stream_position<'a>(win: &'a mut Windows, api: &'static str, this: u32) -> Result<(u32, &'a mut u64), End> {
    match win.pictures.objects.get_mut(&this) {
        Some(Object { kind: Kind::Stream { global, position, .. }, .. }) => Ok((*global, position)),
        _ => Err(unsupported(api, "流れでないポインタ")),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: 流れでない、読めない・書けない入れ物なら `End`
/// - 後: 位置からブロックの終わりまでのバイトを写して、読んだ数を書き、位置を進めて S_OK
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 読み書きの途中で止まる
fn stream_read(win: &mut Windows, env: &mut Env<'_>, at: At, [this, buf, count, got_out]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "IStream::Read";
    match stream_checked(win, env, at, API, this)? {
        Ok(()) => {}
        Err(reply) => return Ok(reply),
    }
    let (global, position) = stream_position(win, API, this)?;
    let position = *position;
    let (data, size) = global::moveable_contents(win, API, global)?;
    let remaining = u64::from(size).saturating_sub(position);
    let reading = u64::from(count).min(remaining);
    let start = u32::try_from(position).map_err(|_| unsupported(API, "4 GiB を超える位置"))?;
    let len = usize::try_from(reading).map_err(|_| unsupported(API, "4 GiB を超える位置"))?;
    let bytes = match crate::win::api::read_vec(win, env, at, data.wrapping_add(start), len)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    if let Err(reply) = crate::win::api::write_guest(win, env, at, buf, &bytes)? {
        return Ok(reply);
    }
    if got_out != 0
        && let Err(reply) = crate::win::api::write_guest(win, env, at, got_out, &low_u32(reading).to_le_bytes())? {
            return Ok(reply);
        }
    stream_position(win, API, this)?.1.clone_from(&position.wrapping_add(reading));
    Ok(Reply::Return(S_OK))
}

/// 絵の状態。
///
/// # 契約
/// - 前: なし
/// - 拒む: 絵でなければ `End`
/// - 後: その絵
/// - 失敗: 何も変えない
fn picture(win: &Windows, api: &'static str, this: u32) -> Result<Picture, End> {
    match win.pictures.objects.get(&this) {
        Some(Object { kind: Kind::Picture(picture), .. }) => Ok(*picture),
        Some(Object { kind: Kind::Stream { .. }, .. }) | None => Err(unsupported(api, "絵でないポインタ")),
    }
}

/// 絵の this のメモリを検査する。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 読めないメモリなら access violation の答え。登録されていれば None、読めるが登録の無いメモリなら
///   オブジェクトの欄として読んだ値 (実機は検査せず欄を返す — membad プローブの ipic.width_zeros は zeros の欄で成功する)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りる。ゲストの状態は変えない
fn picture_memory_checked(win: &Windows, env: &mut Env<'_>, at: At, api: &'static str, this: u32) -> Result<Result<Option<u32>, Reply>, End> {
    let _ = api;
    if !win.pictures.objects.contains_key(&this) {
        // 実機 (oleaut32) は欄を読んで返す — 幅と高さの欄はオブジェクトの 8・12 の辺りにあると見える。
        // zeros ではどの欄も 0 なので大きさ 0 で成功する。読めなければ access violation を伝播する。
        match crate::win::api::read_bytes::<4>(win, env, at, this.wrapping_add(8))? {
            Ok(bytes) => return Ok(Ok(Some(u32::from_le_bytes(bytes)))),
            Err(reply) => return Ok(Err(reply)),
        }
    }
    Ok(Ok(None))
}

/// 登録されたオブジェクトの this かを確かめる。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めるが登録の無いポインタなら `End` (測られていない使い方の縁)
/// - 後: 読めないメモリなら access violation の答え。登録されていれば `Ok` の内側
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りる。ゲストの状態は変えない
fn picture_registered(win: &Windows, env: &mut Env<'_>, at: At, api: &'static str, this: u32) -> Result<Result<(), Reply>, End> {
    match picture_memory_checked(win, env, at, api, this)? {
        Ok(None) => Ok(Ok(())),
        Ok(Some(_)) => Err(unsupported(api, "読めるが絵か流れでないポインタ")),
        Err(reply) => Ok(Err(reply)),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: 絵でなければ `End`
/// - 後: 参照を一つ減らして残りの数を返す。0 になればビットマップを消す。最後のエラーは変えない @test(sake::olepicture olepicture::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 外した後で消す途中で止まる
fn picture_release(win: &mut Windows, env: &mut Env<'_>, at: At, [this]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "IPicture::Release";
    match picture_registered(win, env, at, API, this)? {
        Ok(()) => {}
        Err(reply) => return Ok(reply),
    }
    picture(win, API, this)?;
    let (refs, removed) = drop_ref(win, env, API, this)?;
    if let Some(Kind::Picture(picture)) = removed {
        super::gdi::api::delete_dib(win, env, API, picture.bitmap)?;
    }
    Ok(Reply::Return(refs))
}

/// # 契約
/// - 前: なし
/// - 拒む: 絵でない、NULL か書けない出力先なら `End`
/// - 後: ビットマップのハンドルを書いて S_OK。最後のエラーは変えない @test(sake::olepicture olepicture::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_handle(win: &mut Windows, env: &mut Env<'_>, at: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IPicture::get_Handle";
    match picture_registered(win, env, at, API, this)? {
        Ok(()) => {}
        Err(reply) => return Ok(reply),
    }
    let picture = picture(win, API, this)?;
    match put(win, env, at, API, out, &picture.bitmap.0.to_le_bytes(), 0x8000_4003)? {
        Ok(()) => {}
        Err(reply) => return Ok(reply),
    }
    Ok(Reply::Return(S_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 絵でない、NULL か書けない出力先なら `End`
/// - 後: PICTYPE_BITMAP の 16 ビットを書いて S_OK。最後のエラーは変えない @test(sake::olepicture olepicture::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_type(win: &mut Windows, env: &mut Env<'_>, at: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IPicture::get_Type";
    match picture_registered(win, env, at, API, this)? {
        Ok(()) => {}
        Err(reply) => return Ok(reply),
    }
    picture(win, API, this)?;
    match put(win, env, at, API, out, &u16::try_from(PICTYPE_BITMAP).map_err(|_| state("絵の種類"))?.to_le_bytes(), 0x8000_4003)? {
        Ok(()) => {}
        Err(reply) => return Ok(reply),
    }
    Ok(Reply::Return(S_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 絵でない、NULL か書けない出力先なら `End`
/// - 後: HIMETRIC の幅を書いて S_OK。最後のエラーは変えない @test(sake::olepicture olepicture::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_width(win: &mut Windows, env: &mut Env<'_>, at: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IPicture::get_Width";
    let memory = match picture_memory_checked(win, env, at, API, this)? {
        Ok(memory) => memory,
        Err(reply) => return Ok(reply),
    };
    let width = match memory {
        None => picture(win, API, this)?.himetric.0,
        Some(wild) => wild.cast_signed(),
    };
    match put(win, env, at, API, out, &width.to_le_bytes(), 0x8000_4003)? {
        Ok(()) => {}
        Err(reply) => return Ok(reply),
    }
    Ok(Reply::Return(S_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 絵でない、NULL か書けない出力先なら `End`
/// - 後: HIMETRIC の高さを書いて S_OK。最後のエラーは変えない @test(sake::olepicture olepicture::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_height(win: &mut Windows, env: &mut Env<'_>, at: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IPicture::get_Height";
    let memory = match picture_memory_checked(win, env, at, API, this)? {
        Ok(memory) => memory,
        Err(reply) => return Ok(reply),
    };
    let height = match memory {
        None => picture(win, API, this)?.himetric.1,
        Some(wild) => wild.cast_signed(),
    };
    match put(win, env, at, API, out, &height.to_le_bytes(), 0x8000_4003)? {
        Ok(()) => {}
        Err(reply) => return Ok(reply),
    }
    Ok(Reply::Return(S_OK))
}

/// Render の測った形の、絵を写す左上の論理の座標。
///
/// # 契約
/// - 前: なし
/// - 拒む: 転送先の大きさが絵の画素の大きさでない、転送元が絵の全体でない、上下を返す (二度返すか一度も返さない形を除く)、
///   左右を返す形なら `None` (Windows で測っていない)
/// - 後: 転送先の上下を返して転送元をそのまま (x, y, w, -h, 0, 0, W, H) なら (x, y - h)、転送先をそのままで転送元の上下を返す
///   (x, y, w, h, 0, H, W, -H) なら (x, y) @test(sake::olepicture olepicture::the_default_host_matches_windows)
fn placement(picture: &Picture, [x, y, cx, cy, src_x, src_y, src_cx, src_cy]: [i32; 8]) -> Option<(i32, i32)> {
    let (width, height) = (i32::try_from(picture.pixels.0).ok()?, i32::try_from(picture.pixels.1).ok()?);
    let (hm_width, hm_height) = picture.himetric;
    if cx != width || src_x != 0 || src_cx != hm_width {
        return None;
    }
    if cy == height.checked_neg()? && src_y == 0 && src_cy == hm_height {
        return Some((x, y.checked_sub(height)?));
    }
    if cy == height && src_y == hm_height && src_cy == hm_height.checked_neg()? {
        return Some((x, y));
    }
    None
}

/// # 契約
/// - 前: なし
/// - 拒む: 絵でない、NULL でない prcWBounds (メタファイルの DC)、`placement` の拒む形、[`super::gdi::draw_bitmap`] の拒むものは `End`
/// - 後: 絵を DC へそのまま写して S_OK。最後のエラーは変えない @test(sake::olepicture olepicture::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 写す途中で止まる
fn render(win: &mut Windows, env: &mut Env<'_>, at: At, [this, dc, x, y, cx, cy, src_x, src_y, src_cx, src_cy, bounds]: [u32; 11]) -> Result<Reply, End> {
    const API: &str = "IPicture::Render";
    match picture_registered(win, env, at, API, this)? {
        Ok(()) => {}
        Err(reply) => return Ok(reply),
    }
    let picture = picture(win, API, this)?;
    if bounds != 0 {
        return Err(unsupported(API, "NULL でない prcWBounds (メタファイルの DC)"));
    }
    let args = [x, y, cx, cy, src_x, src_y, src_cx, src_cy].map(u32::cast_signed);
    let origin = placement(&picture, args).ok_or(unsupported(API, "絵と違う大きさ・絵の一部・左右か上下を返す描画"))?;
    super::gdi::draw_bitmap(win, env, API, dc, origin, picture.bitmap)?;
    Ok(Reply::Return(S_OK))
}
