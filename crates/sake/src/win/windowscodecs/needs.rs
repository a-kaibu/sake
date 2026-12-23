//! windowscodecs が他の DLL に頼むこと。windowscodecs の処理の関数が自分の状態 ([`super::Windowscodecs`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use kome::IoOutcome;

use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::svc::files::FileKey;
use crate::win::Reply;
use crate::win::error::WinError;
use crate::win::abi::{self, Guest as _};
use crate::win::companions::Deed;
use crate::win::ctx::Ctx;
use crate::win::kernel32::codepage::{ansi, western_fit};
use crate::win::kernel32::file::{self, Started, Unstarted, Writers};
use crate::win::kernel32::folders::{Chars, Named, read_path_in};
use crate::win::kernel32::heap;
use crate::win::kernel32::mapping;
use crate::win::ole32::flow::{self, Spot};
use crate::win::state;

use super::Windowscodecs;
use super::objects::Halt;

/// DLL `stem` がプロセスに読み込まれているか。
///
/// # 契約
/// - 後: 表の DLL として読み込まれているか、他の DLL や動作と一緒に読み込まれていれば真 @test(sake::guests wicloaded::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&Ctx<Windowscodecs>, &str) -> bool)]
pub(super) fn present(ctx: &Ctx<'_, '_, Windowscodecs>, stem: &str) -> bool {
    ctx.view().table_present(stem)
}

/// IWICBitmap の画素を読むか据え付けるために、user32 を遅れて読み込む。
///
/// # 契約
/// - 拒む: [`crate::win::Windows::load_late`] の拒むもの
/// - 後: user32 が先に読み込まれていれば `None`、他は user32 の初期化が最後のエラーに書く値 @test(sake::guests wicdeeds::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`crate::win::Windows::load_late`] の失敗
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>) -> Result<Option<WinError>, End>)]
pub(super) fn bitmap_pixels(ctx: &mut Ctx<'_, '_, Windowscodecs>) -> Result<Option<WinError>, End> {
    ctx.whole().0.load_late("IWICBitmap::CopyPixels", "user32", Deed::ImagingBitmap)
}

/// プロセスのヒープから、0 で埋めた `size` バイトのブロックを取る (画素の置き場)。
///
/// # 契約
/// - 拒む: 取れなければ `None` (ヒープは前のまま)
/// - 後: 8 バイトの境の、頼まれた大きさの 0 のブロックの先頭 @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (取れなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32) -> Result<Option<u32>, End>)]
pub(super) fn block(ctx: &mut Ctx<'_, '_, Windowscodecs>, size: u32) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::alloc_bytes(&mut Ctx::new(win, env, at), size, true)
}

/// [`block`] で取ったブロックを返す。
///
/// # 契約
/// - 前: `start` は [`block`] で取って返していないブロック @caller
/// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
/// - 後: ブロックを返して `true` @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32) -> bool)]
pub(super) fn free_block(ctx: &mut Ctx<'_, '_, Windowscodecs>, start: u32) -> bool {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::free_bytes(&mut Ctx::new(win, env, at), start)
}

/// ハンドル `mapping` の共有メモリの、64 KiB の倍数の位置 `low` から `size` バイト (0 は終わりまで) を読むだけの見え方。
///
/// # 契約
/// - 前: `low` は 64 KiB の倍数 @caller
/// - 拒む: [`mapping::read_only`] の拒むもの
/// - 後: 見え方の先頭か、断る Windows のエラー。最後のエラーは変えない @test(sake::guests wicsection::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 見え方を置く途中で止まる
///
/// 篩型で絞らない: 位置と大きさはどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, u32, u32) -> Result<Result<u32, WinError>, End>)]
pub(super) fn map(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, mapping: u32, low: u32, size: u32) -> Result<Result<u32, WinError>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    mapping::read_only(&mut Ctx::new(win, env, at), api, mapping, low, size)
}

/// [`map`] で置いた見え方を外す。
///
/// # 契約
/// - 拒む: 見え方を外す途中の失敗なら `End`
/// - 後: 見え方は無い (アプリが先に外していてもよい) @test(sake::guests wicsection::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 外す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32) -> Result<(), End>)]
pub(super) fn unmap(ctx: &mut Ctx<'_, '_, Windowscodecs>, view: u32) -> Result<(), End> {
    let (win, env) = ctx.whole();
    match win.unmap_view(env, view)? {
        // アプリが先に外していれば、そこにはもう何も無い。
        Ok(()) | Err(_) => Ok(()),
    }
}

/// 番地 `stream` は ole32 の流れか。
///
/// # 契約
/// - 後: ole32 の作った、消えていない流れなら真 @test(sake::guests wicstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地や数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&Ctx<Windowscodecs>, u32) -> bool)]
pub(super) fn is_outer(ctx: &Ctx<'_, '_, Windowscodecs>, stream: u32) -> bool {
    flow::is_stream(&ctx.view().ole32, stream)
}

/// ole32 の流れ `stream` の大きさ。
///
/// # 契約
/// - 拒む: ole32 の流れでなければ `End`
/// - 後: 大きさ @test(sake::guests wicstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地や数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&Ctx<Windowscodecs>, &str, u32) -> Result<u32, End>)]
pub(super) fn outer_length(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, stream: u32) -> Result<u32, End> {
    flow::length(&ctx.view().ole32, api, stream)
}

/// ole32 の流れ `stream` の位置。
///
/// # 契約
/// - 拒む: ole32 の流れでなければ `End`
/// - 後: 位置。絵の読み手だけが知る所なら、その読み手 @test(sake::guests wicframe::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地や数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&Ctx<Windowscodecs>, &str, u32) -> Result<Spot<u32>, End>)]
pub(super) fn outer_spot(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, stream: u32) -> Result<Spot<u32>, End> {
    flow::spot(&ctx.view().ole32, api, stream)
}

/// ole32 の流れ `stream` の位置を、番号 `reader` の読み手だけが知る所にする。
///
/// # 契約
/// - 拒む: ole32 の流れでなければ `End`
/// - 後: 位置は `reader` の読み終えた所 @test(sake::guests wicframe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ole32 の文脈を借りるだけで、位置は変えずに止まる
///
/// 篩型で絞らない: 番地や数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, u32) -> Result<(), End>)]
pub(super) fn cast_off_outer(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, stream: u32, reader: u32) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    flow::cast_off(&mut Ctx::new(win, env, at), api, stream, reader)
}

/// ole32 の流れ `stream` の参照を一つ増やす。
///
/// # 契約
/// - 拒む: ole32 の流れでなければ `End`
/// - 後: 参照が一つ増える @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ole32 の文脈を借りるだけで、数は増やさずに止まる
///
/// 篩型で絞らない: 番地や数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<(), End>)]
pub(super) fn retain_outer(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, stream: u32) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    flow::retain(&mut Ctx::new(win, env, at), api, stream).map(|_| ())
}

/// ole32 の流れ `stream` の参照を一つ減らす。
///
/// # 契約
/// - 拒む: ole32 の流れでなければ `End`
/// - 後: 参照が一つ減り、0 なら流れが消える @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 外した後で中身を解放する途中で止まる
///
/// 篩型で絞らない: 番地や数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<(), End>)]
pub(super) fn release_outer(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, stream: u32) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    flow::release(&mut Ctx::new(win, env, at), api, stream).map(|_| ())
}

/// ole32 の流れ `stream` を `count` バイトまで読む。
///
/// # 契約
/// - 拒む: ole32 の `flow::read` の拒むものなら `End`
/// - 後: 位置から読んだバイト @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, u32) -> Result<Vec<u8>, End>)]
pub(super) fn read_outer(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, stream: u32, count: u32) -> Result<Vec<u8>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    flow::read(&mut Ctx::new(win, env, at), api, stream, count)
}

/// ole32 の流れ `stream` へ `bytes` を書く。
///
/// # 契約
/// - 拒む: ole32 の `flow::write` の拒むものなら `End`
/// - 後: 位置に `bytes` があり、位置が進む @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを伸ばす途中で止まる
///
/// 篩型で絞らない: 番地や数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, &[u8]) -> Result<(), End>)]
pub(super) fn write_outer(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, stream: u32, bytes: &[u8]) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    flow::write(&mut Ctx::new(win, env, at), api, stream, bytes)
}

/// ole32 の流れ `stream` の位置を変える。
///
/// # 契約
/// - 拒む: ole32 の流れでなければ `End`
/// - 後: 動いた後の位置。動けなければ `None` @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ole32 の文脈を借りるだけで、位置は変えずに止まる
///
/// 篩型で絞らない: 番地や数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, u32, u32) -> Result<Option<u32>, End>)]
pub(super) fn seek_outer(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, stream: u32, by: u32, origin: u32) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    flow::seek(&mut Ctx::new(win, env, at), api, stream, by, origin)
}

/// 呼び出したスレッドの最後のエラー。
///
/// # 契約
/// - 拒む: スレッドの状態が無いか、スレッド環境を読めなければ `End`
/// - 後: 最後のエラー @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地や数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>) -> Result<u32, End>)]
pub(super) fn last_error(ctx: &mut Ctx<'_, '_, Windowscodecs>) -> Result<u32, End> {
    let thread = ctx.thread();
    let (win, env) = ctx.whole();
    win.last_error(env, thread)
}

/// 番地 `name` の UTF-16 の名前のファイルを、読み手とだけ共有して開き、全体の読み込みを始める。
///
/// # 契約
/// - 拒む: kernel32 の `read_path_in` と `read_whole` の拒むものなら `End`
/// - 後: `read_whole` の答え。読めない名前は access violation、名前の誤りはそのエラーの答え @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 開いた後で止まる
///
/// 篩型で絞らない: 番地や数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, Va) -> Result<Result<Result<Started, Unstarted>, Reply>, End>)]
pub(super) fn open_file(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, name: Va) -> Result<Result<Result<Started, Unstarted>, Reply>, End> {
    let at = ctx.at();
    let named = {
        let (win, env) = ctx.whole();
        read_path_in(&mut Ctx::new(win, env, at), api, name.get(), Chars::Wide)?
    };
    match named {
        Named::Path(path) => file::read_whole(ctx, &path, Writers::Refused).map(Ok),
        Named::Fail(error) => ctx.fail(error, super::rules::of_windows(error.number())).map(Err),
        Named::Raise(reply) => Ok(Err(reply)),
    }
}

/// 全体を読んだファイル `file` の中身。要求を終え、ファイルは開いておく。
///
/// # 契約
/// - 拒む: 表に無いファイルと、kernel32 の `whole_bytes` の拒むものなら `End`
/// - 後: 読んだバイト。失敗か取消の終端なら閉じて `None` @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルの表を借りるだけで止まる
///
/// 篩型で絞らない: 番地や数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, FileKey, IoOutcome, &[u8]) -> Result<Option<Vec<u8>>, End>)]
pub(super) fn file_bytes(ctx: &mut Ctx<'_, '_, Windowscodecs>, file: FileKey, outcome: IoOutcome, data: &[u8]) -> Result<Option<Vec<u8>>, End> {
    let expected = ctx.core().files.length(file).ok_or(state("読んでいる絵のファイルが表に無い"))?;
    let bytes = file::whole_bytes(outcome, expected, data)?.map(<[u8]>::to_vec);
    let (_, core, env) = ctx.parts();
    core.files.end(file, 0, None, env.host);
    if bytes.is_none() {
        close_file(ctx, file);
    }
    Ok(bytes)
}

/// 読むために開いていたファイル `file` を閉じる。
///
/// # 契約
/// - 後: ファイルは表に無い (書いていないので伝える変化は無い) @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番地や数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, FileKey))]
pub(super) fn close_file(ctx: &mut Ctx<'_, '_, Windowscodecs>, file: FileKey) {
    let (_, core, env) = ctx.parts();
    core.files.finish_reading(file, 0, env.host);
}

/// 番地 `name` の、0 で終わる UTF-16 の文字列 (終わりの 0 を含めない)。
///
/// # 契約
/// - 拒む: 読めなければ access violation の答え、kome の失敗は `End`
/// - 後: 名前の単位 @test(sake::guests wicnames::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Va) -> Result<Vec<u16>, Halt>)]
pub(super) fn units(ctx: &mut Ctx<'_, '_, Windowscodecs>, name: Va) -> Result<Vec<u16>, Halt> {
    let (process, at) = (ctx.process(), ctx.at());
    let text = abi::read_wide(process, ctx.env(), name, usize::MAX).or_raise(at)?.map_err(Halt::Answer)?;
    Ok(text.ok_or(state("終わりの無い名前"))?.units().to_vec())
}

/// 名前を、既定の ANSI のコードページへ似た文字に置き換えて変換する関数。
///
/// # 契約
/// - 後: 1252 は [`western_fit`] を一文字ずつ、932 は [`ansi`] @test(sake::guests wicwide::the_default_host_matches_windows)
///
/// 篩型で絞らない: コードページはどれでも
#[flux_rs::spec(fn(&Ctx<Windowscodecs>) -> fn(&[u16]) -> Option<Vec<u8>>)]
pub(super) fn narrowing(ctx: &Ctx<'_, '_, Windowscodecs>) -> fn(&[u16]) -> Option<Vec<u8>> {
    match ctx.view().core.code_page {
        CodePage::Western => |units| Some(units.iter().map(|unit| western_fit(*unit)).collect()),
        CodePage::Japanese => |units| ansi(units, CodePage::Japanese),
    }
}
