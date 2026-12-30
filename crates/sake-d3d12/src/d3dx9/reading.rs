//! ファイル全体の読み込み。d3dx9 の表の行は、核の読み込みの終端 ([`settled`]) と続き ([`resumed`]) で先へ進む。
//!
//! core の処理の頼み ([`sake_d3dx9_core::calls::Need::Read`]) で待つ間は、続きと読んだ中身を [`Parked`] に置く。

use kome::IoId;
use sake::end::End;
use sake::guest::Va;
use sake::svc::files::FileKey;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::file::{Started, Unstarted, Writers, read_whole, whole_bytes};
use sake::win::leaf::Finished;
use sake::win::step::{Carried, Keep, Resume};
use sake::win::{Answered, Pending, Reply, Whole, state};
use sake_d3dx9_core::calls::{Text, Unopened};
use sake_kernel32::folders::{Chars, Named};
use sake_save::Save;
use sake_winapi::invoke::Returned;

use super::file::ResourceName;
use super::{D3dx9, needs, resource};
use crate::d3dx9::cases::D3dx9Case;

/// D3DERR_INVALIDCALL。
const INVALIDCALL: u32 = 0x8876_086C;
/// D3DXERR_INVALIDDATA。
const INVALIDDATA: u32 = 0x8876_0B59;

/// 読み込みを待つ続きと、読み終えた中身。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Parked {
    /// 読み終えた後の続き。
    pub(super) resume: Resume,
    /// 読み終えた中身。
    pub(super) bytes: Vec<u8>,
}

/// 名前の番地と文字の形。
const fn spelled(text: Text) -> (Chars, Va) {
    match text {
        Text::Ansi(at) => (Chars::Ansi, at),
        Text::Wide(at) => (Chars::Wide, at),
    }
}

/// ファイル全体を読むことを始める。
///
/// # 契約
/// - 拒む: 読めない名前は access violation、読み込みを出せなければ `End`
/// - 後: 出した読み込みを待つか、読めない理由をその場で答える @test(sake::guests d3dximage::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
pub(super) fn read<N: Save + Clone + core::fmt::Debug + 'static>(ctx: &mut Ctx<'_, '_, D3dx9>, text: Text, keep: Keep<N>) -> Result<Carried<Returned, N>, End> {
    let api = keep.api();
    let (chars, at) = spelled(text);
    let path = match needs::named_path(ctx, api, at, chars)? {
        Named::Path(path) => path,
        Named::Fail(error) => {
            ctx.set_last_error(error)?;
            return Ok(unopened(Unopened::Unnamed, keep));
        }
        Named::Raise(reply) => return Ok(Carried::Later(reply)),
    };
    let why = match read_whole(ctx, &path, Writers::Allowed)? {
        Ok(Started::Reading(io, file)) => {
            ctx.dll_mut().reads.insert(io, Parked { resume: keep.resume(), bytes: Vec::new() });
            return Ok(Carried::Later(waiting(io, file)));
        }
        Ok(Started::Empty) => Unopened::Empty,
        Ok(Started::Missing) => Unopened::Missing,
        Err(Unstarted::NoDirectory) => Unopened::NoDirectory,
        Err(Unstarted::Shared) => Unopened::Shared,
        Err(Unstarted::Unopenable) => Unopened::Denied,
        Err(Unstarted::TooLarge | Unstarted::NoResources) => return Err(unsupported(api, D3dx9Case::UnreadableImage)),
    };
    Ok(unopened(why, keep))
}

const fn unopened<N>(why: Unopened, keep: Keep<N>) -> Carried<Returned, N> {
    Carried::Now(Returned { value: why.code(), blocks: Vec::new() }, keep)
}

/// 読み込みを待つ返事。
const fn waiting(io: IoId, file: FileKey) -> Reply {
    Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(sake::win::api::Dll::D3dx9), answer: None })
}

/// 画像の資源を引いて、core の頼みの答えにする。
///
/// # 契約
/// - 拒む: [`resource::picture`] と同じ
/// - 後: 中身の番地と大きさ、無ければ 0 で最後のエラーを置く @test(sake::guests d3dxtexres::the_default_host_matches_windows)
pub(super) fn look_up(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, module: u32, name: Text) -> Result<Returned, End> {
    let (chars, name) = spelled(name);
    Ok(match resource::find(ctx, api, (chars, ResourceName { module, name }))? {
        Ok((data, size)) => Returned { value: data.get(), blocks: vec![size.to_le_bytes().to_vec()] },
        Err(error) => {
            ctx.set_last_error(error)?;
            Returned { value: 0, blocks: Vec::new() }
        }
    })
}

/// core の頼みの読み込みが終わった。閉じて中身を覚える。答えは続きが決める。
///
/// # 契約
/// - 拒む: 覚えていない読み込みは `End`、[`contents`] の拒むもの
/// - 後: 中身を覚える @test(sake::guests d3dximage::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 閉じる前で止まる
pub(super) fn settled(ctx: &mut Ctx<'_, '_, D3dx9>, read: Finished<'_>) -> Result<Answered, End> {
    let io = read.io;
    let bytes = contents(ctx, "ファイルの読み込み", read)?.to_vec();
    ctx.dll_mut().reads.get_mut(&io).ok_or(state("覚えていないファイルの読み込み"))?.bytes = bytes;
    Ok(Answered { value: 0, error: WinError::SUCCESS })
}

/// ファイル全体の読み込みを出す。出せなければ、呼び出しの答え (開けなければ D3DXERR_INVALIDDATA、空なら D3DERR_INVALIDCALL で、最後のエラーを残す)。
///
/// # 契約
/// - 拒む: 読めない名前は access violation、読み込みを出せなければ `End`
/// - 後: 出した読み込みか呼び出しの答え @test(sake::guests d3dximage::the_default_host_matches_windows) @test(sake::guests d3dxtexpath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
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

/// 読み終えたファイルの中身を、閉じて受け取る。
///
/// # 契約
/// - 拒む: 表に無いファイルと、失敗か取消の終端と読む途中で変わったファイルは `End`
/// - 後: 中身 @test(sake::guests d3dximage::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 閉じる前で止まる
pub(super) fn contents<'data>(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, Finished { io: _, file, outcome, data }: Finished<'data>) -> Result<&'data [u8], End> {
    let expected = ctx.core().files.length(file).ok_or(state("読んでいる画像のファイルが表に無い"))?;
    let bytes = whole_bytes(outcome, expected, data)?.ok_or(unsupported(api, D3dx9Case::UnreadableImage))?;
    needs::close_file(ctx, file);
    Ok(bytes)
}
