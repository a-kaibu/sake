//! imagehlp の MakeSureDirectoryPathExists と SearchTreeForFile (道筋とディレクトリの歩き方)。
//!
//! 全て Windows 実機 (guest/treefind.golden) で測った。歩き方と区切り方は [`sake_imagehlp_core::tree`]。
//! - MakeSureDirectoryPathExists は `\` の手前までの道筋を順に調べ、無ければ作る (`/` は区切りでなく、最後の `\` の後ろは作らない)。
//!   途中がファイルなら FALSE (最後のエラーは変えない)、作れなければそのエラーで FALSE。NULL と空の名前は ERROR_INVALID_PARAMETER。
//! - SearchTreeForFile は見つければ道筋を書いて TRUE (最後のエラーは 0)、無ければ空の文字列を書いて FALSE。出力先が NULL なら書かない。

use sake::end::End;
use sake::guest::Va;
use sake::text::Wtf8;
use sake::win::Reply;
use sake::win::api::{Api, TRUE, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::folders::tree::{attributes_units, create_directory_units, list_units, read_long_units};
use sake::win::kernel32::path::{encode_units, matches};
use sake_imagehlp_core::tree::{Dir, Entry, Found, Tree, Wanted, prefixes, walk};

use crate::imagehlp::Imagehlp;
use crate::imagehlp::cases::ImagehlpCase;

/// FILE_ATTRIBUTE_DIRECTORY。
const DIRECTORY: u32 = 0x10;

/// ディレクトリの関数。
pub static APIS: [Api; 2] = [
    api!(Imagehlp, "MakeSureDirectoryPathExists", make_sure_directory_path_exists),
    api!(Imagehlp, "SearchTreeForFile", search_tree_for_file),
];

/// `MakeSureDirectoryPathExists(道筋)`。
///
/// # 契約
/// - 拒む: 扱わない形の名前は `Unsupported`、kome の失敗なら `End`
/// - 後: 読めない道筋は ERROR_INVALID_PARAMETER。区切りの手前までのディレクトリがすべて有れば TRUE @test(sake::guests treefind::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで作って止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Imagehlp>, (Va,)) -> Result<Reply, End>)]
fn make_sure_directory_path_exists(ctx: &mut Ctx<'_, '_, Imagehlp>, (name,): (Va,)) -> Result<Reply, End> {
    const API: &str = "MakeSureDirectoryPathExists";
    if name.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    // 読めない道筋は例外にせず、ERROR_INVALID_PARAMETER (guest/rawptr.golden の MakeSureDirectoryPathExists.path)。
    let path = match read_long_units(&mut ctx.base(), API, name.get())? {
        Ok(path) => path,
        Err(_raised) => return ctx.fail(WinError::INVALID_PARAMETER, 0),
    };
    if path.is_empty() {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    for end in prefixes(&path) {
        let prefix = path.get(..end).ok_or(unsupported(API, ImagehlpCase::PrefixOutOfPath))?;
        match attributes_units(&mut ctx.base(), API, prefix)? {
            Ok(attributes) if attributes & DIRECTORY != 0 => {}
            Ok(_) => return Ok(Reply::Return(0)),
            Err(missing) => {
                ctx.set_last_error(missing)?;
                let made = create_directory_units(&mut ctx.base(), API, prefix)?;
                if made != WinError::SUCCESS && made != WinError::ALREADY_EXISTS {
                    return ctx.fail(made, 0);
                }
            }
        }
    }
    Ok(Reply::Return(TRUE))
}

/// kernel32 の一覧を歩く木。
struct Listed<'a, 'c, 'e> {
    /// 呼び出しの文脈。
    ctx: &'a mut Ctx<'c, 'e, Kernel32>,
}

impl Tree for Listed<'_, '_, '_> {
    type Error = WinError;
    type Stop = End;

    fn list(&mut self, dir: &Dir, wanted: &Wanted) -> Result<Result<Vec<Entry>, WinError>, End> {
        Ok(list_units(self.ctx, "SearchTreeForFile", dir.units(), wanted.units().len())?.map(|listed| listed.into_iter().map(|(name, directory)| Entry { name, directory }).collect()))
    }

    fn matches(&self, wanted: &Wanted, name: &[u16]) -> bool {
        matches(&Wtf8::from_units(wanted.units()), &Wtf8::from_units(name))
    }
}

/// `SearchTreeForFile(根, 名前, 見つけた道筋の出力先)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、ANSI のコードページに無い道筋と扱わない形の名前は `Unsupported`、kome の失敗なら `End`
/// - 後: NULL の根か名前は ERROR_INVALID_PARAMETER で何も書かない。見つければ道筋、無ければ空の文字列を書く @test(sake::guests treefind::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 道筋を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Imagehlp>, (Va, Va, Va)) -> Result<Reply, End>)]
fn search_tree_for_file(ctx: &mut Ctx<'_, '_, Imagehlp>, (root, name, out): (Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "SearchTreeForFile";
    if root.get() == 0 || name.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let root = match read_long_units(&mut ctx.base(), API, root.get())? {
        Ok(root) => root,
        Err(raised) => return Ok(raised),
    };
    let name = match read_long_units(&mut ctx.base(), API, name.get())? {
        Ok(name) => name,
        Err(raised) => return Ok(raised),
    };
    if out.get() != 0
        && let Err(raised) = ctx.write_or_raise(out, &[0])?
    {
        return Ok(raised);
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    let mut base: Ctx<'_, '_, Kernel32> = ctx.base();
    let found = walk(&mut Listed { ctx: &mut base }, &Dir::root(&root), &Wanted::new(&name))?;
    let path = match found {
        Found::Path(path) => path,
        Found::Nothing => return ctx.fail(WinError::NO_MORE_FILES, 0),
        Found::Unlisted(error) => return ctx.fail(error, 0),
        Found::Skipped => return Ok(Reply::Return(0)),
    };
    if out.get() != 0 {
        let code_page = ctx.base::<Kernel32>().core().code_page;
        let mut bytes = encode_units(&path, code_page).map_err(|_| unsupported(API, ImagehlpCase::PathOutsideCodePage))?;
        bytes.push(0);
        if let Err(raised) = ctx.write_or_raise(out, &bytes)? {
            return Ok(raised);
        }
    }
    Ok(Reply::Return(TRUE))
}
