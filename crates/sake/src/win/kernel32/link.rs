//! ハードリンクとシンボリックリンク (kernel32 の `CreateHardLinkA`・`CreateHardLinkW`・`CreateSymbolicLinkA`・`CreateSymbolicLinkW`)。
//!
//! 中身を指す名前を足すのは記憶域 ([`crate::host::Namespace::link`])。規則は Windows 実機で測った (guest/hardlink.golden):
//! 足す名前は区切りで終わってもよく、元のファイルの名前が区切りで終われば ERROR_DIRECTORY。安全性の記述子は使わない。
//! 成功は最後のエラーを変えない。
//!
//! シンボリックリンクは SeCreateSymbolicLinkPrivilege が要る。sake の普段のトークンは持たないので、NULL でない読める引数は
//! 道筋や旗の中身によらず ERROR_PRIVILEGE_NOT_HELD (guest/symlink.golden)。特権を持つ管理者に上げたプロセスは
//! `Unsupported` で止める。

use crate::win::kernel32::look::length_of;
use crate::win::kernel32::stat::file_time;
use crate::end::End;
use crate::guest::Va;
use crate::host::{HostPath, StorageError};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::access_violation;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::args::Flags;
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::{Kernel32, notify};
use crate::win::kernel32::folders::{Chars, Named, read_path_ending, read_path_in};
use crate::win::kernel32::look::kind_of;
use crate::win::kernel32::path::Ending;
use crate::win::kernel32::relocate::move_error;

/// 関数の表。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "CreateHardLinkA", create_hard_link_a),
    api!(Kernel32, "CreateHardLinkW", create_hard_link_w),
    api!(Kernel32, "CreateSymbolicLinkA", create_symbolic_link_a),
    api!(Kernel32, "CreateSymbolicLinkW", create_symbolic_link_w),
];

/// `UNICODE_STRING` に入る単位の上限。
const MAX_UNICODE_UNITS: usize = 32_767;

/// `left` と `right` が同じファイルを指すか (同じ名前か、ハードリンクの二つの名前)。
///
/// # 契約
/// - 拒む: 無い・途中が無い以外の記憶域の失敗なら `End`
/// - 後: 大文字と小文字を除いて同じ道筋か、どちらも在るファイルで中身が同じなら真 @test(sake::guests hardlink::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記憶域の失敗
pub(super) fn same_file(ctx: &mut Ctx<'_, '_, Kernel32>, left: &HostPath, right: &HostPath) -> Result<bool, End> {
    if left.folded() == right.folded() {
        return Ok(true);
    }
    let node = |ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath| match ctx.env().host.identify(path) {
        Ok(found) => Ok(found.map(|identity| identity.node)),
        Err(StorageError::NotFound | StorageError::PathNotFound) => Ok(None),
        Err(error) => Err(End::Host(error)),
    };
    let Some(left) = node(ctx, left)? else { return Ok(false) };
    Ok(node(ctx, right)? == Some(left))
}

/// 文字の形 `chars` の名前 `existing` のファイルに、名前 `name` を足す。
///
/// # 契約
/// - 拒む: `read_path_in` の拒むもの、名前の無い道筋 (根)、ディレクトリの変化の通知があること、`move_error` の写さない記憶域の失敗は `Unsupported` か `End`
/// - 後: 元の名前が区切りで終わるファイルは ERROR_DIRECTORY、消えるのを待つファイルは ERROR_ACCESS_DENIED、記憶域の失敗は `move_error` のエラー (名前を移す失敗と同じ) で FALSE。他は名前を足して TRUE @test(sake::guests hardlink::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, u32, u32) -> Result<Reply, End>)]
fn create_hard_link(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, name: u32, existing: u32) -> Result<Reply, End> {
    let (existing, ending) = match read_path_ending(ctx, api, existing, chars)? {
        (Named::Path(path), ending) => (path, ending),
        (Named::Fail(error), _) => return ctx.fail(error, FALSE),
        (Named::Raise(reply), _) => return Ok(reply),
    };
    let name = match read_path_in(ctx, api, name, chars)? {
        Named::Path(path) => path,
        Named::Fail(error) => return ctx.fail(error, FALSE),
        Named::Raise(reply) => return Ok(reply),
    };
    if existing.parts().is_empty() || name.parts().is_empty() {
        return Err(unsupported(api, Kernel32Case::PathWithoutName));
    }
    if ending == Ending::Separator
        && let Err(error) = kind_of(ctx, &existing, ending)?
    {
        return ctx.fail(error, FALSE);
    }
    if ctx.core().files.vanishing(&existing) {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    notify::refuse_watched(ctx, api, Kernel32Case::LinkWatched)?;
    match ctx.env().host.link(&existing, &name) {
        Ok(()) => {
            let len = length_of(ctx, &existing).map_err(End::Host)?;
            let now = file_time(ctx);
            ctx.parts().1.files.link(&existing.folded(), name.folded(), len, now);
            Ok(Reply::Return(TRUE))
        }
        Err(error) => match move_error(error) {
            Some(guest) => ctx.fail(guest, FALSE),
            None => Err(End::Host(error)),
        },
    }
}

/// # 契約
/// - 拒む: `create_hard_link` の拒むもの
/// - 後: `create_hard_link` の答え (名前は既定の ANSI コードページ) @test(sake::guests hardlink::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `create_hard_link` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va)) -> Result<Reply, End>)]
fn create_hard_link_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name, existing, _security): (Va, Va, Va)) -> Result<Reply, End> {
    create_hard_link(ctx, "CreateHardLinkA", Chars::Ansi, name.get(), existing.get())
}

/// # 契約
/// - 拒む: CreateHardLinkA と同じ
/// - 後: CreateHardLinkA と同じ (名前は UTF-16) @test(sake::guests hardlink::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `create_hard_link` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va)) -> Result<Reply, End>)]
fn create_hard_link_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name, existing, _security): (Va, Va, Va)) -> Result<Reply, End> {
    create_hard_link(ctx, "CreateHardLinkW", Chars::Wide, name.get(), existing.get())
}

/// 文字の形 `chars` の文字列 `text` を終わりまで読む (中身は答えを変えないので捨てる)。
///
/// # 契約
/// - 拒む: `MAX_UNICODE_UNITS` を超える文字列なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 読めれば `None`、読めなければ呼び出し元のスレッドの access violation の答え @test(sake::guests symlink::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kome の失敗
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, u32) -> Result<Option<Reply>, End>)]
fn touch(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, text: u32) -> Result<Option<Reply>, End> {
    let too_long = unsupported(api, Kernel32Case::NameOverMaxPath);
    let at = ctx.at();
    let text = Va::new(text);
    Ok(match chars {
        Chars::Ansi => abi::read_name(ctx.process(), ctx.env(), text, MAX_UNICODE_UNITS, too_long).or_raise(at)?.err(),
        Chars::Wide => match abi::read_wide(ctx.process(), ctx.env(), text, MAX_UNICODE_UNITS.saturating_add(1)).or_fault()? {
            Ok(Some(_)) => None,
            Ok(None) => return Err(too_long),
            Err(fault) => Some(Reply::Raise(access_violation(at.eip, fault))),
        },
    })
}

/// リンクの名前 `name` と指す先 `target` のシンボリックリンクを作る答え。
///
/// # 契約
/// - 拒む: `touch` の拒むもの、特権を持つ (管理者に上げた) プロセスは `Unsupported`
/// - 後: どちらかが NULL なら ERROR_INVALID_PARAMETER で FALSE (他方は読まない)。読めなければ access violation。他は道筋と旗によらず ERROR_PRIVILEGE_NOT_HELD で FALSE @test(sake::guests symlink::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, u32, u32) -> Result<Reply, End>)]
fn create_symbolic_link(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, name: u32, target: u32) -> Result<Reply, End> {
    if name == 0 || target == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    for text in [name, target] {
        if let Some(reply) = touch(ctx, api, chars, text)? {
            return Ok(reply);
        }
    }
    if ctx.core().start.elevated {
        return Err(unsupported(api, Kernel32Case::ElevatedSymbolicLink));
    }
    ctx.fail(WinError::PRIVILEGE_NOT_HELD, FALSE)
}

/// # 契約
/// - 拒む: `create_symbolic_link` の拒むもの
/// - 後: `create_symbolic_link` の答え (名前は ANSI) @test(sake::guests symlink::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `create_symbolic_link` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Flags)) -> Result<Reply, End>)]
fn create_symbolic_link_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name, target, _flags): (Va, Va, Flags)) -> Result<Reply, End> {
    create_symbolic_link(ctx, "CreateSymbolicLinkA", Chars::Ansi, name.get(), target.get())
}

/// # 契約
/// - 拒む: CreateSymbolicLinkA と同じ
/// - 後: CreateSymbolicLinkA と同じ (名前は UTF-16) @test(sake::guests symlink::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `create_symbolic_link` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Flags)) -> Result<Reply, End>)]
fn create_symbolic_link_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name, target, _flags): (Va, Va, Flags)) -> Result<Reply, End> {
    create_symbolic_link(ctx, "CreateSymbolicLinkW", Chars::Wide, name.get(), target.get())
}
