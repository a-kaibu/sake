//! 名前の属性を調べる関数 (GetFileAttributes)。shlwapi の PathIsDirectory と PathFileExists も同じ見方をする。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::folders::{Chars, INVALID_FILE_ATTRIBUTES, Kind, ROOT_ATTRIBUTES, directory_bits, file_bits, kind_of, read_resolved};
use crate::win::kernel32::path::PathError;

/// 属性を調べる関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GetFileAttributesA", get_file_attributes_a),
    api!(Kernel32, "GetFileAttributesW", get_file_attributes_w),
];

/// 記憶域で開いて、ファイルかディレクトリかを調べる (開いたものはすぐ閉じる)。
///
/// # 契約
/// - 拒む: `read_path` の拒むもの、根そのもの、無い・途中が無い以外の記憶域の失敗なら `End`
/// - 後: ディレクトリは FILE_ATTRIBUTE_DIRECTORY、ファイルは FILE_ATTRIBUTE_ARCHIVE で、最後のエラーは変えない。無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND で INVALID_FILE_ATTRIBUTES。名前の誤りはそのエラーで INVALID_FILE_ATTRIBUTES (日本語版 Windows 実機、guest/sjispath.ja-golden の attr.*) @test(the_japanese_host_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn get_file_attributes_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (u32,)) -> Result<Reply, End> {
    file_attributes(ctx, "GetFileAttributesA", name, Chars::Ansi)
}

/// # 契約
/// - 拒む: `read_path_in` の拒むもの、根そのもの、無い・途中が無い以外の記憶域の失敗なら `End`
/// - 後: GetFileAttributesA と同じ (名前は UTF-16) @test(sake::guests widefiles::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn get_file_attributes_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (u32,)) -> Result<Reply, End> {
    file_attributes(ctx, "GetFileAttributesW", name, Chars::Wide)
}

/// 名前の属性を調べた答え ([`attributes_of`])。
#[derive(Debug)]
pub(in crate::win) enum Looked {
    /// 属性のビット。
    Bits(u32),
    /// 無いか、名前が誤っている (GetFileAttributes の最後のエラー)。
    Fail(WinError),
    /// 名前を読めない (例外の答え)。
    Raise(Reply),
}

/// 名前 `name` の属性 (GetFileAttributes と、それを使う shlwapi の PathIsDirectory・PathFileExists)。
///
/// # 契約
/// - 拒む: `read_path_in` の拒むもの、無い・途中が無い以外の記憶域の失敗なら `End`
/// - 後: 根は隠し・システム・ディレクトリ、ディレクトリは FILE_ATTRIBUTE_DIRECTORY、ファイルは [`file_attribute_bits`]。無ければ ERROR_FILE_NOT_FOUND、途中が無いか、現在のディレクトリとつないだ長さが MAX_PATH を超えれば ERROR_PATH_NOT_FOUND、名前の誤りはそのエラーの `Fail` @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests attrlong::the_default_host_matches_windows) @test(sake::guests pathjoin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記憶域を見る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Chars) -> Result<Looked, End>)]
pub(in crate::win) fn attributes_of(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Chars) -> Result<Looked, End> {
    let (path, ending) = match read_resolved(ctx, api, name, chars)? {
        Ok(Ok(resolved)) => resolved,
        Ok(Err(PathError::Unsupported(Kernel32Case::NameOverMaxPath))) => return Ok(Looked::Fail(WinError::PATH_NOT_FOUND)),
        Ok(Err(PathError::Guest(error))) => return Ok(Looked::Fail(error)),
        Ok(Err(PathError::Unsupported(case))) => return Err(unsupported(api, case)),
        Err(reply) => return Ok(Looked::Raise(reply)),
    };
    if path.parts().is_empty() {
        return Ok(Looked::Bits(ROOT_ATTRIBUTES));
    }
    Ok(match kind_of(ctx, &path, ending)? {
        Ok(Kind::File) => Looked::Bits(file_bits(ctx.core().files.marks(&path.folded()))),
        Ok(Kind::Directory) => Looked::Bits(directory_bits(ctx.core().files.marks(&path.folded()))),
        Err(error) => Looked::Fail(error),
    })
}

/// A 版か W 版の GetFileAttributes。
///
/// # 契約
/// - 拒む: [`attributes_of`] の拒むもの
/// - 後: [`attributes_of`] の属性で、最後のエラーは変えない。無いか名前の誤りはそのエラーで INVALID_FILE_ATTRIBUTES @test(the_japanese_host_matches_japanese_windows) @test(sake::guests widefiles::the_default_host_matches_windows) @test(sake::guests tmpattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Chars) -> Result<Reply, End>)]
fn file_attributes(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Chars) -> Result<Reply, End> {
    match attributes_of(ctx, api, name, chars)? {
        Looked::Bits(bits) => Ok(Reply::Return(bits)),
        Looked::Fail(error) => ctx.fail(error, INVALID_FILE_ATTRIBUTES),
        Looked::Raise(reply) => Ok(reply),
    }
}
