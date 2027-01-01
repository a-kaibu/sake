//! `SHGetFileInfoA` の SHGFI_EXETYPE (guest/shexe.golden、規則は [`sake_shell32_core::fileinfo::exe`])。
//!
//! 答えが 0 でなければ hIcon に 0、表示する名前と型の名前に空を書く。実機はこの三つの欄に呼び出しのたびに違う値を書くので、
//! アプリはそこから何も読めない。

use sake::end::End;
use sake::win::abi::{self, Guest as _};
use sake::win::api::{Dll, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::file::{Started, Unstarted, Writers, read_whole};
use sake::win::kernel32::look::Kind;
use sake::win::leaf::Finished;
use sake::win::portable::FileInfoAt;
use sake::win::{Answered, Pending, Reply, Whole, state};
use sake::guest::Va;
use sake_kernel32::file::answer_whole;
use sake_kernel32::folders::Named;
use sake_shell32_core::fileinfo::Texts;
use sake_shell32_core::fileinfo::exe::{Family, MZ, PE, family, of_contents};
use sake_winapi::word::Word;

use crate::shell32::cases::Shell32Case;
use crate::shell32::{Shell32, needs};

/// 関数の名前。
const API: &str = "SHGetFileInfoA";

/// 名前 `name` (番地 `path`) の実行形式の種類。
///
/// # 契約
/// - 拒む: 開けない `.exe` は `UnmeasuredFileInfo`、書けない SHFILEINFOA は `UnwritableFileInfo`
/// - 後: `.bat`・`.cmd`・`.com` は拡張子の答え、他の拡張子は 0 (どちらも最後のエラーは変えない)。`.exe` は無ければ 0 と無い所のエラー、
///   ディレクトリは 0 と ERROR_ACCESS_DENIED、空は 0 と ERROR_FILE_INVALID、共有できなければ 0 と ERROR_SHARING_VIOLATION、他は
///   全体の読み込みを出してスレッドを止める @test(sake::guests shexe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (u32, &[u8]), FileInfoAt) -> Result<Reply, End>)]
pub(super) fn exe_type(ctx: &mut Ctx<'_, '_, Shell32>, (path, name): (u32, &[u8]), info: FileInfoAt) -> Result<Reply, End> {
    let at = (info.at().get(), info.width());
    let refused = || unsupported(API, Shell32Case::UnmeasuredFileInfo);
    ctx.dll_mut().known.namespace.load();
    ctx.dll_mut().known.lookups.shown(sake_shell32_core::folders::Shown::Icon);
    let value = match family(name) {
        Family::Batch => PE,
        Family::Command => MZ,
        Family::Other => 0,
        Family::Program => {
            match needs::path_kind(ctx, API, path)? {
                Ok(Kind::File) => {}
                Ok(Kind::Directory) => return ctx.fail(WinError::ACCESS_DENIED, 0),
                Err(error @ (WinError::FILE_NOT_FOUND | WinError::PATH_NOT_FOUND)) => return ctx.fail(error, 0),
                Err(_) => return Err(refused()),
            }
            let Named::Path(file) = needs::read_path(ctx, API, path)? else {
                return Err(refused());
            };
            return match read_whole(ctx, &file, Writers::Allowed)? {
                Ok(Started::Empty) => ctx.fail(WinError::FILE_INVALID, 0),
                Ok(Started::Missing) => ctx.fail(WinError::FILE_NOT_FOUND, 0),
                Err(Unstarted::Shared) => ctx.fail(WinError::SHARING_VIOLATION, 0),
                Ok(Started::Reading(io, file)) => {
                    ctx.dll_mut().headers.insert(io, at);
                    Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::Shell32), answer: None }))
                }
                Err(Unstarted::NoDirectory | Unstarted::Unopenable | Unstarted::TooLarge | Unstarted::NoResources) => Err(refused()),
            };
        }
    };
    written(ctx, value, at)?;
    Ok(Reply::Return(value))
}

/// 答え `value` が 0 でなければ、番地 `info` の SHFILEINFOA に書く。
fn written(ctx: &mut Ctx<'_, '_, Shell32>, value: u32, (info, word): (u32, Word)) -> Result<(), End> {
    if value == 0 {
        return Ok(());
    }
    for (address, bytes) in (Texts { display: b"", kind: b"", attributes: false }).writes(info, word) {
        abi::write_bytes(ctx.process(), ctx.env(), Va::new(address), &bytes).or_unsupported(API, Shell32Case::UnwritableFileInfo)?;
    }
    Ok(())
}

/// `.exe` の読み込みが終端した。中身から答えて、ファイルを閉じる。
///
/// # 契約
/// - 拒む: 覚えていない要求、表に無いファイルは `End`。失敗か取消の終端、読む途中で変わったファイルは `UnmeasuredFileInfo`
/// - 後: [`of_contents`] の答えと最後のエラー @test(sake::guests shexe::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 要求を外した後で止まる
/// - 順序: 答えてからファイルを閉じる
#[flux_rs::spec(fn(&mut Ctx<Shell32>, Finished) -> Result<Answered, End>)]
pub(super) fn settled(ctx: &mut Ctx<'_, '_, Shell32>, finished: Finished<'_>) -> Result<Answered, End> {
    let Some(at) = ctx.dll_mut().headers.remove(&finished.io) else {
        return Err(state("登録の無い実行ファイルの読み込み"));
    };
    let ends = (state("読んでいる実行ファイルが表に無い"), unsupported(API, Shell32Case::UnmeasuredFileInfo));
    answer_whole(ctx, finished, ends, |ctx, bytes| {
        let (value, error) = of_contents(bytes);
        written(ctx, value, at)?;
        Ok(Answered { value, error })
    })
}
