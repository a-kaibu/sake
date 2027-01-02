//! キーを消す関数 (RegDeleteKeyA・RegDeleteKeyExA・RegDeleteTreeA と W 版)。

#[cfg(test)]
mod tests;

use sake_winapi::encoding::Encoding;
use sake_winapi::args::{AccessMask, Hkey, Reserved};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::cases::RegistryCase;
use crate::classes::Target;
use crate::keys::{Form, Keys, Need, Opened, Stop, finish, lost, refused};
use crate::names::{Spelling, walk};

/// `RegDeleteKeyEx(キー, 名前, access, reserved)`: `access` の WOW64 の印でキーの見え方を選ぶ。
///
/// # 契約
/// - 拒む: [`Keys::view_start`] の拒む見え方、読めない名前、[`walk`] の拒む名前、Windows の持つキー
/// - 後: 名前の先のキー (空の名前はキー自身) を消して 0。子のあるキーは消さずに ERROR_ACCESS_DENIED、無ければ ERROR_FILE_NOT_FOUND、
///   NULL の名前か 0 でない reserved は ERROR_INVALID_PARAMETER。ハンドルの権利は問わない @test(only_a_leaf_is_deleted_alone) @test(sake::guests regops::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn reg_delete_key_ex<F: Form>(mut keys: Keys<'_>, args: (Hkey, Va, AccessMask, Reserved)) -> Result<Answer, Halt> {
    finish(delete(&mut keys, F::ENCODING, args))
}

/// `RegDeleteKey(キー, 名前)`: 印の無い [`reg_delete_key_ex`] と同じ。
///
/// # 契約
/// - 拒む: [`reg_delete_key_ex`] の拒むもの
/// - 後: [`reg_delete_key_ex`] の答え @test(only_a_leaf_is_deleted_alone) @test(sake::guests registry::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn reg_delete_key<F: Form>(keys: Keys<'_>, (key, name): (Hkey, Va)) -> Result<Answer, Halt> {
    reg_delete_key_ex::<F>(keys, (key, name, AccessMask(0), Reserved(0)))
}

/// [`reg_delete_key_ex`] の中身。
fn delete(keys: &mut Keys<'_>, chars: Encoding, (key, name, access, reserved): (Hkey, Va, AccessMask, Reserved)) -> Result<(), Stop> {
    if name.get() == 0 || reserved.0 != 0 {
        return Err(Stop::Told(WinError::INVALID_PARAMETER));
    }
    let name = keys.name(chars, name)?;
    let from = keys.opened(key, Need::Nothing)?.at;
    let from = keys.view_start(key, from, (&name, access))?.map_err(Stop::Told)?;
    let at = keys.walk(from, &name, Spelling::Strict)?.ok_or(Stop::Told(WinError::FILE_NOT_FOUND))?;
    // 重ねたキーは利用者の側、無ければマシンの側のキーを消す (guest/regclasses.golden の delete.*)。
    let id = Keys::written_key(at)?;
    if !keys.whole(Target::Key(id))?.children.is_empty() {
        return Err(Stop::Told(WinError::ACCESS_DENIED));
    }
    keys.registry.remove(id, keys.now);
    Ok(())
}

/// `RegDeleteTree(キー, 名前)`。
///
/// # 契約
/// - 拒む: 読めない名前、[`walk`] の拒む名前、下に Windows の持つキーのあるキー (何も消さない)
/// - 後: 名前があればそのキーを下ごと消し、空か NULL ならキーの下のキーと値を消す。ハンドルに値を読む権利が無いか、値があるのに書く権利が
///   無ければ、下のキーだけを消して ERROR_ACCESS_DENIED @test(a_tree_is_deleted_whole) @test(sake::guests regops::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn reg_delete_tree<F: Form>(mut keys: Keys<'_>, args: (Hkey, Va)) -> Result<Answer, Halt> {
    finish(delete_tree(&mut keys, F::ENCODING, args))
}

/// [`reg_delete_tree`] の中身。
fn delete_tree(keys: &mut Keys<'_>, chars: Encoding, (key, name): (Hkey, Va)) -> Result<(), Stop> {
    let name = keys.name(chars, name)?;
    let Opened { at, rights } = keys.opened(key, Need::Nothing)?;
    let Target::Key(from) = at else { return Err(refused(RegistryCase::ClassesTree).into()) };
    let top = walk(keys.registry, from, &name, Spelling::Strict)?.ok_or(Stop::Told(WinError::FILE_NOT_FOUND))?;
    let mut below = Vec::new();
    let mut pending = vec![top];
    while let Some(id) = pending.pop() {
        pending.extend(keys.whole(Target::Key(id))?.children.ids());
        below.push(id);
    }
    // 親を子より先に積んだので、後ろから消すと子のないキーになっている。`top` は `below` の先頭。
    for id in below.into_iter().skip(usize::from(name.is_empty())).rev() {
        keys.registry.remove(id, keys.now);
    }
    if !name.is_empty() {
        return Ok(());
    }
    let values = &mut keys.registry.node_mut(top).ok_or(lost())?.values;
    if !rights.query() || (!values.is_empty() && !rights.set()) {
        return Err(Stop::Told(WinError::ACCESS_DENIED));
    }
    if !values.is_empty() {
        values.clear();
        keys.registry.touch(top, keys.now);
    }
    Ok(())
}
