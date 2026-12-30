//! 名前の指すファイルかディレクトリを調べる関数 (kernel32 の `GetFileAttributesA`・`GetFileAttributesW` と、GetFileAttributesExW・
//! shlwapi の PathIsDirectory・PathFileExists の元)。名前の読み方と属性の決め方は [`super::folders`] が持つ。

use crate::win::ctx::DllState;
use crate::host::{Create, FoldedPath, HostPath, OpenHow};
use crate::win::error::WinError;
use crate::win::kernel32::path::Ending;
use crate::svc::attributes::Marks;
use crate::svc::files::{Obstacle, Opening};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

pub use sake_winfiles::volume::Kind;
use sake_winapi::step::Halt;
use sake_winfiles::volume::refused_open;

/// 名前 `path` の覚えている属性 ([`crate::svc::files::Files::marks`])。
pub fn marks_of_name(ctx: &mut Ctx<'_, '_, Kernel32>, path: &FoldedPath) -> Option<Marks> {
    let (_, core, env) = ctx.parts();
    core.files.marks(path, &mut *env.host)
}

/// 名前 `path` を `opening` で開けない訳 ([`crate::svc::files::Files::obstacle`])。
pub fn obstacle_at<D: DllState>(ctx: &mut Ctx<'_, '_, D>, path: &FoldedPath, opening: Opening) -> Option<Obstacle> {
    let (_, core, env) = ctx.parts();
    core.files.obstacle(path, opening, &mut *env.host)
}

/// 記憶域で開いて、道筋 `path` がファイルかディレクトリかを調べる (開いたものはすぐ閉じる)。
///
/// # 契約
/// - 拒む: 無い・途中が無い以外の記憶域の失敗は [`Halt::Storage`]
/// - 後: ファイルかディレクトリ。ファイルの名前が区切りで終われば (`ending`) ERROR_DIRECTORY、無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND、消えるのを待つファイルなら ERROR_ACCESS_DENIED (guest/closedel.golden の pending.name) (guest/fileattr.golden の name.trailing_slash・attr.missing*) @test(sake::guests fileattr::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn kind_of(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath, ending: Ending) -> Result<Result<Kind, WinError>, Halt> {
    match ctx.env().host.open(path, OpenHow { read: true, write: false, create: Create::Never, truncate: false }) {
        Ok(opened) => {
            ctx.env().host.close(opened.file);
            if ctx.core().files.vanishing(path) {
                return Ok(Err(WinError::ACCESS_DENIED));
            }
            Ok(match ending {
                Ending::Name => Ok(Kind::File),
                Ending::Separator => Err(WinError::DIRECTORY),
            })
        }
        Err(error) => refused_open(error).ok_or(Halt::Storage(error)),
    }
}
