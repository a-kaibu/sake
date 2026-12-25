//! 途中ごとディレクトリを作る (shell32 の `SHCreateDirectory` の類が頼む)。規則は guest/shmkdir.golden。

use crate::end::End;
use crate::guest::Va;
use crate::host::{Change, HostPath, StorageError};
use crate::svc::stamps::Entry;
use crate::svc::watches::Kinds;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::folders::{Chars, Named, guest_error, read_path_in, security};
use crate::win::kernel32::stat::file_time;
use crate::win::kernel32::{Kernel32, notify};

/// 名前の始まりの 2 文字 `first`・`second` が、相対の名前 (区切りで始まらず、ドライブも無い) のものか。
/// 空の名前 (`first` が 0) も相対。
///
/// # 契約
/// - 後: `\`・`/` で始まるか、2 文字目が `:` のときだけ偽 @test(sake::guests shmkdir::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字はどの値でも (比べるだけ)
fn relative(first: u16, second: u16) -> bool {
    let separator = matches!(char::from_u32(u32::from(first)), Some('\\' | '/'));
    let drive = first != 0 && matches!(char::from_u32(u32::from(second)), Some(':'));
    !(separator || drive)
}

/// 名前 `name` の初めの 2 文字 (0 で終わればその先は読まない)。読めなければ access violation の答え。
fn head(ctx: &mut Ctx<'_, '_, Kernel32>, chars: Chars, name: u32) -> Result<Result<(u16, u16), Reply>, End> {
    let mut units = [0_u16; 2];
    for (index, unit) in (0_u32..).zip(&mut units) {
        let read = match chars {
            Chars::Ansi => ctx.read_or_raise::<u8>(Va::new(name.wrapping_add(index)))?.map(u16::from),
            Chars::Wide => ctx.read_or_raise::<u16>(Va::new(name.wrapping_add(index.wrapping_mul(2))))?,
        };
        match read {
            Ok(read) => *unit = read,
            Err(reply) => return Ok(Err(reply)),
        }
        if *unit == 0 {
            break;
        }
    }
    let [first, second] = units;
    Ok(Ok((first, second)))
}

/// 名前 `name` のディレクトリを、途中の無いディレクトリごと作り、shell32 が返すエラー (作れば成功) を答える。
/// NULL・空・相対の名前は ERROR_BAD_PATHNAME。
///
/// # 契約
/// - 拒む: [`security::plain_security`] と `read_path_in` の拒むもの、名前の無い道筋 (根) は `api` の `Unsupported`
/// - 後: 上から順に作る。最後の名前が在れば ERROR_ALREADY_EXISTS、途中がファイルなら ERROR_PATH_NOT_FOUND、
///   読めない名前は `Err` の答え @test(sake::guests shmkdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 上のディレクトリだけを作って止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Chars, u32) -> Result<Result<WinError, Reply>, End>)]
pub fn create_tree(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Chars, security: u32) -> Result<Result<WinError, Reply>, End> {
    if name == 0 {
        return Ok(Ok(WinError::BAD_PATHNAME));
    }
    let (first, second) = match head(ctx, chars, name)? {
        Ok(units) => units,
        Err(reply) => return Ok(Err(reply)),
    };
    if relative(first, second) {
        return Ok(Ok(WinError::BAD_PATHNAME));
    }
    security::plain_security(ctx, api, security)?;
    let path = match read_path_in(ctx, api, name, chars)? {
        Named::Path(path) => path,
        Named::Fail(error) => return Ok(Ok(error)),
        Named::Raise(reply) => return Ok(Err(reply)),
    };
    if path.parts().is_empty() {
        return Err(unsupported(api, Kernel32Case::PathWithoutName));
    }
    let mut last = WinError::SUCCESS;
    let mut parts = Vec::new();
    for part in path.parts() {
        parts.push(part.clone());
        last = create_one(ctx, &HostPath::new(parts.clone()))?;
        if last != WinError::SUCCESS && last != WinError::ALREADY_EXISTS {
            break;
        }
    }
    Ok(Ok(last))
}

/// `path` のディレクトリを一つ作り、そのエラー (作れば成功) を答える。
fn create_one(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath) -> Result<WinError, End> {
    match ctx.env().host.change(path, Change::CreateDirectory) {
        Ok(()) => {
            let folded = path.folded();
            let now = file_time(ctx);
            let (_, core, env) = ctx.parts();
            core.files.stamps().born(folded.clone(), Entry::Directory, now);
            notify::created(core, env, &folded, Kinds::DIR_NAME, Kinds::NONE)?;
            Ok(WinError::SUCCESS)
        }
        Err(error @ (StorageError::NotFound | StorageError::PathNotFound | StorageError::AccessDenied | StorageError::AlreadyExists | StorageError::IsDirectory | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => {
            guest_error(Change::CreateDirectory, error).ok_or(End::Host(error))
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::relative;

    proptest! {
        /// 区切りで始まる名前とドライブの付いた名前は完全で、他は相対。
        #[test]
        fn only_separators_and_drives_start_full_names(first in any::<u16>(), second in any::<u16>()) {
            let full = first == u16::from(b'\\') || first == u16::from(b'/') || (first != 0 && second == u16::from(b':'));
            prop_assert_eq!(relative(first, second), !full);
        }

        /// ドライブの文字の後の名前は相対でない。
        #[test]
        fn a_drive_makes_a_name_full(letter in b'A'..=b'Z') {
            prop_assert!(!relative(u16::from(letter), u16::from(b':')));
        }
    }
}
