//! 名前の属性を変える (kernel32 の `SetFileAttributesA`・`SetFileAttributesW`)。
//!
//! sake の記憶域は属性を持たないので、変えた属性は実行の間だけ道筋ごとに覚え ([`crate::svc::files::Files::mark`])、
//! GetFileAttributesA・FindFirstFileA が答え、CreateFileA・DeleteFileA・RemoveDirectoryA・CopyFileA・MoveFileExA が
//! 読み取り専用・隠し・システムの印で拒む。どの立つ所が残るかは CI の Windows で測った (guest/fileattr.golden の attr.*・bit.*)。

use sake::host::HostPath;
use crate::look::{kind_of, length_of};
use sake::guest::Va;
use sake::win::args::Flags;
use sake::win::cases::Kernel32Case;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::error::WinError;
use crate::folders::{Chars, Named, read_path_ending};
use sake::win::Reply;
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::marks::{marks_of, remember};

/// 属性を変える関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "SetFileAttributesA", portable set_file_attributes_a),
    api!(Kernel32, "SetFileAttributesW", portable set_file_attributes_w),
];

/// 名前 `name` の属性を `bits` にする。
///
/// # 契約
/// - 拒む: `read_path_ending` の拒む名前、根 (属性を変えるのは測っていない) は `Unsupported`。記憶域の失敗は `End`
/// - 後: ファイルは `bits` の残る立つ所 ([`Attributes::set`]) を、ディレクトリはそれを覚えて TRUE (最後のエラーは変えない)。ディレクトリへ TEMPORARY を渡せば ERROR_INVALID_PARAMETER、ファイルの名前が区切りで終われば ERROR_DIRECTORY、無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND、名前の誤りはそのエラーで FALSE。開いているファイルにも変える (attr.*・bit.*・open.exclusive.readonly) @test(sake::guests fileattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, (Va, Flags)) -> Result<Reply, End>)]
fn set(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, (name, bits): (Va, Flags)) -> Result<Reply, End> {
    let (path, ending) = match read_path_ending(ctx, api, name.get(), chars)? {
        (Named::Path(path), ending) => (path, ending),
        (Named::Fail(error), _) => return ctx.fail(error, FALSE),
        (Named::Raise(reply), _) => return Ok(reply),
    };
    if path.parts().is_empty() {
        return Err(unsupported(api, Kernel32Case::PathWithoutName));
    }
    let kind = match kind_of(ctx, &path, ending)? {
        Ok(kind) => kind,
        Err(error) => return ctx.fail(error, FALSE),
    };
    match marks_of(kind, bits.0) {
        Some(marks) => {
            let folded = path.folded();
            adopt_link(ctx, &path);
            remember(ctx, &folded, kind, marks)?;
            Ok(Reply::Return(TRUE))
        }
        None => ctx.fail(WinError::INVALID_PARAMETER, FALSE),
    }
}

/// 属性を変える名前 `path` が、前の実行で作られたリンクのある (まだ知らない) ファイルの名前なら、組に入れる。開かずに
/// 変えた属性も、他の名前で見えるようにする。
fn adopt_link(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath) {
    let linked = ctx.env().host.identify(path).is_ok_and(|found| found.is_some_and(|identity| identity.links > 1));
    if linked && let Ok(len) = length_of(ctx, path) {
        let (_, core, env) = ctx.parts();
        core.files.linked_file(&path.folded(), len, &mut *env.host);
    }
}

/// SetFileAttributesA: ANSI の名前の [`set`]。
///
/// # 契約
/// - 拒む: [`set`] と同じ
/// - 後: [`set`] と同じ @test(sake::guests fileattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`set`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Flags)) -> Result<Reply, End>)]
fn set_file_attributes_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Flags)) -> Result<Reply, End> {
    set(ctx, "SetFileAttributesA", Chars::Ansi, args)
}

/// SetFileAttributesW: UTF-16 の名前の [`set`]。
///
/// # 契約
/// - 拒む: [`set`] と同じ
/// - 後: [`set`] と同じ @test(sake::guests findex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`set`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Flags)) -> Result<Reply, End>)]
fn set_file_attributes_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Flags)) -> Result<Reply, End> {
    set(ctx, "SetFileAttributesW", Chars::Wide, args)
}
