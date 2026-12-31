//! `MakeSureDirectoryPathExists` と `SearchTreeForFile`。
//!
//! 全て Windows 実機 (guest/treefind.golden) で測った。歩き方と区切り方は [`super`]。
//! - MakeSureDirectoryPathExists は `\` の手前までの道筋を順に調べ、無ければ作る (`/` は区切りでなく、最後の `\` の後ろは作らない)。
//!   途中がファイルなら FALSE (最後のエラーは変えない)、作れなければそのエラーで FALSE。NULL と空の名前は ERROR_INVALID_PARAMETER。
//! - SearchTreeForFile は見つければ道筋を書いて TRUE (最後のエラーは 0)、無ければ空の文字列を書いて FALSE。出力先が NULL なら書かない。

use sake_host::ListedKind;
use sake_text::Wtf8;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winfiles::path::{encode_units, matches};
use sake_winfiles::searching::Searching;
use sake_winfiles::spelled::{attributes, create, list, read_long};

use super::{Dir, Entry, Found, Tree, Wanted, prefixes, walk};
use crate::cases::ImagehlpCase;

#[cfg(test)]
mod tests;

/// FILE_ATTRIBUTE_DIRECTORY。
const DIRECTORY: u32 = 0x10;

fn refused(case: ImagehlpCase) -> Halt {
    Halt::Refused(case.into())
}

/// 最後のエラーが `error` (変えないなら `None`) の、値 `value` の答え。
const fn told(error: Option<WinError>, value: u32) -> Answer {
    match error {
        Some(error) => Answer::fail(error, value),
        None => Answer::new(value),
    }
}

/// `MakeSureDirectoryPathExists(道筋)`。
///
/// # Errors
/// 扱わない形の名前と記憶域の失敗。
pub fn make_sure_directory_path_exists(files: &mut dyn Searching, (name,): (Va,)) -> Result<Answer, Halt> {
    let invalid = Answer::fail(WinError::INVALID_PARAMETER, 0);
    if name.get() == 0 {
        return Ok(invalid);
    }
    let path = match read_long(files, name) {
        Ok(path) => path,
        // 読めない道筋は例外にしない (guest/rawptr.golden の MakeSureDirectoryPathExists.path)。
        Err(Halt::Fault(_)) => return Ok(invalid),
        Err(halt @ (Halt::Refused(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_))) => return Err(halt),
    };
    if path.is_empty() {
        return Ok(invalid);
    }
    let mut missed = None;
    for end in prefixes(&path) {
        let prefix = path.get(..end).ok_or(refused(ImagehlpCase::PrefixOutOfPath))?;
        match attributes(files, prefix)? {
            Ok(attributes) if attributes & DIRECTORY != 0 => {}
            Ok(_) => return Ok(told(missed, 0)),
            Err(missing) => {
                missed = Some(missing);
                match create(files, prefix)? {
                    Ok(()) | Err(WinError::ALREADY_EXISTS) => {}
                    Err(error) => return Ok(Answer::fail(error, 0)),
                }
            }
        }
    }
    Ok(told(missed, 1))
}

/// 記憶域のディレクトリの木。
struct Stored<'a>(&'a mut dyn Searching);

impl Tree for Stored<'_> {
    type Error = WinError;
    type Stop = Halt;

    fn list(&mut self, dir: &Dir) -> Result<Result<Vec<Entry>, WinError>, Halt> {
        let listed = match list(self.0, dir.units())? {
            Ok(listed) => listed,
            Err(error) => return Ok(Err(error)),
        };
        let mut entries = Vec::with_capacity(listed.len());
        for entry in listed {
            let directory = match entry.kind {
                ListedKind::Directory => true,
                ListedKind::File { .. } => false,
            };
            entries.push(Entry { name: entry.name.to_units(), directory });
        }
        Ok(Ok(entries))
    }

    fn matches(&self, wanted: &Wanted, name: &[u16]) -> bool {
        matches(&Wtf8::from_units(wanted.units()), &Wtf8::from_units(name))
    }
}

/// `SearchTreeForFile(根, 名前, 見つけた道筋の出力先)`。
///
/// # Errors
/// 触れられない番地、ANSI のコードページに無い道筋、扱わない形の名前と、記憶域の失敗。
pub fn search_tree_for_file(files: &mut dyn Searching, (root, name, out): (Va, Va, Va)) -> Result<Answer, Halt> {
    if root.get() == 0 || name.get() == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let root = read_long(files, root)?;
    let name = read_long(files, name)?;
    if out.get() != 0 {
        files.guest().write(out, &[0])?;
    }
    let path = match walk(&mut Stored(files), &Dir::root(&root), &Wanted::new(&name))? {
        Found::Path(path) => path,
        Found::Nothing => return Ok(Answer::fail(WinError::NO_MORE_FILES, 0)),
        Found::Unlisted(error) => return Ok(Answer::fail(error, 0)),
        Found::Skipped => return Ok(Answer::fail(WinError::SUCCESS, 0)),
    };
    if out.get() != 0 {
        let mut bytes = encode_units(&path, files.code_page()).map_err(|_| refused(ImagehlpCase::PathOutsideCodePage))?;
        bytes.push(0);
        files.guest().write(out, &bytes)?;
    }
    Ok(Answer::fail(WinError::SUCCESS, 1))
}
