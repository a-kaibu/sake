//! 名前の指すファイルかディレクトリを調べる関数 (kernel32 の `GetFileAttributesA`・`GetFileAttributesW` と、GetFileAttributesExW・
//! shlwapi の PathIsDirectory・PathFileExists の元)。名前の読み方と属性の決め方は [`super::folders`] が持つ。

use crate::win::ctx::DllState;
use crate::host::FoldedPath;
use crate::svc::attributes::Marks;
use crate::svc::files::{Obstacle, Opening};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 名前の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// ファイル。
    File,
    /// ディレクトリ。
    Directory,
}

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

