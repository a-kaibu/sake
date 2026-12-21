//! システムのディレクトリの外の完全な名前 (C:\...) の DLL (kernel32 の `LoadLibraryA`・`GetModuleHandleA`)。体験版 c02c の
//! Inno Setup の子は、一時のディレクトリに書き出した _shfoldr.dll をこの形で読み込む。読み終えた後の配置と初期化の関数は
//! [`crate::win::modules::later`]。

use super::paths::system32_file;
use crate::end::End;
use crate::host::HostPath;
use crate::run::CodePage;
use crate::text::Wtf8;
use crate::win::api::unsupported;
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::file::{Started, Unstarted, read_whole};
use crate::win::kernel32::library::{module_stem, served};
use crate::win::kernel32::needs;
use crate::win::kernel32::path::resolve;
use crate::win::modules::file_name;
use crate::win::modules::later::LibraryRead;
use crate::win::{Core, Pending, Reply, Whole, Windows};

/// 完全な名前の DLL。
#[derive(Clone, Debug, PartialEq, Eq)]
struct FullLibrary {
    /// Windows が覚えるパス (渡した綴り、拡張子が無ければ ".dll" を足す)。
    path: String,
    /// ファイルの名前 (小文字、拡張子つき)。
    name: String,
    /// ファイルの道筋。
    host: HostPath,
}

/// 名前 `text` を、システムのディレクトリの外の完全な名前として読む。
///
/// # 契約
/// - 拒む: 根からの部分を `\` で一つずつ区切った C: の完全な名前でない (相対の名前、`/`、`.`・`..`・空の部分、[`resolve`] の拒む名前) か、システムのディレクトリの下なら `None`
/// - 後: 渡した綴りのパス (最後の部分に拡張子が無ければ ".dll" を足す)、小文字のファイルの名前、道筋 @test(full_names_keep_their_spelling) @test(sake::guests loadpath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (分けるだけ)
#[flux_rs::spec(fn(CodePage, &str) -> Option<FullLibrary>)]
fn full_library(code_page: CodePage, text: &str) -> Option<FullLibrary> {
    if system32_file(text).is_some() {
        return None;
    }
    let last = text.rsplit('\\').next()?;
    let extension = if last.contains('.') { "" } else { ".dll" };
    let path = [text, extension].concat();
    let host = resolve(path.as_bytes(), code_page, &HostPath::new(Vec::new())).ok()?;
    let parts: Option<Vec<&str>> = host.parts().iter().map(Wtf8::as_str).collect();
    let plain = ["C:\\", &parts?.join("\\")].concat();
    let name = file_name(path.rsplit('\\').next()?);
    plain.eq_ignore_ascii_case(&path).then_some(FullLibrary { path, name, host })
}

/// 名前が実行ファイルか互換層が作る DLL・KnownDLLs と同じか (同じ名前の別のファイルとの見分け方を測っていない)。
///
/// # 契約
/// - 後: 小文字のファイルの名前 `name` が実行ファイルの名前 `exe` か、表のある DLL か、KnownDLLs なら真
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&str, &str) -> bool)]
fn builtin_name(exe: &str, name: &str) -> bool {
    exe.eq_ignore_ascii_case(name) || served(module_stem(name)) || Windows::known_dll(name)
}

/// 完全な名前 `text` の DLL を読み込む。
///
/// # 契約
/// - 拒む: [`full_library`] の読まない名前、実行ファイル・互換層が作る DLL・KnownDLLs・読み込んだ別のパスの DLL と同じファイルの名前、読み込んでいない実行ファイルの横の DLL、無いの他の理由で
///   開けないファイル、初期化の関数の途中の DLL は `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 読み込んである DLL は数を一つ増やして同じ基底 (最後のエラーは変えない)。無いファイルと無いディレクトリは NULL と ERROR_MOD_NOT_FOUND、空のファイルは NULL と ERROR_BAD_EXE_FORMAT。他はファイル全体の
///   読み込みを出してスレッドを止め、読み終えたら置いて初期化の関数を呼ぶ ([`Windows::library_settled`]) @test(sake::guests loadpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
///
/// 篩型で絞らない: 名前はどの長さでも (探して開くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &str) -> Result<Reply, End>)]
pub(super) fn load_path(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, text: &str) -> Result<Reply, End> {
    let full = full_library(ctx.core().code_page, text).ok_or(unsupported(api, Kernel32Case::NameWithPath))?;
    if let Some(base) = ctx.core().library_at(&full.path) {
        ctx.parts().1.count_library(api, base)?;
        return Ok(Reply::Return(base));
    }
    if ctx.core().library_named(&full.name) || builtin_name(needs::exe_file_name(ctx), &full.name) {
        return Err(unsupported(api, Kernel32Case::SameNameLibraryElsewhere));
    }
    if needs::beside_exe(ctx, &full.name) {
        return Err(unsupported(api, Kernel32Case::LoadBesideExeLater));
    }
    match read_whole(ctx, &full.host)? {
        Ok(Started::Missing) | Err(Unstarted::NoDirectory) => ctx.fail(WinError::MOD_NOT_FOUND, 0),
        Ok(Started::Empty) => ctx.fail(WinError::BAD_EXE_FORMAT, 0),
        Ok(Started::Reading(io, file)) => {
            ctx.dll_mut().library_reads.insert(io, LibraryRead { api, path: full.path });
            Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Library, answer: None }))
        }
        Err(Unstarted::Unopenable | Unstarted::Shared | Unstarted::TooLarge | Unstarted::NoResources) => Err(unsupported(api, Kernel32Case::UnopenableLibrary)),
    }
}

/// 完全な名前 `text` の読み込んだゲストの DLL の基底 (GetModuleHandle)。
///
/// # 契約
/// - 拒む: [`full_library`] の読まない名前と、パスの等しい DLL が無いときの、実行ファイル `exe`・互換層が作る DLL・KnownDLLs と同じファイルの名前は `api` の `Unsupported`
/// - 後: パスの等しい (大文字と小文字を区別しない) DLL の基底、無ければ `None` (同じ名前の別のパスの DLL があっても) @test(sake::guests loadpath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&Core, &str, &str, &str) -> Result<Option<u32>, End>)]
pub(in crate::win) fn handle_at(core: &Core, exe: &str, api: &'static str, text: &str) -> Result<Option<u32>, End> {
    let full = full_library(core.code_page, text).ok_or(unsupported(api, Kernel32Case::NameWithPath))?;
    match core.library_at(&full.path) {
        Some(base) => Ok(Some(base)),
        None if builtin_name(exe, &full.name) => Err(unsupported(api, Kernel32Case::NameWithPath)),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::full_library;
    use crate::run::CodePage;

    /// 完全な名前は綴りを保ち、最後の部分に拡張子が無いときだけ ".dll" を足す。根からの形でない名前は読まない。
    #[test]
    fn full_names_keep_their_spelling() {
        for (text, expected) in [
            (r"C:\Windows\is-A.tmp\_isetup\_shfoldr.dll", Some((r"C:\Windows\is-A.tmp\_isetup\_shfoldr.dll", "_shfoldr.dll"))),
            (r"c:\Dir.d\Mod", Some((r"c:\Dir.d\Mod.dll", "mod.dll"))),
            (r"C:\a\MOD.OCX", Some((r"C:\a\MOD.OCX", "mod.ocx"))),
            (r"C:\Windows\system32\version.dll", None),
            (r"C:\a\..\b.dll", None),
            (r"C:\a\\b.dll", None),
            (r"C:/a/b.dll", None),
            (r"a\b.dll", None),
            (r"\a\b.dll", None),
            (r"D:\b.dll", None),
            (r"C:b.dll", None),
        ] {
            let got = full_library(CodePage::Western, text);
            assert_eq!(got.as_ref().map(|full| (full.path.as_str(), full.name.as_str())), expected, "{text}");
        }
    }
}
