//! ゲストの持つファイルの名前を読んで、記憶域の道筋にする。

use sake_host::HostPath;
use sake_kernel32_core::cases::Kernel32Case;
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{Ending, MAX_PATH_CHARS, PathError, ending_of, resolve_ending, resolve_wide};
use crate::directories::Directories;

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// A 版か W 版の関数の名前の引数 `name` を読んで解釈する。`resolve` の扱わない名前も答えのまま返す。
///
/// # Errors
/// NULL の名前、MAX_PATH を超える引数は止まる。読めなければ [`Halt::Fault`]。
pub(crate) fn spelled(state: &mut (impl Directories + ?Sized), name: Va, chars: Encoding) -> Result<Result<(HostPath, Ending), PathError>, Halt> {
    if name.get() == 0 {
        return Err(refused(Kernel32Case::NullName));
    }
    let limit = MAX_PATH_CHARS.saturating_add(1);
    Ok(match chars {
        Encoding::Ansi => {
            let text = state.ansi_path_name(name, limit)?.ok_or_else(|| refused(Kernel32Case::NameOverMaxPath))?;
            resolve_ending(&text, state.name_page(), state.current_dir())
        }
        Encoding::Wide => {
            let text = state.guest().wide_string(name, limit)?.ok_or_else(|| refused(Kernel32Case::NameOverMaxPath))?;
            let ending = ending_of(&text);
            resolve_wide(&sake_text::Wide::new(text), state.current_dir()).map(|path| (path, ending))
        }
    })
}

/// A 版か W 版の関数の名前の引数 `name` を読み、道筋と名前の終わり方にする。`resolve` の拒む名前はそのエラー。
/// 根には名前の部分が無いので、区切りで終わっても名前の終わり。
///
/// # Errors
/// NULL の名前、MAX_PATH を超える名前、`resolve` の扱わない道筋は止まる。読めなければ [`Halt::Fault`]。
pub fn read_path(state: &mut (impl Directories + ?Sized), name: Va, chars: Encoding) -> Result<Result<(HostPath, Ending), WinError>, Halt> {
    let resolved = spelled(state, name, chars)?;
    match resolved {
        Ok((path, ending)) => {
            let ending = if path.parts().is_empty() { Ending::Name } else { ending };
            Ok(Ok((path, ending)))
        }
        Err(PathError::Guest(error)) => Ok(Err(error)),
        Err(PathError::Unsupported(case)) => Err(refused(case)),
    }
}
