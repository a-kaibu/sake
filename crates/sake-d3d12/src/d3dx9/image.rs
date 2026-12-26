//! D3DXGetImageInfoFromFile{InMemory,A,W} と D3DXGetImageInfoFromResource{A,W}。見出しの読み方は [`sake_d3dx9_core::image`] にあり、ここはゲストのメモリとファイルを読む。

use kome::IoId;
use sake::end::End;
use sake::guest::Va;
use sake::svc::files::FileKey;
use sake::win::{Answered, Pending, Reply, Whole, state};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Capacity, Hinstance};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::file::{Started, Unstarted, Writers, read_whole, whole_bytes};
use sake::win::kernel32::folders::{Chars, Named};
use sake::win::leaf::Finished;
use sake_d3dx9_core::image as rules;
use sake_num::host_len;

use super::file::ResourceName;
use super::{D3dx9, needs, resource};
use crate::d3dx9::cases::D3dx9Case;

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 5] = [
    api!(D3dx9, "D3DXGetImageInfoFromFileA", from_file_a),
    api!(D3dx9, "D3DXGetImageInfoFromFileInMemory", from_memory),
    api!(D3dx9, "D3DXGetImageInfoFromFileW", from_file_w),
    api!(D3dx9, "D3DXGetImageInfoFromResourceA", from_resource_a),
    api!(D3dx9, "D3DXGetImageInfoFromResourceW", from_resource_w),
];

/// D3D_OK。
const OK: u32 = 0;
/// D3DERR_INVALIDCALL。
const INVALIDCALL: u32 = 0x8876_086C;
/// D3DXERR_INVALIDDATA。
const INVALIDDATA: u32 = 0x8876_0B59;

/// 読んだ中身の答え。出力先 `info` が NULL なら中身を見ずに成功する。
///
/// # 契約
/// - 拒む: 出力先に書けなければ access violation
/// - 後: 空は D3DERR_INVALIDCALL、読めない中身は D3DXERR_INVALIDDATA で出力先はそのまま、他は D3DXIMAGE_INFO を書いて D3D_OK @test(sake::guests d3dximage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 中身はどのバイト列でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, &[u8], Va) -> Result<Reply, End>)]
fn answer(ctx: &mut Ctx<'_, '_, D3dx9>, data: &[u8], info: Va) -> Result<Reply, End> {
    if data.is_empty() {
        return Ok(Reply::Return(INVALIDCALL));
    }
    if info.get() == 0 {
        return Ok(Reply::Return(OK));
    }
    let Some(found) = rules::info(data) else { return Ok(Reply::Return(INVALIDDATA)) };
    let bytes: Vec<u8> = found.words().iter().flat_map(|word| word.to_le_bytes()).collect();
    Ok(Reply::after(ctx.write_or_raise(info, &bytes)?, Reply::Return(OK)))
}

/// D3DXGetImageInfoFromFileInMemory。
///
/// # 契約
/// - 拒む: 読めないデータと書けない出力先は access violation
/// - 後: データが NULL か大きさ 0 は D3DERR_INVALIDCALL、他は [`answer`] @test(sake::guests d3dximage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Capacity, Va)) -> Result<Reply, End>)]
fn from_memory(ctx: &mut Ctx<'_, '_, D3dx9>, (data, size, info): (Va, Capacity, Va)) -> Result<Reply, End> {
    if data.get() == 0 || size.get() == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    if info.get() == 0 {
        return Ok(Reply::Return(OK));
    }
    match ctx.read_vec_or_raise(data, host_len(size.get()))? {
        Ok(bytes) => answer(ctx, &bytes, info),
        Err(reply) => Ok(reply),
    }
}

/// D3DXGetImageInfoFromFileA。
///
/// # 契約
/// - 拒む: [`from_file`] と同じ
/// - 後: [`from_file`] と同じ @test(sake::guests d3dximage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み込みを出して止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
fn from_file_a(ctx: &mut Ctx<'_, '_, D3dx9>, (path, info): (Va, Va)) -> Result<Reply, End> {
    from_file(ctx, "D3DXGetImageInfoFromFileA", Chars::Ansi, path, info)
}

/// D3DXGetImageInfoFromFileW。
///
/// # 契約
/// - 拒む: [`from_file`] と同じ
/// - 後: [`from_file`] と同じ @test(sake::guests d3dximage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み込みを出して止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
fn from_file_w(ctx: &mut Ctx<'_, '_, D3dx9>, (path, info): (Va, Va)) -> Result<Reply, End> {
    from_file(ctx, "D3DXGetImageInfoFromFileW", Chars::Wide, path, info)
}

/// D3DXGetImageInfoFromResourceA。
///
/// # 契約
/// - 拒む: [`from_resource`] と同じ
/// - 後: [`from_resource`] @test(sake::guests d3dxtexres::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Hinstance, Va, Va)) -> Result<Reply, End>)]
fn from_resource_a(ctx: &mut Ctx<'_, '_, D3dx9>, (module, name, info): (Hinstance, Va, Va)) -> Result<Reply, End> {
    from_resource(ctx, "D3DXGetImageInfoFromResourceA", (Chars::Ansi, ResourceName { module: module.0, name }), info)
}

/// D3DXGetImageInfoFromResourceW。
///
/// # 契約
/// - 拒む: [`from_resource`] と同じ
/// - 後: [`from_resource`] @test(sake::guests d3dxtexres::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Hinstance, Va, Va)) -> Result<Reply, End>)]
fn from_resource_w(ctx: &mut Ctx<'_, '_, D3dx9>, (module, name, info): (Hinstance, Va, Va)) -> Result<Reply, End> {
    from_resource(ctx, "D3DXGetImageInfoFromResourceW", (Chars::Wide, ResourceName { module: module.0, name }), info)
}

/// 資源の中身の [`answer`]。
///
/// # 契約
/// - 拒む: [`resource::picture`] と [`answer`] の拒むもの、読めない中身の番地なら access violation
/// - 後: 資源が無ければ [`resource::picture`] の答え、在れば中身の [`answer`] @test(sake::guests d3dxtexres::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn from_resource(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, source: (Chars, ResourceName), info: Va) -> Result<Reply, End> {
    let (data, size) = match resource::picture(ctx, api, source)? {
        Ok(found) => found,
        Err(reply) => return Ok(reply),
    };
    let bytes = match ctx.read_vec_or_raise(data, host_len(size))? {
        Ok(bytes) => bytes,
        Err(raised) => return Ok(raised),
    };
    answer(ctx, &bytes, info)
}

/// ファイル全体の読み込みを出す。出せなければ、呼び出しの答え (開けなければ D3DXERR_INVALIDDATA、空なら D3DERR_INVALIDCALL で、最後のエラーを残す)。
///
/// # 契約
/// - 拒む: 読めない名前は access violation、読み込みを出せなければ `End`
/// - 後: 出した読み込みか呼び出しの答え @test(sake::guests d3dximage::the_default_host_matches_windows) @test(sake::guests d3dxtexpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
///
/// 篩型で絞らない: 名前はどの番地でも (読むだけ)
pub(super) fn open(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, chars: Chars, path: Va) -> Result<Result<(IoId, FileKey), Reply>, End> {
    let path = match needs::named_path(ctx, api, path, chars)? {
        Named::Path(path) => path,
        Named::Fail(error) => return ctx.fail(error, INVALIDDATA).map(Err),
        Named::Raise(reply) => return Ok(Err(reply)),
    };
    let error = match read_whole(ctx, &path, Writers::Allowed)? {
        Ok(Started::Reading(io, file)) => return Ok(Ok((io, file))),
        // d3dx は空のファイルを割り付けられず、ERROR_INVALID_HANDLE を残す。
        Ok(Started::Empty) => return ctx.fail(WinError::INVALID_HANDLE, INVALIDCALL).map(Err),
        Ok(Started::Missing) => WinError::FILE_NOT_FOUND,
        Err(Unstarted::NoDirectory) => WinError::PATH_NOT_FOUND,
        Err(Unstarted::Shared) => WinError::SHARING_VIOLATION,
        Err(Unstarted::Unopenable) => WinError::ACCESS_DENIED,
        Err(Unstarted::TooLarge | Unstarted::NoResources) => return Err(unsupported(api, D3dx9Case::UnreadableImage)),
    };
    ctx.fail(error, INVALIDDATA).map(Err)
}

/// ファイルを開いて全部を読み、[`settled`] で情報を答える。
///
/// # 契約
/// - 拒む: [`open`] と同じ
/// - 後: 名前が NULL なら D3DERR_INVALIDCALL、他は [`open`] @test(sake::guests d3dximage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, &str, Chars, Va, Va) -> Result<Reply, End>)]
fn from_file(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, chars: Chars, path: Va, info: Va) -> Result<Reply, End> {
    if path.get() == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    match open(ctx, api, chars, path)? {
        Ok((io, file)) => {
            ctx.dll_mut().image_reads.insert(io, info);
            Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(sake::win::api::Dll::D3dx9), answer: None }))
        }
        Err(reply) => Ok(reply),
    }
}

/// 読み終えたファイルの中身を、閉じて受け取る。
///
/// # 契約
/// - 拒む: 表に無いファイルと、失敗か取消の終端と読む途中で変わったファイルは `End`
/// - 後: 中身 @test(sake::guests d3dximage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 閉じる前で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
pub(super) fn contents<'data>(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, Finished { io: _, file, outcome, data }: Finished<'data>) -> Result<&'data [u8], End> {
    let expected = ctx.core().files.length(file).ok_or(state("読んでいる画像のファイルが表に無い"))?;
    let bytes = whole_bytes(outcome, expected, data)?.ok_or(unsupported(api, D3dx9Case::UnreadableImage))?;
    needs::close_file(ctx, file);
    Ok(bytes)
}

/// ファイルを読み終えた。閉じて [`answer`] で答える。
///
/// # 契約
/// - 拒む: 覚えていない読み込みは `End`、失敗か取消の終端と読む途中で変わったファイルは `UnreadableImage`、呼び出し元の去った出力先は `End`
/// - 後: 読んだ中身の [`answer`] @test(sake::guests d3dximage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Finished) -> Result<Answered, End>)]
pub(super) fn settled(ctx: &mut Ctx<'_, '_, D3dx9>, read: Finished<'_>) -> Result<Answered, End> {
    const API: &str = "D3DXGetImageInfoFromFileW";
    let info = ctx.dll_mut().image_reads.remove(&read.io).ok_or(state("覚えていない画像のファイルの読み込み"))?;
    let bytes = contents(ctx, API, read)?;
    let Reply::Return(value) = answer(ctx, bytes, info)? else { return Err(unsupported(API, D3dx9Case::UnreadableImage)) };
    Ok(Answered { value, error: WinError::SUCCESS })
}
