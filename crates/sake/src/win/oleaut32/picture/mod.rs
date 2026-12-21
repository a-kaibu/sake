//! OLE の絵: oleaut32 の `OleLoadPicture` (ole32 の流れ [`crate::win::ole32::stream`] の JPEG を読んだ IPicture)。
//!
//! 全て Windows 実機 (guest/olepicture.golden) で測った。
//! - OleLoadPicture(流れ, 0, FALSE, IID_IPicture, &絵): 流れの全てを JPEG として読み ([`jpeg`])、S_OK で最後の
//!   エラーを 0 にする。流れの参照は増やさない (後の Release が 0 を返す)。絵は下から上の 24 ビットの DIB の
//!   ビットマップ (灰色の JPEG も 24 ビットで B=G=R) で、HIMETRIC の大きさは画素の数を 96 DPI で換算して丸めた値
//!   (MulDiv(画素, 2540, 96))。
//! - IPicture の get_Type は PICTYPE_BITMAP (1)、get_Width・get_Height は HIMETRIC の大きさ、get_Handle は
//!   ビットマップのハンドル。
//! - Render は、絵と同じ画素の大きさで上下を返さない二つの形 (転送先の上下を返して転送元をそのまま、または
//!   転送先をそのままで転送元の上下を返す) を測り、どちらも絵をそのまま写して S_OK、最後のエラーは変えない。
//! - 絵の Release は参照が 0 になるとビットマップを消し (後の GetObjectA は 0)、最後のエラーは変えない。get_* も最後の
//!   エラーを変えない。

pub mod jpeg;

use crate::win::cases::Oleaut32Case;
use crate::win::abi::{self, Guest};

use crate::win::api::{Api, api, unsupported};
use crate::win::ole32::com::{Counted, Interface, S_OK, Slot, com_out};
use crate::win::error::WinError;
use crate::win::gdi32::Hgdi;
use crate::win::ctx::Ctx;
use crate::win::{Reply, state};
use crate::win::oleaut32::Oleaut32;
use crate::end::End;
use crate::guest::Va;

/// OLE の絵の関数。
pub static APIS: [Api; 1] = [
    api!(Oleaut32, "OleLoadPicture", ole_load_picture),
];

/// IPicture (ocidl.h の宣言の順)。
pub static IPICTURE: Interface = Interface {
    module: crate::win::api::Dll::Oleaut32,
    name: "IPicture",
    slots: &[
        Slot::Missing("IPicture::QueryInterface"),
        Slot::Missing("IPicture::AddRef"),
        Slot::Api(api!(Oleaut32, "IPicture::Release", picture_release)),
        Slot::Api(api!(Oleaut32, "IPicture::get_Handle", get_handle)),
        Slot::Missing("IPicture::get_hPal"),
        Slot::Api(api!(Oleaut32, "IPicture::get_Type", get_type)),
        Slot::Api(api!(Oleaut32, "IPicture::get_Width", get_width)),
        Slot::Api(api!(Oleaut32, "IPicture::get_Height", get_height)),
        Slot::Api(api!(Oleaut32, "IPicture::Render", render)),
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
pub struct Picture {
    /// DIB のビットマップ。
    bitmap: Hgdi,
    /// 画素の幅と高さ。
    pixels: (u32, u32),
    /// HIMETRIC の幅と高さ。
    himetric: (i32, i32),
}

/// 作った絵 (COM の区画の番地から)。
pub type Pictures = Counted<Picture>;

/// 画素の数を HIMETRIC にする。
///
/// # 契約
/// - 拒む: 大きすぎる数なら `End`
/// - 後: MulDiv(画素, 2540, 96) (0 から遠い側へ丸める) @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&str, u32) -> Result<i32, End>)]
fn himetric(api: &'static str, pixels: u32) -> Result<i32, End> {
    let pixels = i32::try_from(pixels).map_err(|_| unsupported(api, Oleaut32Case::PictureTooLarge))?;
    let value = crate::win::kernel32::muldiv::mul_div(pixels, HIMETRIC_INCH, SCREEN_DPI);
    if value < 0 {
        return Err(unsupported(api, Oleaut32Case::PictureTooLarge));
    }
    Ok(value)
}

/// # 契約
/// - 拒む: 流れでない、lSize が 0 でない、fRunmode が TRUE、IID_IPicture でない (Windows で測っていない)、読めない IID、
///   JPEG として扱えない中身 ([`jpeg::decode`] の理由)、NULL か書けない出力先なら `End`。場所やオブジェクトが尽きれば `Limit`
/// - 後: 流れの HGLOBAL の全てを JPEG として読み、下から上の 24 ビットの DIB のビットマップの絵を参照 1 で作って出力先へ書き、
///   最後のエラーを 0 にして S_OK。流れの参照は変えない @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ビットマップや絵を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn ole_load_picture(ctx: &mut Ctx<'_, '_, Oleaut32>, (stream, size, run_mode, iid, out): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "OleLoadPicture";
    let Some(memory) = crate::win::oleaut32::needs::hglobal(ctx, stream) else {
        return Err(unsupported(API, Oleaut32Case::StreamNotFromHglobal));
    };
    if size != 0 {
        return Err(unsupported(API, Oleaut32Case::NonzeroSizeArg));
    }
    if run_mode != 0 {
        return Err(unsupported(API, Oleaut32Case::RunMode));
    }
    let mut guid = [0u8; 16];
    if abi::read_into(ctx.process(), ctx.env(), Va::new(iid), &mut guid).or_fault()?.is_err() {
        return Err(unsupported(API, Oleaut32Case::UnreadableIid));
    }
    if guid != IID_IPICTURE {
        return Err(unsupported(API, Oleaut32Case::OtherPictureIid));
    }
    let (data, len) = crate::win::oleaut32::needs::picture_contents(ctx, API, memory)?;
    let mut bytes = vec![0u8; crate::guest::host_len(len)];
    if abi::read_into(ctx.process(), ctx.env(), Va::new(data), &mut bytes).or_fault()?.is_err() {
        return Err(state("動かせるブロックの中身を読めない"));
    }
    let image = jpeg::decode(&bytes).map_err(|refusal| match refusal {
        jpeg::Refusal::Unsupported(why) => unsupported(API, why),
        jpeg::Refusal::Invariant(why) => state(why),
    })?;
    let bitmap = crate::win::oleaut32::needs::picture_dib(ctx, API, image.width, image.height, &image.bgr)?;
    let picture = Picture { bitmap, pixels: (image.width, image.height), himetric: (himetric(API, image.width)?, himetric(API, image.height)?) };
    let addr = ctx.com_object(&IPICTURE)?;
    ctx.dll_mut().pictures.counted_insert(addr, picture);
    com_out(ctx.process(), ctx.env(), API, out, &addr.to_le_bytes())?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(S_OK))
}

/// 絵の状態。
///
/// # 契約
/// - 拒む: 絵でなければ `End`
/// - 後: その絵
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Oleaut32>, &str, u32) -> Result<Picture, End>)]
fn picture(ctx: &Ctx<'_, '_, Oleaut32>, api: &'static str, this: u32) -> Result<Picture, End> {
    ctx.dll().pictures.counted_value(this).ok_or(unsupported(api, Oleaut32Case::NotPicture))
}

/// # 契約
/// - 拒む: 絵でなければ `End`
/// - 後: 参照を一つ減らして残りの数を返す。0 になればビットマップを消す。最後のエラーは変えない @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 外した後で消す途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32,)) -> Result<Reply, End>)]
fn picture_release(ctx: &mut Ctx<'_, '_, Oleaut32>, (this,): (u32,)) -> Result<Reply, End> {
    const API: &str = "IPicture::Release";
    picture(ctx, API, this)?;
    let (refs, removed) = ctx.dll_mut().pictures.counted_release(this)?;
    if let Some(picture) = removed {
        ctx.free_com_object(this)?;
        crate::win::oleaut32::needs::delete_dib(ctx, API, picture.bitmap)?;
    }
    Ok(Reply::Return(refs))
}

/// # 契約
/// - 拒む: 絵でない、NULL か書けない出力先なら `End`
/// - 後: ビットマップのハンドルを書いて S_OK。最後のエラーは変えない @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32)) -> Result<Reply, End>)]
fn get_handle(ctx: &mut Ctx<'_, '_, Oleaut32>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IPicture::get_Handle";
    let picture = picture(ctx, API, this)?;
    com_out(ctx.process(), ctx.env(), API, out, &picture.bitmap.0.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// # 契約
/// - 拒む: 絵でない、NULL か書けない出力先なら `End`
/// - 後: PICTYPE_BITMAP の 16 ビットを書いて S_OK。最後のエラーは変えない @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32)) -> Result<Reply, End>)]
fn get_type(ctx: &mut Ctx<'_, '_, Oleaut32>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IPicture::get_Type";
    picture(ctx, API, this)?;
    com_out(ctx.process(), ctx.env(), API, out, &u16::try_from(PICTYPE_BITMAP).map_err(|_| state("絵の種類"))?.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// # 契約
/// - 拒む: NULL か書けない出力先なら `End`
/// - 後: HIMETRIC の幅を書いて S_OK。最後のエラーは変えない。絵でない this でも実機 (oleaut32) は
///   オブジェクトの欄 (+8) を読んで返す (membad プローブの ipic.width_zeros は zeros の欄で成功する) —
///   読めなければ access violation の答え @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32)) -> Result<Reply, End>)]
fn get_width(ctx: &mut Ctx<'_, '_, Oleaut32>, (this, out): (u32, u32)) -> Result<Reply, End> {
    himetric_out(ctx, "IPicture::get_Width", this, out, Side::Width)
}

/// # 契約
/// - 拒む: NULL か書けない出力先なら `End`
/// - 後: HIMETRIC の高さを書いて S_OK。最後のエラーは変えない。絵でない this でも実機 (oleaut32) は
///   オブジェクトの欄 (+8) を読んで返す (membad プローブの ipic.width_zeros — 幅と高さの欄は
///   オブジェクトの 8・12 の辺りにあると見えるが、zeros ではどの欄も 0 なので +8 の読みで再現する) —
///   読めなければ access violation の答え @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32)) -> Result<Reply, End>)]
fn get_height(ctx: &mut Ctx<'_, '_, Oleaut32>, (this, out): (u32, u32)) -> Result<Reply, End> {
    himetric_out(ctx, "IPicture::get_Height", this, out, Side::Height)
}

/// 絵の HIMETRIC の大きさのどちらの辺か。
#[derive(Clone, Copy)]
enum Side {
    Width,
    Height,
}

/// 絵の HIMETRIC の辺 `side` を `out` に書いて S_OK。
///
/// # 契約
/// - 拒む: 絵でない、NULL か書けない出力先なら `End`
/// - 後: HIMETRIC の幅か高さを書いて S_OK。最後のエラーは変えない
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32, u32, Side) -> Result<Reply, End>)]
fn himetric_out(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, this: u32, out: u32, side: Side) -> Result<Reply, End> {
    let (width, height) = match ctx.dll().pictures.counted_value(this) {
        Some(picture) => picture.himetric,
        None => {
            // 実機は this を検証しない — 表に無い指し子なら +8 の欄を野生に読む (membad プローブの olepicture 族)。
            let at = ctx.at();
            match abi::read_value::<u32>(ctx.process(), ctx.env(), Va::new(this.wrapping_add(8))).or_raise(at)? {
                Ok(wild) => (wild.cast_signed(), wild.cast_signed()),
                Err(reply) => return Ok(reply),
            }
        }
    };
    let value = match side {
        Side::Width => width,
        Side::Height => height,
    };
    com_out(ctx.process(), ctx.env(), api, out, &value.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// Render の測った形の、絵を写す左上の論理の座標。
///
/// # 契約
/// - 拒む: 転送先の大きさが絵の画素の大きさでない、転送元が絵の全体でない、上下を返す (二度返すか一度も返さない形を除く)、
///   左右を返す形なら `None` (Windows で測っていない)
/// - 後: 転送先の上下を返して転送元をそのまま (x, y, w, -h, 0, 0, W, H) なら (x, y - h)、転送先をそのままで転送元の上下を返す
///   (x, y, w, h, 0, H, W, -H) なら (x, y) @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Picture, [i32; 8]) -> Option<(i32, i32)>)]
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
/// - 拒む: 絵でない、NULL でない prcWBounds (メタファイルの DC)、`placement` の拒む形、[`crate::win::gdi32::draw_bitmap`] の拒むものは `End`
/// - 後: 絵を DC へそのまま写して S_OK。最後のエラーは変えない @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn render(ctx: &mut Ctx<'_, '_, Oleaut32>, (this, dc, x, y, cx, cy, src_x, src_y, src_cx, src_cy, bounds): (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IPicture::Render";
    let picture = picture(ctx, API, this)?;
    if bounds != 0 {
        return Err(unsupported(API, Oleaut32Case::MetafileBounds));
    }
    let args = [x, y, cx, cy, src_x, src_y, src_cx, src_cy].map(u32::cast_signed);
    let origin = placement(&picture, args).ok_or(unsupported(API, Oleaut32Case::RenderPartOrFlipped))?;
    crate::win::oleaut32::needs::draw_bitmap(ctx, API, dc, origin, picture.bitmap)?;
    Ok(Reply::Return(S_OK))
}
