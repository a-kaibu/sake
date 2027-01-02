//! windowscodecs が他の DLL に頼むこと。windowscodecs の処理の関数が自分の状態 ([`super::Windowscodecs`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake_kernel32::output::{self, Created};
use sake::win::args::ComObject;
use sake_ole32::flow::Seek;
use kome::IoOutcome;

use sake::end::End;
use sake::guest::Va;
use sake::run::CodePage;
use sake::svc::files::FileKey;
use sake::win::Reply;
use sake::win::error::WinError;
use sake::win::companions::Deed;
use sake::win::ctx::Ctx;
use sake::win::kernel32::codepage::{ansi, western_fit};
use sake::win::kernel32::file::{self, Started, Unstarted, Writers};
use sake_winapi::encoding::Encoding;
use sake_kernel32::folders::{Named, read_path_in};
use sake::win::ole32::flow::Spot;
use sake_ole32::flow;
use sake::win::state;

use super::Windowscodecs;

/// DLL `stem` がプロセスに読み込まれているか。
///
/// # 契約
/// - 後: 表の DLL として読み込まれているか、他の DLL や動作と一緒に読み込まれていれば真 @test(sake::guests wicloaded::the_default_host_matches_windows)
pub(super) fn present(ctx: &Ctx<'_, '_, Windowscodecs>, stem: &str) -> bool {
    ctx.view().table_present(stem)
}

/// IWICBitmap の画素を読むか据え付けるために、user32 を遅れて読み込む。
///
/// # 契約
/// - 拒む: [`sake::win::Windows::load_late`] の拒むもの
/// - 後: user32 が先に読み込まれていれば `None`、他は user32 の初期化が最後のエラーに書く値 @test(sake::guests wicdeeds::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`sake::win::Windows::load_late`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>) -> Result<Option<WinError>, End>)]
pub(super) fn bitmap_pixels(ctx: &mut Ctx<'_, '_, Windowscodecs>) -> Result<Option<WinError>, End> {
    ctx.whole().0.load_late("IWICBitmap::CopyPixels", "user32", Deed::ImagingBitmap)
}

/// ハンドル `mapping` の共有メモリの、64 KiB の倍数の位置 `low` から `size` バイト (0 は終わりまで) を読むだけの見え方。
///
/// # 契約
/// - 前: `low` は 64 KiB の倍数 @caller
/// - 拒む: [`mapping::read_only`] の拒むもの
/// - 後: 見え方の先頭か、断る Windows のエラー。最後のエラーは変えない @test(sake::guests wicsection::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, u32, u32) -> Result<Result<u32, WinError>, End>)]
pub(super) fn map(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, mapping: u32, low: u32, size: u32) -> Result<Result<u32, WinError>, End> {
    sake_kernel32::mapping::read_only(&mut ctx.base(), api, mapping, sake::win::geom::Span { start: low, len: size })
}

/// [`map`] で置いた見え方を外す。
///
/// # 契約
/// - 拒む: 見え方を外す途中の失敗なら `End`
/// - 後: 見え方は無い (アプリが先に外していてもよい) @test(sake::guests wicsection::the_default_host_matches_windows)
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
pub(super) fn is_outer(ctx: &Ctx<'_, '_, Windowscodecs>, stream: u32) -> bool {
    flow::is_stream(ctx.view().ole32(), stream)
}

/// ole32 の流れ `stream` の大きさ。
///
/// # 契約
/// - 拒む: ole32 の流れでなければ `End`
/// - 後: 大きさ @test(sake::guests wicstream::the_default_host_matches_windows)
pub(super) fn outer_length(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, stream: u32) -> Result<u32, End> {
    flow::length(ctx.view().ole32(), api, stream)
}

/// ole32 の流れ `stream` の位置。
///
/// # 契約
/// - 拒む: ole32 の流れでなければ `End`
/// - 後: 位置。絵の読み手だけが知る所なら、その読み手 @test(sake::guests wicframe::the_default_host_matches_windows)
pub(super) fn outer_spot(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, stream: u32) -> Result<Spot<u32>, End> {
    flow::spot(ctx.view().ole32(), api, stream)
}

/// ole32 の流れ `stream` の位置を、番号 `reader` の読み手だけが知る所にする。
///
/// # 契約
/// - 拒む: ole32 の流れでなければ `End`
/// - 後: 位置は `reader` の読み終えた所 @test(sake::guests wicframe::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ole32 の文脈を借りるだけで、位置は変えずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, u32) -> Result<(), End>)]
pub(super) fn cast_off_outer(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, stream: u32, reader: u32) -> Result<(), End> {
    flow::cast_off(&mut ctx.base(), api, ComObject(stream), reader)
}

/// ole32 の流れ `stream` の参照を一つ増やす。
///
/// # 契約
/// - 拒む: ole32 の流れでなければ `End`
/// - 後: 参照が一つ増える @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ole32 の文脈を借りるだけで、数は増やさずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<(), End>)]
pub(super) fn retain_outer(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, stream: u32) -> Result<(), End> {
    flow::retain(&mut ctx.base(), api, stream).map(|_| ())
}

/// ole32 の流れ `stream` の参照を一つ減らす。
///
/// # 契約
/// - 拒む: ole32 の流れでなければ `End`
/// - 後: 参照が一つ減り、0 なら流れが消える @test(sake::guests wicstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<(), End>)]
pub(super) fn release_outer(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, stream: u32) -> Result<(), End> {
    flow::release(&mut ctx.base(), api, stream).map(|_| ())
}

/// ole32 の流れ `stream` を `count` バイトまで読む。
///
/// # 契約
/// - 拒む: ole32 の `flow::read` の拒むものなら `End`
/// - 後: 位置から読んだバイト @test(sake::guests wicstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, u32) -> Result<Vec<u8>, End>)]
pub(super) fn read_outer(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, stream: u32, count: u32) -> Result<Vec<u8>, End> {
    flow::read(&mut ctx.base(), api, ComObject(stream), count)
}

/// ole32 の流れ `stream` へ `bytes` を書く。
///
/// # 契約
/// - 拒む: ole32 の `flow::write` の拒むものなら `End`
/// - 後: 位置に `bytes` があり、位置が進む @test(sake::guests wicstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, &[u8]) -> Result<(), End>)]
pub(super) fn write_outer(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, stream: u32, bytes: &[u8]) -> Result<(), End> {
    flow::write(&mut ctx.base(), api, stream, bytes)
}

/// ole32 の流れ `stream` の位置を変える。
///
/// # 契約
/// - 拒む: ole32 の流れでなければ `End`
/// - 後: 動いた後の位置。動けなければ `None` @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ole32 の文脈を借りるだけで、位置は変えずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, u32, u32) -> Result<Option<u32>, End>)]
pub(super) fn seek_outer(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, stream: u32, by: u32, origin: u32) -> Result<Option<u32>, End> {
    flow::seek(&mut ctx.base(), api, ComObject(stream), Seek { by, origin })
}

/// 番地 `name` の UTF-16 の名前のファイルを、読み手とだけ共有して開き、全体の読み込みを始める。
///
/// # 契約
/// - 拒む: kernel32 の `read_path_in` と `read_whole` の拒むものなら `End`
/// - 後: `read_whole` の答え。読めない名前は access violation、名前の誤りはそのエラーの答え @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 開いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, Va) -> Result<Result<Result<Started, Unstarted>, Reply>, End>)]
pub(super) fn open_file(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, name: Va) -> Result<Result<Result<Started, Unstarted>, Reply>, End> {
    let at = ctx.at();
    let named = {
        let (win, env) = ctx.whole();
        read_path_in(&mut Ctx::new(win, env, at), api, name.get(), Encoding::Wide)?
    };
    match named {
        Named::Path(path) => file::read_whole(ctx, &path, Writers::Refused).map(Ok),
        Named::Fail(error) => ctx.fail(error, super::hresult::of_windows(error.number())).map(Err),
        Named::Raise(reply) => Ok(Err(reply)),
    }
}

/// 全体を読んだファイル `file` の中身。要求を終え、ファイルは開いておく。
///
/// # 契約
/// - 拒む: 表に無いファイルと、kernel32 の `whole_bytes` の拒むものなら `End`
/// - 後: 読んだバイト。失敗か取消の終端なら閉じて `None` @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルの表を借りるだけで止まる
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

/// 番地 `name` の UTF-16 の名前のファイルを、作り直して書くために開く。
///
/// # 契約
/// - 拒む: CreateFileW の拒むものは `End`
/// - 後: CreateFileW (CREATE_ALWAYS、読み手と書き手を許す) の通り @test(sake::guests wicfilew::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — CreateFileW と同じ
pub(super) fn create_file(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, name: Va) -> Result<Created, End> {
    output::create_shared_output(ctx, api, Encoding::Wide, name)
}

/// 書くために開いていたファイル `file` を閉じる。
///
/// # 契約
/// - 後: ファイルは表に無い @test(sake::guests wicfilew::the_default_host_matches_windows)
pub(super) fn release_output(ctx: &mut Ctx<'_, '_, Windowscodecs>, file: FileKey) {
    output::release_output(ctx, file);
}

/// 読むために開いていたファイル `file` を閉じる。
///
/// # 契約
/// - 後: ファイルは表に無い (書いていないので伝える変化は無い) @test(sake::guests wicstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, FileKey))]
pub(super) fn close_file(ctx: &mut Ctx<'_, '_, Windowscodecs>, file: FileKey) {
    let (_, core, env) = ctx.parts();
    core.files.finish_reading(file, 0, env.host);
}

/// 名前を、既定の ANSI のコードページへ似た文字に置き換えて変換する関数。
///
/// # 契約
/// - 後: 1252 は [`western_fit`] を一文字ずつ、932 は [`ansi`] @test(sake::guests wicwide::the_default_host_matches_windows)
pub(super) fn narrowing(ctx: &Ctx<'_, '_, Windowscodecs>) -> fn(&[u16]) -> Option<Vec<u8>> {
    match ctx.view().core.code_page {
        CodePage::Western => |units| Some(units.iter().map(|unit| western_fit(*unit)).collect()),
        CodePage::Japanese => |units| ansi(units, CodePage::Japanese),
    }
}
