//! 在るものの表示する名前と型の名前と属性。

use sake_host::{HostPath, Listed, ListedKind};
use sake_kernel32_core::files::attributes::HIDDEN;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;
use sake_winfiles::looking::{attribute_bits, look};
use sake_winfiles::volume::Kind;

use super::unmeasured;
use crate::fileinfo::request::{Named, Source};
use crate::fileinfo::{names, sfgao};
use crate::shell::Shell;

/// 表示する名前と型の名前と属性 (問わない名前は空、問わない属性は 0)。
pub(super) struct Told {
    pub(super) display: Vec<u8>,
    pub(super) kind: Vec<u8>,
    pub(super) attributes: u32,
}

/// 在るものの道筋と種類と、ディレクトリに在るままの最後の部分 (ドライブの根は `None`)。
struct Stored {
    path: HostPath,
    kind: Kind,
    leaf: Option<Vec<u8>>,
}

/// ディレクトリ `dir` の中の名前とその種類。
fn children(state: &mut dyn Shell, dir: &HostPath) -> Result<Vec<Listed>, Halt> {
    state.files().list(dir).map_err(Halt::Storage)
}

/// 在る道筋 `path` の [`Stored`]。最後の部分は、親のディレクトリの中の大文字と小文字を区別せずに同じ名前。ASCII でない名前は測っていない。
fn stored(state: &mut dyn Shell, path: HostPath, kind: Kind) -> Result<Stored, Halt> {
    let Some((last, parent)) = path.parts().split_last() else {
        return Ok(Stored { path, kind, leaf: None });
    };
    let last = last.as_str().ok_or_else(unmeasured)?;
    for entry in children(state, &HostPath::new(parent.to_vec()))? {
        if let Some(name) = entry.name.as_str().filter(|name| name.eq_ignore_ascii_case(last)) {
            let leaf = Some(name.as_bytes().to_vec());
            return Ok(Stored { path, kind, leaf });
        }
    }
    Err(unmeasured())
}

/// ディレクトリ `dir` の中に、隠しでないフォルダー ([`sfgao::is_folder`]) が在るか。
fn has_folder(state: &mut dyn Shell, dir: &HostPath) -> Result<bool, Halt> {
    for entry in children(state, dir)? {
        let directory = match entry.kind {
            ListedKind::File { .. } => false,
            ListedKind::Directory => true,
        };
        let kind = if directory { Kind::Directory } else { Kind::File };
        if sfgao::is_folder(entry.name.as_bytes(), directory) && attribute_bits(state.files(), &dir.child(entry.name), kind) & HIDDEN == 0 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// 在るもの `stored` の SFGAO ([`sfgao`])。
fn shell_attributes(state: &mut dyn Shell, Stored { path, kind, leaf }: &Stored) -> Result<u32, Halt> {
    let Some(leaf) = leaf else {
        return Ok(sfgao::root(has_folder(state, path)?));
    };
    match kind {
        Kind::Directory => {
            let has = has_folder(state, path)?;
            Ok(sfgao::directory(attribute_bits(state.files(), path, Kind::Directory), has))
        }
        Kind::File => Ok(sfgao::file(leaf, attribute_bits(state.files(), path, Kind::File))),
    }
}

/// 番地 `path` の名前 `name` の [`Told`]。属性だけなら渡した名前から、他は在るものの名前から。空の名前は今のディレクトリ。無い名前はそのエラー。
///
/// 根とディレクトリの表示する名前 (属性だけのとき)、[`names::split`]・[`names::type_name`]・[`names::display_name`] の拒む名前、ASCII でない在る名前は測っていない。
pub(super) fn texts_of(state: &mut dyn Shell, asked: Named, (path, name): (Va, &[u8])) -> Result<Result<Told, WinError>, Halt> {
    let (found, directory) = match asked.source {
        Source::Attributes(directory) => (None, directory),
        Source::File if name.is_empty() => {
            let current = state.files().current_dir().clone();
            (Some(stored(state, current, Kind::Directory)?), true)
        }
        Source::File => match look(state.files(), path, Encoding::Ansi)? {
            Ok(_) if !name.is_ascii() => return Err(unmeasured()),
            Ok(seen) => (Some(stored(state, seen.path, seen.kind)?), seen.kind == Kind::Directory),
            Err(error @ (WinError::FILE_NOT_FOUND | WinError::PATH_NOT_FOUND)) => return Ok(Err(error)),
            Err(_) => return Err(unmeasured()),
        },
    };
    let root = match &found {
        Some(stored) => stored.leaf.is_none(),
        None => names::is_root(name),
    };
    let attributes = match &found {
        Some(stored) if asked.attributes => shell_attributes(state, stored)?,
        Some(_) | None => 0,
    };
    let leaf = found.and_then(|stored| stored.leaf);
    let (display, kind) = named(asked, leaf.as_deref(), name, Shape { root, directory })?;
    Ok(Ok(Told { display, kind, attributes }))
}

/// 名前の指すものの形。
#[derive(Clone, Copy)]
struct Shape {
    root: bool,
    directory: bool,
}

/// 表示する名前と型の名前 (問わない方は空)。在るものの名前は `leaf`、無ければ渡した名前 `name`。
fn named(asked: Named, leaf: Option<&[u8]>, name: &[u8], shape: Shape) -> Result<(Vec<u8>, Vec<u8>), Halt> {
    let kind_if = |kind: Vec<u8>| if asked.kind { kind } else { Vec::new() };
    if shape.root {
        return if asked.display { Err(unmeasured()) } else { Ok((Vec::new(), kind_if(b"Local Disk".to_vec()))) };
    }
    if !asked.display && !asked.kind {
        return Ok((Vec::new(), Vec::new()));
    }
    if shape.directory {
        let display = match (asked.display, leaf) {
            (false, _) => Vec::new(),
            (true, Some(stored)) => stored.to_vec(),
            (true, None) => return Err(unmeasured()),
        };
        return Ok((display, kind_if(b"File folder".to_vec())));
    }
    let (last, extension) = names::split(leaf.absent(Absent::Unset, name)).ok_or_else(unmeasured)?;
    let display = if asked.display { names::display_name(last, extension).ok_or_else(unmeasured)?.to_vec() } else { Vec::new() };
    Ok((display, kind_if(names::type_name(extension).ok_or_else(unmeasured)?)))
}
