//! キーを作る関数 (RegCreateKeyA・RegCreateKeyExA と W 版)。

use sake_winapi::encoding::Encoding;
use sake_kernel32_core::handles::key::{KeyId, MAXIMUM_ALLOWED};
use sake_winapi::args::{AccessMask, Hkey, Options, Reserved};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::{HandleOut, SecurityIn};
use sake_winapi::security::inherits;
use sake_winapi::step::{Answer, Halt};

use crate::cases::RegistryCase;
use crate::class::Class;
use crate::classes::Made;
use crate::keys::{Form, Keys, Need, Unusable, PREDEFINED_FIRST, Stop, finish, refused};
use crate::names::{Spelling, child, parts};
use crate::tree::{Known, Lasting, Registry};

/// REG_CREATED_NEW_KEY
pub const CREATED_NEW_KEY: u32 = 1;
/// REG_OPENED_EXISTING_KEY
pub const OPENED_EXISTING_KEY: u32 = 2;
/// ERROR_BADKEY
const BAD_KEY: WinError = WinError::code::<1010>();
/// ERROR_CHILD_MUST_BE_VOLATILE
pub(crate) const CHILD_MUST_BE_VOLATILE: WinError = WinError::code::<1021>();
/// REG_OPTION_VOLATILE
const REG_OPTION_VOLATILE: u32 = 1;

/// `RegCreateKeyEx` の引数。
type ExArgs = (Hkey, Va, Reserved, Va, Options, AccessMask, SecurityIn, HandleOut, Va);

/// [`create_path`] の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Path {
    /// 先のキーと、作ったか。
    Reached(KeyId, bool),
    /// 揮発のキーの下に、残るキーは作れない。名前の途中まで在ったか。何も作らない。
    ChildMustBeVolatile { traversed: bool },
}

/// 名前の並びの先のキーを、無ければ途中も時刻 `now` に `lasting` とクラス `class` で作ってたどる。
///
/// 断る名前は、何も作る前に断る。
///
/// # Errors
///
/// [`parts`] と [`child`] の拒む名前。
pub(crate) fn create_path(registry: &mut Registry, from: KeyId, name: &[u16], (now, lasting, class): (u64, Lasting, &Class)) -> Result<Path, Halt> {
    let list = parts(name, Spelling::Strict)?;
    let mut at = from;
    let mut found = 0;
    while let Some(part) = list.get(found) {
        let Some(id) = child(registry, at, part)? else { break };
        at = id;
        found = found.saturating_add(1);
    }
    let created = found < list.len();
    if created && lasting == Lasting::Kept && registry.is_volatile(at) {
        return Ok(Path::ChildMustBeVolatile { traversed: found > 0 });
    }
    for part in list.into_iter().skip(found) {
        registry.touch(at, now);
        at = registry.add_lasting(at, part, (Known::All, lasting, class.clone()));
        registry.touch(at, now);
    }
    Ok(Path::Reached(at, created))
}

/// `RegCreateKeyEx(キー, 名前, reserved, クラス, options, access, セキュリティ, 結果, 作ったか)`。
///
/// # 契約
/// - 拒む: REG_OPTION_VOLATILE のほかの options、変換できないクラス、[`inherits`] の拒むセキュリティ属性、[`Keys::view_start`] の拒む WOW64 の見え方、
///   読めない引数、[`parts`]・[`child`] の拒む名前、書けない受け取り先
/// - 後: 名前の先のキーを (無ければ途中も) 作って `access` の権利で開き、`*result` にハンドル、最後の引数に REG_CREATED_NEW_KEY か
///   REG_OPENED_EXISTING_KEY を書いて 0。属性の継承の印はハンドルの印にする。0 でない reserved は何も書かずに ERROR_INVALID_PARAMETER。WOW64 の見え方は [`Keys::view_start`] の通りで、両方の印は `*result` を NULL にして
///   ERROR_INVALID_PARAMETER @test(sake::guests regwowcreate::the_default_host_matches_windows)。
///   新しく作るキー (途中も) は渡したクラスを持つ。長すぎるクラスは何も作らずに [`Keys::class`] のエラー @test(sake::guests regclass::the_default_host_matches_windows)。
///   揮発のキーの下に残るキーを作る呼び出しは ERROR_CHILD_MUST_BE_VOLATILE で `*result` を NULL にする (途中のキーが在ったときだけ最後の
///   引数に REG_OPENED_EXISTING_KEY を書く) @test(sake::guests regvolatile::the_default_host_matches_windows)。
///   NULL の名前は何も書かずに ERROR_BADKEY、空の名前は親のキーを新しいハンドルで開く @test(sake::guests regempty::the_default_host_matches_windows)。
///   消したキーは `*result` を NULL にして ERROR_KEY_DELETED @test(sake::guests regdead::the_default_host_matches_windows)。
///   キーでないハンドルは ERROR_INVALID_HANDLE @test(sake-registry-core::open tests::a_created_key_opens_by_any_spelling)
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
    if reserved.0 != 0 {
        return Err(Stop::Told(WinError::INVALID_PARAMETER));
    }
    let lasting = match options.0 {
        0 => Lasting::Kept,
        REG_OPTION_VOLATILE => Lasting::Volatile,
        _ => return Err(refused(RegistryCase::UnmeasuredOptions).into()),
    };
    let class = keys.class(chars, class)?;
    let inherit = !security.is_null() && inherits(keys.guest.reborrow(), security)?;
    if name.get() == 0 {
        return Err(Stop::Told(BAD_KEY));
    }
    let name = keys.name(chars, name)?;
    let from = match keys.lookup(key, Need::Nothing)? {
        Ok(opened) => opened.at,
        Err(refusal @ Unusable::Refused(_)) => return Err(keys.cleared(result, refusal.error())),
        Err(Unusable::NotAKey) => return Err(Stop::Told(WinError::INVALID_HANDLE)),
    };
    let from = match keys.view_start(key, from, (&name, access))? {
        Ok(from) => from,
        Err(error) => return Err(keys.cleared(result, error)),
    };
    // 空の名前は親のキーそのものを、新しいハンドルで開く。
    let made = if name.is_empty() { Made::Reached(from, false) } else { keys.create(from, &name, (keys.now, lasting, &class))? };
    let (at, created) = match made {
        Made::Reached(at, created) => (at, created),
        Made::ChildMustBeVolatile { traversed } => {
            if traversed {
                keys.put(disposition, OPENED_EXISTING_KEY)?;
            }
            return Err(keys.cleared(result, CHILD_MUST_BE_VOLATILE));
        }
    };
    let handle = keys.hand_out(at.id(), access, result)?;
    keys.handles.set_inherited(handle, inherit);
    Ok(keys.put(disposition, if created { CREATED_NEW_KEY } else { OPENED_EXISTING_KEY })?)
}

/// `RegCreateKey(キー, 名前, 結果)`: 全ての権利で作る。
///
/// # 契約
/// - 拒む: 読めない名前、[`parts`]・[`child`] の拒む名前、書けない受け取り先
/// - 後: 揮発のキーの下の新しいキーは ERROR_CHILD_MUST_BE_VOLATILE。空か NULL の名前は、予め決まったキーならそのハンドルをそのまま書き、開いたキーなら何も書かずに ERROR_BADKEY (guest/regops.golden)。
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
    if name.is_empty() && keys.is_key(key)? {
        return if key.0 < PREDEFINED_FIRST { Err(Stop::Told(BAD_KEY)) } else { Ok(keys.put_handle(result, key.0)?) };
    }
    let from = keys.opened_into(key, result)?.at;
    let Made::Reached(at, _) = keys.create(from, &name, (keys.now, Lasting::Kept, &Class::default()))? else {
        return Err(keys.cleared(result, CHILD_MUST_BE_VOLATILE));
    };
    keys.hand_out(at.id(), AccessMask(MAXIMUM_ALLOWED), result)?;
    Ok(())
}
