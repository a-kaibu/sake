//! キーを作る関数 (RegCreateKeyA・RegCreateKeyExA と W 版)。

use sake_winapi::encoding::Encoding;
use sake_kernel32_core::handles::key::{KeyId, MAXIMUM_ALLOWED};
use sake_winapi::args::{AccessMask, Hkey, Options, Reserved};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::{HandleOut, SecurityIn};
use sake_winapi::step::{Answer, Halt};

use crate::answers::{KEY_WOW64_32KEY, KEY_WOW64_64KEY};
use crate::cases::RegistryCase;
use crate::keys::{Form, Keys, PREDEFINED_FIRST, Stop, finish, refused};
use crate::names::{Spelling, child, parts};
use crate::tree::{Known, Registry};

/// REG_CREATED_NEW_KEY
pub const CREATED_NEW_KEY: u32 = 1;
/// REG_OPENED_EXISTING_KEY
pub const OPENED_EXISTING_KEY: u32 = 2;
/// ERROR_BADKEY
const BAD_KEY: WinError = WinError::code::<1010>();

/// `RegCreateKeyEx` の引数。
type ExArgs = (Hkey, Va, Reserved, Va, Options, AccessMask, SecurityIn, HandleOut, Va);

/// 名前の並びの先のキーを、無ければ途中も時刻 `now` に作ってたどる。答えはキーと、作ったか。
///
/// 断る名前は、何も作る前に断る。
///
/// # Errors
///
/// [`parts`] と [`child`] の拒む名前。
pub(crate) fn create_path(registry: &mut Registry, from: KeyId, name: &[u16], now: u64) -> Result<(KeyId, bool), Halt> {
    let list = parts(name, Spelling::Strict)?;
    let mut at = from;
    let mut found = 0;
    while let Some(part) = list.get(found) {
        let Some(id) = child(registry, at, part)? else { break };
        at = id;
        found = found.saturating_add(1);
    }
    let created = found < list.len();
    for part in list.into_iter().skip(found) {
        registry.touch(at, now);
        at = registry.add(at, part, Known::All);
        registry.touch(at, now);
    }
    Ok((at, created))
}

/// `RegCreateKeyEx(キー, 名前, reserved, クラス, options, access, セキュリティ, 結果, 作ったか)`。
///
/// # 契約
/// - 拒む: 0 でない reserved・options、クラスの名前、セキュリティ属性、WOW64 の見え方を選ぶ access、空の名前、読めない引数、[`parts`]・[`child`]
///   の拒む名前、書けない受け取り先
/// - 後: 名前の先のキーを (無ければ途中も) 作って `access` の権利で開き、`*result` にハンドル、最後の引数に REG_CREATED_NEW_KEY か
///   REG_OPENED_EXISTING_KEY を書いて 0。キーでないハンドルは ERROR_INVALID_HANDLE @test(sake-registry-core::open tests::a_created_key_opens_by_any_spelling)
///   @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regw::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn reg_create_key_ex<F: Form>(mut keys: Keys<'_>, args: ExArgs) -> Result<Answer, Halt> {
    finish(create_ex(&mut keys, F::ENCODING, args))
}

/// [`reg_create_key_ex`] の中身。
fn create_ex(keys: &mut Keys<'_>, chars: Encoding, (key, name, reserved, class, options, access, security, result, disposition): ExArgs) -> Result<(), Stop> {
    if reserved.0 != 0 || options.0 != 0 {
        return Err(refused(RegistryCase::NonzeroReservedOrOptions).into());
    }
    if !keys.name(chars, class)?.is_empty() {
        return Err(refused(RegistryCase::ClassName).into());
    }
    if !security.is_null() {
        return Err(refused(RegistryCase::SecurityAttributes).into());
    }
    if access.0 & (KEY_WOW64_64KEY | KEY_WOW64_32KEY) != 0 {
        return Err(refused(RegistryCase::Wow64KeyView).into());
    }
    let name = keys.name(chars, name)?;
    if name.is_empty() {
        return Err(refused(RegistryCase::EmptyName).into());
    }
    let from = keys.opened(key)?.id;
    let (at, created) = create_path(keys.registry, from, &name, keys.now)?;
    keys.hand_out(at, access, result)?;
    Ok(keys.put(disposition, if created { CREATED_NEW_KEY } else { OPENED_EXISTING_KEY })?)
}

/// `RegCreateKey(キー, 名前, 結果)`: 全ての権利で作る。
///
/// # 契約
/// - 拒む: 読めない名前、[`parts`]・[`child`] の拒む名前、書けない受け取り先
/// - 後: 空か NULL の名前は、予め決まったキーならそのハンドルをそのまま書き、開いたキーなら何も書かずに ERROR_BADKEY (guest/regops.golden)。
///   キーでないハンドルは受け取り先を NULL にして ERROR_INVALID_HANDLE @test(sake-registry-core::open tests::a_created_key_opens_by_any_spelling) @test(sake::guests regops::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn reg_create_key<F: Form>(mut keys: Keys<'_>, args: (Hkey, Va, HandleOut)) -> Result<Answer, Halt> {
    finish(create(&mut keys, F::ENCODING, args))
}

/// [`reg_create_key`] の中身。
fn create(keys: &mut Keys<'_>, chars: Encoding, (key, name, result): (Hkey, Va, HandleOut)) -> Result<(), Stop> {
    let name = keys.name(chars, name)?;
    let from = keys.opened_into(key, result)?.id;
    if name.is_empty() {
        return if key.0 < PREDEFINED_FIRST { Err(Stop::Told(BAD_KEY)) } else { Ok(keys.put_handle(result, key.0)?) };
    }
    let (at, _) = create_path(keys.registry, from, &name, keys.now)?;
    Ok(keys.hand_out(at, AccessMask(MAXIMUM_ALLOWED), result)?)
}
