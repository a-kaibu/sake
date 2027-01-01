//! shell32 の `SHFileOperation` が kernel32 に頼むこと: 元の名前の並びを読み、道筋の種類と中身を調べ、ファイルを写し、
//! 移し、消し、ディレクトリを作る。どれも対応する kernel32 の関数と同じ扱い (開いているファイルの共有、属性、時刻、
//! 変化の通知) をする。規則は guest/shfileop.golden。

use sake_kernel32_core::memory::regions::At as Offset;
use sake_kernel32_core::counts::Cells;
use sake::end::End;
use sake::host::{Change, HostPath, ListedKind};
use sake::svc::attributes::Marks;
use sake::text::{Wide, Wtf8};
use sake::win::Reply;
use sake::win::api::{TRUE, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use crate::folders::{Chars, change_path, read_name, read_name_units, refused};
use sake::win::kernel32::look::Kind;
use crate::look::kind_of;
use crate::names::name_page;
use sake::win::kernel32::path::{Ending, decode, matches};
use crate::path::{ntfs_order, current_units, resolve_wide, search_units};
use crate::relocate::{Pair, copy_pair, move_pair, source_held_below, target_held};
use sake::win::error::WinError;

/// 0 で終わる名前を並べ、空の名前で終わる並び (番地 `list` から) を UTF-16 で読む。
///
/// # 契約
/// - 拒む: NULL の番地と MAX_PATH を超える名前、読めない文字なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 名前の列 (空の名前は含まない)。読めなければ呼び出し元のスレッドの access violation の答え @test(sake::guests shfileop::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — kome の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Chars) -> Result<Result<Vec<Vec<u16>>, Reply>, End>)]
pub fn read_list(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, list: u32, chars: Chars) -> Result<Result<Vec<Vec<u16>>, Reply>, End> {
    let mut names = Vec::new();
    let mut at = list;
    loop {
        let (units, bytes) = match chars {
            Chars::Ansi => {
                let here = ctx.at();
                match read_name(ctx.process(), ctx.env(), here, api, at)? {
                    Ok(text) => {
                        let units = decode(&text, name_page(ctx)).map_err(|error| refused(api, error))?;
                        (units, text.len().saturating_add(1))
                    }
                    Err(reply) => return Ok(Err(reply)),
                }
            }
            Chars::Wide => match read_name_units(ctx, api, at)? {
                Ok(text) => {
                    let units = text.units().to_vec();
                    let bytes = Cells { count: units.len(), width: 2 }.terminated_bytes();
                    (units, bytes)
                }
                Err(reply) => return Ok(Err(reply)),
            },
        };
        if units.is_empty() {
            return Ok(Ok(names));
        }
        names.push(units);
        at = Offset { base: at, offset: u32::try_from(bytes).map_err(|_| unsupported(api, Kernel32Case::NameOverMaxPath))? }.address();
    }
}

/// 名前 `units` の道筋 (相対の名前は今のディレクトリから)。
///
/// # 契約
/// - 拒む: 扱わない形の名前、名前の誤り、根は `api` の `Unsupported`
/// - 後: 道筋 @test(sake::guests shfileop::the_default_host_matches_windows)
pub fn resolve(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, units: &[u16]) -> Result<HostPath, End> {
    let path = resolve_wide(&Wide::new(units.to_vec()), &ctx.dll().current_dir).map_err(|error| refused(api, error))?;
    if path.parts().is_empty() {
        return Err(unsupported(api, Kernel32Case::PathWithoutName));
    }
    Ok(path)
}

/// 名前 `units` の道筋を、相対の名前は `base` から読む。
///
/// # 契約
/// - 拒む: 扱わない形の名前と名前の誤りは `api` の `Unsupported`
/// - 後: 道筋 @test(sake::guests shellrun::the_default_host_matches_windows)
pub fn resolve_from(api: &'static str, units: &[u16], base: &HostPath) -> Result<HostPath, End> {
    resolve_wide(&Wide::new(units.to_vec()), base).map_err(|error| refused(api, error))
}

/// 道筋の、ドライブから書いた名前の UTF-16 の単位。
#[must_use]
pub fn full_name(path: &HostPath) -> Vec<u16> {
    current_units(path)
}

/// 今のディレクトリ。
#[must_use]
pub fn current(ctx: &Ctx<'_, '_, Kernel32>) -> HostPath {
    ctx.dll().current_dir.clone()
}

/// ワイルドカードのある名前 `units` に当たる、ディレクトリの中の名前とその種類。
///
/// # 契約
/// - 拒む: 扱わない形の名前と、探すディレクトリが無い名前は `api` の `Unsupported`
/// - 後: 型紙に合うもの (`.` と `..` は除く) を NTFS の名前の順に @test(sake::guests shfileop::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 記憶域の失敗
pub fn matching(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, units: &[u16]) -> Result<Vec<(HostPath, Kind)>, End> {
    let search = search_units(units, &ctx.dll().current_dir).map_err(|error| refused(api, error))?;
    let mut found = Vec::new();
    for (name, kind) in children(ctx, &search.dir)? {
        if matches(&search.pattern, &name) {
            found.push((search.dir.child(name), kind));
        }
    }
    Ok(found)
}

/// ディレクトリ `dir` の中の名前とその種類 (NTFS の名前の順)。
///
/// # 契約
/// - 拒む: 記憶域の失敗は `End`
/// - 後: 中の名前 (`.` と `..` は除く) @test(sake::guests shfileop::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 記憶域の失敗
pub fn children(ctx: &mut Ctx<'_, '_, Kernel32>, dir: &HostPath) -> Result<Vec<(Wtf8, Kind)>, End> {
    let mut listed = ctx.env().host.list(dir).map_err(End::Host)?;
    listed.sort_by_cached_key(|entry| ntfs_order(&entry.name));
    let mut children = Vec::with_capacity(listed.len());
    for entry in listed {
        let kind = match entry.kind {
            ListedKind::File { .. } => Kind::File,
            ListedKind::Directory => Kind::Directory,
        };
        children.push((entry.name, kind));
    }
    Ok(children)
}

/// 道筋 `path` のファイルかディレクトリ (無ければ `None`)。
///
/// # 契約
/// - 拒む: 無い他の失敗は `End`
/// - 後: 在れば種類 @test(sake::guests shfileop::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 記憶域の失敗
pub fn look(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath) -> Result<Option<Kind>, End> {
    Ok(kind_of(ctx, path, Ending::Name)?.ok())
}

/// 二つの道筋の組。
fn pair(from: &HostPath, to: &HostPath) -> Pair {
    Pair { from: from.clone(), to: to.clone() }
}

/// kernel32 の関数が断ったときのエラーと、開いているファイルの衝突の場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused {
    /// 呼び出しの最後のエラー。
    pub error: u32,
    /// 開いているファイルの衝突。
    pub held: Option<Held>,
}

/// 開いたハンドルが塞いでいる所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// 操作の元 (写しの先でない)。
    Source,
    /// 写しの先のファイル。
    Target,
    /// 移すか名前を変える先の、置き換えられるファイル。
    Replaced,
}

/// kernel32 の関数の答え `reply` が TRUE でなければ、最後のエラーの [`Refused`]。`held` は共有の衝突で塞いでいる所。
fn answered(ctx: &mut Ctx<'_, '_, Kernel32>, reply: &Reply, held: Held) -> Result<Result<(), Refused>, End> {
    if matches!(reply, Reply::Return(TRUE)) {
        return Ok(Ok(()));
    }
    let error = ctx.last_error()?;
    let held = (error == WinError::SHARING_VIOLATION.number()).then_some(held);
    Ok(Err(Refused { error, held }))
}

/// ファイル `from` を `to` へ写す (在れば上に書く)。
///
/// # 契約
/// - 拒む: [`copy_pair`] の拒むもの
/// - 後: CopyFileA の写しと同じ @test(sake::guests shfileop::the_default_host_matches_windows) @test(sake::guests shlocked::the_default_host_matches_windows)
pub fn copy_file(ctx: &mut Ctx<'_, '_, Kernel32>, from: &HostPath, to: &HostPath) -> Result<Result<(), Refused>, End> {
    let both = pair(from, to);
    let held = if target_held(ctx, &both) { Held::Target } else { Held::Source };
    let reply = copy_pair(ctx, &both, false)?;
    answered(ctx, &reply, held)
}

/// `from` を `to` へ移す (在るファイルは置き換える)。
///
/// # 契約
/// - 拒む: [`move_pair`] の拒むもの
/// - 後: 旗 MOVEFILE_REPLACE_EXISTING の MoveFileEx と同じ @test(sake::guests shfileop::the_default_host_matches_windows) @test(sake::guests shlocked::the_default_host_matches_windows)
pub fn move_entry(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, from: &HostPath, to: &HostPath) -> Result<Result<(), Refused>, End> {
    let both = pair(from, to);
    let below = source_held_below(ctx, &both);
    let replaced = target_held(ctx, &both);
    let reply = move_pair(ctx, api, &both, true)?;
    Ok(match answered(ctx, &reply, Held::Source)? {
        // 中のファイルを開いたディレクトリは、MoveFile が ERROR_ACCESS_DENIED を返す。
        Err(refused) if refused.error == WinError::ACCESS_DENIED.number() && (below || replaced) => {
            Err(Refused { held: Some(if below { Held::Source } else { Held::Replaced }), ..refused })
        }
        moved => moved,
    })
}

/// ディレクトリを作るか、ファイルか空のディレクトリを消す。
///
/// # 契約
/// - 拒む: [`change_path`] の拒むもの
/// - 後: CreateDirectoryA・DeleteFileA・RemoveDirectoryA と同じ変更 @test(sake::guests shfileop::the_default_host_matches_windows) @test(sake::guests shlocked::the_default_host_matches_windows)
pub fn apply(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, path: &HostPath, change: Change) -> Result<Result<(), Refused>, End> {
    let reply = change_path(ctx, api, path.clone(), change)?;
    answered(ctx, &reply, Held::Source)
}

/// 道筋 `path` のファイルの読み取り専用を外す (確かめを出さない SHFileOperation は、読み取り専用のファイルも上書きし、
/// 消す)。
///
/// # 契約
/// - 後: 読み取り専用の印の付いたファイルは印が無くなる @test(sake::guests shfileop::the_default_host_matches_windows)
pub fn unprotect(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath) {
    let folded = path.folded();
    let (_, core, env) = ctx.parts();
    let files = &mut core.files;
    if let Some(Marks::File(marks)) = files.marks(&folded, &mut *env.host) {
        files.mark(folded, Marks::File(marks.writable()));
    }
}
