//! gdiplus が他の DLL とプロセス全体に頼むこと。gdiplus の処理の関数が自分の状態 ([`super::Gdiplus`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake_gdi32::draw::{Lent, Sheet};
use sake_gdiplus_rules::clip;
use std::ops::Range;
use sake::win::args::ComObject;
use sake::win::ole32::flow::Seek;
use sake::win::geom::Point;
use sake_gdi32::Gdi;
use sake::end::End;
use sake::guest::Va;
use sake::host::HostPath;
use sake::svc::files::FileKey;
use sake::win::Reply;
use sake::win::TlsReason;
use sake::win::ctx::Ctx;
use sake::win::api::unsupported;
use crate::cases::GdiplusCase;
use sake::win::error::WinError;
use sake_gdi32::text::sysface::{Face, FontFile};
use sake_gdi32::{Hgdi, Object, api};
use sake::win::kernel32::folders::{Chars, Named, read_path_in};
use sake::win::ole32::flow;

use super::Gdiplus;

/// スレッドが始まるときに知らせる DLL の初期化の関数か TLS の関数が、プロセスにあるか。
///
/// # 契約
/// - 拒む: TLS の関数の表を読めなければ `End`
/// - 後: 知らせる関数が一つでもあれば真 @test(sake::guests gdipstart::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読む途中で止まる (ゲストのメモリは読むだけ)
pub(super) fn threads_are_watched(ctx: &mut Ctx<'_, '_, Gdiplus>) -> Result<bool, End> {
    let (win, env) = ctx.whole();
    Ok(!win.notices(env, TlsReason::ThreadAttach)?.is_empty())
}

/// GDI のハンドル `dc` が DC か。
///
/// # 契約
/// - 拒む: gdi32 に無いハンドルなら `None`
/// - 後: DC なら真、他の GDI の物なら偽 @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ハンドルはゲストの値でどの値でも
pub(super) fn is_dc(ctx: &Ctx<'_, '_, Gdiplus>, dc: u32) -> Option<bool> {
    ctx.under().gdi.get(Hgdi(dc)).map(|object| matches!(object, Object::Dc(_)))
}

/// DC `dc` にプログラムが選んでいる切り抜き。選んでいなければ限りが無い。
///
/// # 契約
/// - 後: [`sake_gdi32::draw::program_clip`] の長方形を合わせた領域 @test(sake::guests gdipvis::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ハンドルはゲストの値でどの値でも
pub(super) fn program_clip(ctx: &Ctx<'_, '_, Gdiplus>, dc: u32) -> clip::Area {
    match sake_gdi32::draw::program_clip(&ctx.under().gdi, Hgdi(dc)) {
        Some(rects) => covering(rects),
        None => clip::Area::everything(),
    }
}

/// gdi32 の長方形の並びを合わせた領域。
///
/// # 契約
/// - 後: [`clip::covering`] の答え @test(sake::guests gdipvis::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長方形はどれでも
pub(super) fn covering(rects: &[sake_gdi32::surface::Area]) -> clip::Area {
    clip::covering(&rects.iter().map(|rect| [rect.left, rect.top, rect.right, rect.bottom]).collect::<Vec<_>>())
}

/// GDI+ の描く先 `sheet` を借りる。
///
/// # 契約
/// - 拒む: 向きか原点を変えた DC、gdi32 が描けない DC、32 ビットの色でない面なら `PaintedDevice` などの `End`
/// - 後: [`sake_gdi32::draw::lend_unclipped`] の答え @test(sake::guests gdipddb::the_default_host_matches_windows) @test(sake::guests gdipdc::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ハンドルはゲストの値でどの値でも
pub(super) fn lent(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, sheet: Sheet) -> Result<Lent, End> {
    if let Sheet::Dc(dc) = sheet {
        let turned = ctx.under().gdi.dc_ref(dc).is_some_and(|state| state.attributes.layout != 0 || state.place().map().shift() != Some(Point { x: 0, y: 0 }));
        if turned {
            return Err(unsupported(api, GdiplusCase::PaintedDevice));
        }
    }
    let lent = sake_gdi32::draw::lend_unclipped(&ctx.on::<Gdi>(), api, sheet)?;
    if lent.colored() { Ok(lent) } else { Err(unsupported(api, GdiplusCase::PaintedDevice)) }
}

/// 借りた面の行 `rows` の画素を読む。
///
/// # 契約
/// - 拒む: [`lent`] と [`Lent::read`] の拒むもの
/// - 後: [`Lent::read`] の答え @test(sake::guests gdipddb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: どの行でも (面の外は拒む)
pub(super) fn read_lent(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, sheet: Sheet, rows: Range<u32>) -> Result<(Vec<u32>, bool), End> {
    let lent = lent(ctx, api, sheet)?;
    lent.read(&mut ctx.on::<Gdi>(), rows).map(|values| (values, lent.on_device()))
}

/// 借りた面の行 `rows` を画素 `values` にする。
///
/// # 契約
/// - 拒む: [`lent`] と [`Lent::write`] の拒むもの
/// - 後: [`Lent::write`] の結果 @test(sake::guests gdipddb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: どの行でも (面の外は拒む)
pub(super) fn write_lent(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, sheet: Sheet, rows: Range<u32>, values: &[u32]) -> Result<(), End> {
    let lent = lent(ctx, api, sheet)?;
    lent.write(&mut ctx.on::<Gdi>(), rows, values)
}

/// ウィンドウ `window` があるか。
///
/// # 契約
/// - 後: user32 にウィンドウ `window` があれば真 @test(sake::guests gdipgfx::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ハンドルはゲストの値でどの値でも
pub(super) fn has_window(ctx: &Ctx<'_, '_, Gdiplus>, window: u32) -> bool {
    ctx.under().user.window(window).is_some()
}

/// 無いウィンドウ `window` の最後のエラー (user32 の [`sake_user32::imewnd::absent`])。
///
/// # 契約
/// - 拒む: 既定の IME のウィンドウなら `Unsupported`
/// - 後: ERROR_INVALID_WINDOW_HANDLE @test(sake::guests gdipgfx::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (渡すだけ)
pub(super) fn absent_window(ctx: &Ctx<'_, '_, Gdiplus>, window: u32) -> Result<WinError, End> {
    sake_user32::imewnd::absent(&ctx.under().user, window)
}

/// 32 ビットの DIB のビットマップを gdi32 に作る。
///
/// # 契約
/// - 拒む: [`api::strip_dib`] の拒むもの
/// - 後: 下の行から並ぶ、画素が全て 0 のビットマップのハンドルと、画素のメモリの先頭 @test(sake::guests gdiphbm::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保する途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (作れなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, u32)) -> Result<(u32, Va), End>)]
pub(super) fn section(ctx: &mut Ctx<'_, '_, Gdiplus>, name: &'static str, (width, height): (u32, u32)) -> Result<(u32, Va), End> {
    api::strip_dib(&mut ctx.on::<Gdi>(), name, width, height).map(|(handle, bits)| (handle.0, bits))
}

/// 関数 `api` の UTF-16 の名前の引数 `name` を読み、kernel32 の今のディレクトリから記憶域の道筋にする。
///
/// # 契約
/// - 拒む: kernel32 の `read_path_in` の拒む名前、ゲストへ誤りを返す名前 (Windows で測っていない) なら `End`
/// - 後: 道筋。読めない名前は呼び出し元のスレッドの access violation の答え @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中の kome の失敗
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32) -> Result<Result<HostPath, Reply>, End>)]
pub(super) fn added_path(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, name: u32) -> Result<Result<HostPath, Reply>, End> {
    match read_path_in(&mut ctx.base(), api, name, Chars::Wide)? {
        Named::Path(path) => Ok(Ok(path)),
        Named::Raise(reply) => Ok(Err(reply)),
        Named::Fail(_) => Err(unsupported(api, GdiplusCase::UnopenableFontFile)),
    }
}

/// 英語の名前が `name` の族を、機械の書体の一覧に出すか。
///
/// # 契約
/// - 後: 一覧に出す書体の決め方 ([`sake::run::FontList::shows`]) の答え @test(sake::guests gdiplist::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 名前はどの単位の並びでも
pub(super) fn shows_family(ctx: &Ctx<'_, '_, Gdiplus>, name: &[u16]) -> bool {
    let gdi = &ctx.under().gdi;
    gdi.font_list.shows(gdi.system.iter().any(|file| file.faces.iter().any(|face| face.english == name)))
}

/// 英語の名前が `name` の、機械の書体のファイルと面。
///
/// # 契約
/// - 拒む: 読み込んだファイルに無いか、二つ以上の面があれば `None`
/// - 後: その名前のただ一つの面 @test(sake::guests gdipmeas::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 名前はどの単位の並びでも
pub(super) fn system_face<'a>(ctx: &'a Ctx<'_, '_, Gdiplus>, name: &[u16]) -> Option<(&'a FontFile, &'a Face)> {
    let mut only = None;
    for file in &ctx.under().gdi.system {
        for face in &file.faces {
            if face.english == name && only.replace((file, face)).is_some() {
                return None;
            }
        }
    }
    only
}

/// ole32 の流れ `stream` の位置。
///
/// # 契約
/// - 拒む: ole32 の `flow::seek` の拒むものなら `End`
/// - 後: CreateStreamOnHGlobal の流れなら位置。他は `None` @test(sake::guests gdipload::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ole32 の流れの操作に従う
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32) -> Result<Option<u32>, End>)]
pub(super) fn stream_position(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, stream: u32) -> Result<Option<u32>, End> {
    flow::seek(&mut ctx.base(), api, ComObject(stream), Seek { by: 0, origin: 1 })
}

/// ole32 の流れ `stream` の位置を `position` にする。
///
/// # 契約
/// - 拒む: ole32 の `flow::seek` の拒むものなら `End`
/// - 後: 流れの位置が `position` になる @test(sake::guests gdipload::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ole32 の流れの操作に従う
///
/// 篩型で絞らない: 番地や位置はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32, u32) -> Result<(), End>)]
pub(super) fn seek_stream(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, stream: u32, position: u32) -> Result<(), End> {
    flow::seek(&mut ctx.base(), api, ComObject(stream), Seek { by: position, origin: 0 }).map(|_| ())
}

/// ole32 の流れ `stream` の、位置から終わりまでを読む。
///
/// # 契約
/// - 拒む: ole32 の `flow::rest` の拒むものなら `End`
/// - 後: CreateStreamOnHGlobal の流れなら位置から終わりまでのバイトで、位置は終わりへ進む。他は `None` @test(sake::guests gdipload::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ole32 の流れの操作に従う
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32) -> Result<Option<Vec<u8>>, End>)]
pub(super) fn rest_of_stream(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, stream: u32) -> Result<Option<Vec<u8>>, End> {
    flow::rest(&mut ctx.base(), api, stream)
}

/// ole32 の流れ `stream` の参照を一つ増やすか、減らす。
///
/// # 契約
/// - 拒む: ole32 の流れでなければ `End`
/// - 後: `keep` なら参照が一つ増え、他は一つ減る (0 なら流れが消える) @test(sake::guests gdipload::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 外した後で中身を解放する途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32, bool) -> Result<(), End>)]
pub(super) fn count_stream(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, stream: u32, keep: bool) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    let mut ole32 = Ctx::new(win, env, at);
    if keep { flow::retain(&mut ole32, api, stream) } else { flow::release(&mut ole32, api, stream) }.map(|_| ())
}

/// 番地 `name` の UTF-16 の名前の指す道筋。
///
/// # 契約
/// - 拒む: kernel32 の `read_path_in` の拒む名前なら `End`
/// - 後: 道筋か、ゲストへ返すエラーか、読めない名前の access violation の答え @test(sake::guests gdipfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中の kome の失敗
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32) -> Result<Named, End>)]
pub(super) fn named_path(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, name: u32) -> Result<Named, End> {
    read_path_in(&mut ctx.base(), api, name, Chars::Wide)
}

/// 全体を読んだ要求を終え、ファイル `file` は開いておく。
///
/// # 契約
/// - 後: 要求が一つ減る。表に無ければ何もしない @test(sake::guests gdipfile::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 鍵はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, FileKey))]
pub(super) fn keep_file(ctx: &mut Ctx<'_, '_, Gdiplus>, file: FileKey) {
    let (_, core, env) = ctx.parts();
    core.files.end(file, 0, None, env.host);
}

/// 全体を読んだファイル `file` を閉じる。
///
/// # 契約
/// - 後: 表から外してホストで閉じる。表に無ければ何もしない @test(sake::guests gdipfile::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 鍵はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, FileKey))]
pub(super) fn close_file(ctx: &mut Ctx<'_, '_, Gdiplus>, file: FileKey) {
    let (_, core, env) = ctx.parts();
    core.files.finish_reading(file, 0, env.host);
}
