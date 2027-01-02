//! 起こすファイルと、作業のディレクトリを探す。

use sake_host::HostPath;
use sake_winapi::step::Halt;
use sake_winfiles::arranging::{Arranging, find, resolve};
use sake_winfiles::searchpath::system_dirs;
use sake_winfiles::volume::Kind;

use crate::cases::Shell32Case;
use crate::execute::{Program, Reach};
use crate::shell::refused;

/// 作業のディレクトリ: `directory` が在るディレクトリならそれ、他は今のディレクトリ。
pub(super) fn working(files: &mut dyn Arranging, directory: Option<&[u16]>) -> Result<HostPath, Halt> {
    let now = files.current_dir().clone();
    let Some(directory) = directory.filter(|text| !text.is_empty()) else {
        return Ok(now);
    };
    let path = resolve(directory, &now)?;
    Ok(if find(files, &path)? == Some(Kind::Directory) { path } else { now })
}

/// `program` の指す、在るファイル。
///
/// # 契約
/// - 拒む: ディレクトリ、`.exe` でないファイル、拡張子の無い名前そのもののファイル
/// - 後: 作業のディレクトリ (区切りの無い名前は続けてシステムのディレクトリと `PATH`) で最初に在るファイル。無ければ `None`
///   @test(a_program_is_launched_from_the_first_place)
pub(super) fn found(files: &mut dyn Arranging, program: &Program, directory: &HostPath) -> Result<Option<HostPath>, Halt> {
    let mut places = vec![directory.clone()];
    if program.reach == Reach::Bare {
        places.extend(system_dirs(files)?);
    }
    for place in &places {
        if let Some(name) = &program.extensionless {
            let path = resolve(name, place)?;
            if find(files, &path)? == Some(Kind::File) {
                return Err(refused(Shell32Case::UnmeasuredFile));
            }
        }
        let path = resolve(&program.name, place)?;
        match find(files, &path)? {
            None => {}
            Some(Kind::File) if program.executable => return Ok(Some(path)),
            Some(Kind::File | Kind::Directory) => return Err(refused(Shell32Case::UnmeasuredFile)),
        }
    }
    Ok(None)
}
