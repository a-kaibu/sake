//! gdiplus が他の DLL とプロセス全体に頼むこと。gdiplus の処理の関数が自分の状態 ([`super::Gdiplus`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake::win::args::ComObject;
use sake_ole32::flow::Seek;
use sake::end::End;
use sake::svc::files::FileKey;
use sake::win::TlsReason;
use sake::win::ctx::Ctx;
use sake_winapi::encoding::Encoding;
use sake_kernel32::folders::{Named, read_path_in};
use sake_ole32::flow;
use sake_shlwapi::held;

use super::Gdiplus;

/// スレッドが始まるときに知らせる DLL の初期化の関数か TLS の関数が、プロセスにあるか。
///
/// # 契約
/// - 拒む: TLS の関数の表を読めなければ `End`
/// - 後: 知らせる関数が一つでもあれば真 @test(sake::guests gdipstart::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読む途中で止まる (ゲストのメモリは読むだけ)
pub(super) fn threads_are_watched(ctx: &mut Ctx<'_, '_, Gdiplus>) -> Result<bool, End> {
    let (win, env) = ctx.whole();
    Ok(!win.notices(env, TlsReason::ThreadAttach)?.is_empty())
}

/// 流れ `stream` を持つ DLL。SHCreateMemStream の流れなら shlwapi、他は ole32。
fn memory_stream(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, stream: u32) -> Result<Option<u32>, End> {
    held::position(&mut ctx.beside(), api, ComObject(stream))
}

/// 流れ `stream` の位置。ole32 の流れでも SHCreateMemStream の流れでもなければ `None`。
///
/// # 契約
/// - 拒む: ole32 の `flow::seek` の拒むものなら `End`
/// - 後: 流れの位置 @test(sake::guests gdipms::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ole32 の流れの操作に従う
pub(super) fn stream_position(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, stream: u32) -> Result<Option<u32>, End> {
    if let Some(position) = memory_stream(ctx, api, stream)? {
        return Ok(Some(position));
    }
    flow::seek(&mut ctx.base(), api, ComObject(stream), Seek { by: 0, origin: 1 })
}

/// 流れ `stream` の位置を `position` にする。
///
/// # 契約
/// - 拒む: 流れの操作が拒むものなら `End`
/// - 後: 流れの位置が `position` になる @test(sake::guests gdipload::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れの操作に従う
pub(super) fn seek_stream(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, stream: u32, position: u32) -> Result<(), End> {
    if memory_stream(ctx, api, stream)?.is_some() {
        return held::seek(&mut ctx.beside(), api, ComObject(stream), position);
    }
    flow::seek(&mut ctx.base(), api, ComObject(stream), Seek { by: position, origin: 0 }).map(|_| ())
}

/// 流れ `stream` の、位置から終わりまでを読む。
///
/// # 契約
/// - 拒む: 流れの操作が拒むものなら `End`
/// - 後: ole32 か SHCreateMemStream の流れなら位置から終わりまでのバイトで、位置は終わりへ進む。他は `None` @test(sake::guests gdipms::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れの操作に従う
pub(super) fn rest_of_stream(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, stream: u32) -> Result<Option<Vec<u8>>, End> {
    if memory_stream(ctx, api, stream)?.is_some() {
        return held::rest(&mut ctx.beside(), api, ComObject(stream)).map(Some);
    }
    flow::rest(&mut ctx.base(), api, stream)
}

/// 流れ `stream` の位置へ `bytes` を書き、位置を進める。
///
/// # 契約
/// - 拒む: 流れの操作が拒むものなら `End`
/// - 後: 流れの IStream::Write と同じ @test(sake::guests gdipsts::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れの操作に従う
pub(super) fn write_stream(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, stream: u32, bytes: Vec<u8>) -> Result<(), End> {
    if memory_stream(ctx, api, stream)?.is_some() {
        return held::write(&mut ctx.beside(), api, ComObject(stream), bytes);
    }
    flow::write(&mut ctx.base(), api, stream, &bytes)
}

/// 流れ `stream` の参照を一つ増やすか、減らす。
///
/// # 契約
/// - 拒む: ole32 の流れでも SHCreateMemStream の流れでもなければ `End`
/// - 後: `keep` なら参照が一つ増え、他は一つ減る (0 なら流れが消える) @test(sake::guests gdipms::the_default_host_matches_windows)
pub(super) fn count_stream(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, stream: u32, keep: bool) -> Result<(), End> {
    if memory_stream(ctx, api, stream)?.is_some() {
        let mut memory = ctx.beside();
        return if keep { held::retain(&mut memory, api, ComObject(stream)) } else { held::release(&mut memory, api, ComObject(stream)) };
    }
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
/// - 失敗: 変えうる ctx — 名前を読む途中の kome の失敗
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32) -> Result<Named, End>)]
pub(super) fn named_path(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, name: u32) -> Result<Named, End> {
    read_path_in(&mut ctx.base(), api, name, Encoding::Wide)
}

/// 全体を読んだ要求を終え、ファイル `file` は開いておく。
///
/// # 契約
/// - 後: 要求が一つ減る。表に無ければ何もしない @test(sake::guests gdipfile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, FileKey))]
pub(super) fn keep_file(ctx: &mut Ctx<'_, '_, Gdiplus>, file: FileKey) {
    let (_, core, env) = ctx.parts();
    core.files.end(file, 0, None, env.host);
}

/// 全体を読んだファイル `file` を、`read` バイト読んだとして閉じる。
///
/// # 契約
/// - 後: 表から外してホストで閉じる。表に無ければ何もしない @test(sake::guests gdipfile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, FileKey, u64))]
pub(super) fn close_file(ctx: &mut Ctx<'_, '_, Gdiplus>, file: FileKey, read: u64) {
    let (_, core, env) = ctx.parts();
    core.files.finish_reading(file, read, env.host);
}
