//! ncrypt の名前の付いた鍵: 置き場、`NCryptOpenKey`・`NCryptEnumKeys`。Windows 実機 (guest/ncryptname.golden) で測った。
//!
//! 置き場は利用者の鍵と機械の鍵 (NCRYPT_MACHINE_KEY_FLAG) で別で、名前は ASCII の大文字と小文字を区別しない。
//! 鍵は `NCryptFinalizeKey` で置き場に入り (同じ名前は後から仕上げたものが残る)、ハンドルを放しても残る。

use crate::Placed;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::properties::Settings;
use super::{BAD_FLAGS, INVALID_PARAMETER, NULL_REF, NcryptKeys, SILENT, Slot};
use crate::storage::SUCCESS;
use crate::{Algorithm, Curve, Key};

/// NTE_EXISTS (上書きの旗の無い、在る名前の作成)。
pub const EXISTS: u32 = 0x8009_000F;
/// NTE_BAD_KEYSET (無い名前、旧い鍵の種類の合わない名前)。
pub const BAD_KEYSET: u32 = 0x8009_0016;
/// NTE_NO_MORE_ITEMS (一覧の終わり)。
pub const NO_MORE_ITEMS: u32 = 0x8009_002A;

/// NCRYPT_MACHINE_KEY_FLAG。
pub(super) const MACHINE: u32 = 0x20;
/// NCRYPT_OVERWRITE_KEY_FLAG。
pub(super) const OVERWRITE: u32 = 0x80;
/// 名前の長さの上限 (終わりの 0 を除く)。
pub(super) const NAME_LIMIT: usize = 259;
/// AT_SIGNATURE。
const AT_SIGNATURE: u32 = 2;
/// 測った旧い鍵の種類の上限。
pub(super) const SPECS_MEASURED: u32 = 3;

/// 置き場の中で鍵を指すもの。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Save)]
pub(super) struct Identity {
    /// 機械の鍵。
    pub(super) machine: bool,
    /// ASCII の小文字にした名前。
    folded: Vec<u16>,
}

impl Identity {
    /// 名前 `name` の鍵。
    pub(super) fn new(name: &[u16], machine: bool) -> Self {
        let lower = |&unit: &u16| match u8::try_from(unit) {
            Ok(byte) => u16::from(byte.to_ascii_lowercase()),
            Err(_) => unit,
        };
        Self { machine, folded: name.iter().map(lower).collect() }
    }
}

/// 名前の付いた鍵のハンドルが覚えるもの。
#[derive(Debug, Clone, PartialEq, Eq, Save)]
pub(super) struct Named {
    /// 置き場の中の鍵。
    pub(super) identity: Identity,
    /// 作るときに渡した名前。
    pub(super) name: Vec<u16>,
    /// 作るときに渡した旧い鍵の種類。
    pub(super) spec: u32,
}

/// 置き場の鍵。
#[derive(Debug, Clone, PartialEq, Eq, Save)]
pub(super) struct Stored {
    /// 名前と旧い鍵の種類。
    named: Named,
    /// 鍵。
    key: Key,
    /// 残るプロパティ。
    settings: Settings,
}

/// 覚えた鍵 `stored` の一覧での名前。
fn key_name(Stored { named, key, .. }: &Stored) -> KeyName {
    let algorithm = key.public().algorithm();
    KeyName { name: named.name.clone(), algorithm: algorithm_name(algorithm), spec: listed_spec(algorithm, named.spec) }
}

/// 一覧に書く旧い鍵の種類 (dwLegacyKeySpec)。
const fn listed_spec(algorithm: Algorithm, spec: u32) -> u32 {
    match algorithm {
        Algorithm::Rsa if spec == AT_SIGNATURE => AT_SIGNATURE,
        Algorithm::Rsa => 1,
        Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. } => 0,
    }
}

/// `spec` で作った鍵を、旧い鍵の種類 `asked` で開けるか。
const fn opens(algorithm: Algorithm, spec: u32, asked: u32) -> bool {
    match algorithm {
        Algorithm::Rsa => asked == 0 || asked == listed_spec(algorithm, spec),
        Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. } if spec == AT_SIGNATURE => asked == AT_SIGNATURE,
        Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. } => asked == 0,
    }
}

/// アルゴリズムの名前。
pub(super) const fn algorithm_name(algorithm: Algorithm) -> &'static str {
    match algorithm {
        Algorithm::Rsa => "RSA",
        Algorithm::Ecdsa { curve: Curve::P256 } => "ECDSA_P256",
        Algorithm::Ecdsa { curve: Curve::P384 } => "ECDSA_P384",
        Algorithm::Ecdsa { curve: Curve::P521 } => "ECDSA_P521",
        Algorithm::Ecdh { curve: Curve::P256 } => "ECDH_P256",
        Algorithm::Ecdh { curve: Curve::P384 } => "ECDH_P384",
        Algorithm::Ecdh { curve: Curve::P521 } => "ECDH_P521",
    }
}

/// 番地の一覧を始めていない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotWalking;

/// `NCryptOpenKey` の引数。
#[derive(Debug, Clone, Copy)]
pub struct Lookup<'a> {
    /// pszKeyName。NULL は `None`。
    pub name: Option<&'a [u16]>,
    /// dwLegacyKeySpec。
    pub spec: u32,
    /// dwFlags。
    pub flags: u32,
}

/// `NCryptEnumKeys` の一覧の始まり。
#[derive(Debug, Clone, Copy)]
pub struct Walking {
    /// 状態の番地。
    pub state: u32,
    /// dwFlags。
    pub flags: u32,
}

/// `NCryptEnumKeys` の一覧の一つ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyName {
    /// pszName。
    pub name: Vec<u16>,
    /// pszAlgid。
    pub algorithm: &'static str,
    /// dwLegacyKeySpec。
    pub spec: u32,
}

impl KeyName {
    /// 番地 `base` に置く `NCryptKeyName` と、その後に続く二つの文字列。番地が 32 ビットを超えれば `None`。
    ///
    /// # 契約
    /// - 後: 初めの 2 語は名前とアルゴリズムの番地、次は旧い鍵の種類と 0 @test(a_key_name_block_points_at_its_strings)
    #[must_use]
    pub fn block(&self, Placed { base, pointers }: Placed) -> Option<Vec<u8>> {
        // 二つの番地と二つの DWORD。
        let header = u32::try_from(pointers.size().saturating_mul(2).saturating_add(8)).ok()?;
        let wide = |units: &[u16]| units.iter().copied().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        let name = wide(&self.name);
        let algorithm = wide(&self.algorithm.encode_utf16().collect::<Vec<_>>());
        let first = base.checked_add(header)?;
        let second = first.checked_add(u32::try_from(name.len()).ok()?)?;
        let mut block = Vec::new();
        pointers.put(&mut block, first);
        pointers.put(&mut block, second);
        block.extend([self.spec, 0].into_iter().flat_map(u32::to_le_bytes));
        block.extend(name);
        block.extend(algorithm);
        Some(block)
    }
}

/// `NCryptEnumKeys` の旗と範囲を断る答え。
///
/// # 契約
/// - 後: NCRYPT_MACHINE_KEY_FLAG と NCRYPT_SILENT_FLAG の他の旗は NTE_BAD_FLAGS、範囲の名前は NTE_INVALID_PARAMETER、他は `None` @test(a_walk_refuses_other_flags_and_a_scope)
#[must_use]
pub const fn walk_refusal(flags: u32, scoped: bool) -> Option<u32> {
    if flags & !(MACHINE | SILENT) != 0 {
        Some(BAD_FLAGS)
    } else if scoped {
        Some(INVALID_PARAMETER)
    } else {
        None
    }
}

impl NcryptKeys {
    /// 名前 `name` の鍵が置き場に在るか。
    pub(super) fn stores(&self, name: &[u16], machine: bool) -> bool {
        self.stored.contains_key(&Identity::new(name, machine))
    }

    /// 仕上げた名前の付いた鍵を置き場に入れる。
    pub(super) fn keep(&mut self, handle: u32, key: &Key) {
        if let Some(named) = self.named.get(&handle) {
            let settings = self.settings.get(&handle).map(Settings::persisted).absent_default(Absent::Unset);
            self.stored.insert(named.identity.clone(), Stored { named: named.clone(), key: key.clone(), settings });
        }
    }

    /// `handle` の名前の付いた鍵を置き場から消した答え。仕上げていない鍵と名前の無い鍵は置き場に触れない。
    pub(super) fn discard(&mut self, handle: u32) -> u32 {
        let finalized = matches!(self.live.get(&handle), Some(Slot::Ready(_)));
        match self.named.get(&handle) {
            Some(named) if finalized && self.stored.remove(&named.identity).is_none() => BAD_KEYSET,
            _ => SUCCESS,
        }
    }

    /// `NCryptOpenKey` の答え: 鍵のハンドルか SECURITY_STATUS。
    ///
    /// # 契約
    /// - 拒む: 測っていない旧い鍵の種類、渡し尽くしたハンドルは `None`
    /// - 後: 受けない旗は NTE_BAD_FLAGS、NULL の名前は 0x800706F4、種類 3 は NTE_INVALID_PARAMETER、無いか種類の合わない名前は NTE_BAD_KEYSET @test(named_keys_match_a_model) @test(sake::guests ncryptname::the_default_host_matches_windows)
    pub fn open(&mut self, Lookup { name, spec, flags }: Lookup) -> Option<Result<u32, u32>> {
        if flags & !(MACHINE | SILENT) != 0 {
            return Some(Err(BAD_FLAGS));
        }
        let Some(name) = name else { return Some(Err(NULL_REF)) };
        if spec >= SPECS_MEASURED {
            return (spec == SPECS_MEASURED).then_some(Err(INVALID_PARAMETER));
        }
        let found = self.stored.get(&Identity::new(name, flags & MACHINE != 0));
        let Some(stored) = found.filter(|stored| opens(stored.key.public().algorithm(), stored.named.spec, spec)) else { return Some(Err(BAD_KEYSET)) };
        let Stored { named, key, settings } = stored.clone();
        let handle = self.add(Slot::Ready(key))?;
        self.named.insert(handle, named);
        self.settings.insert(handle, settings);
        Some(Ok(handle))
    }

    /// 番地 `state` の一覧を始める。今の置き場の鍵を名前の順に覚える。
    ///
    /// # 契約
    /// - 後: [`NcryptKeys::walk`] は `machine` の側の鍵を一つずつ返す @test(named_keys_match_a_model)
    pub fn start_walk(&mut self, Walking { state, flags }: Walking) {
        let machine = flags & MACHINE != 0;
        let mut names = Vec::new();
        for identity in self.stored.keys().rev() {
            if identity.machine == machine {
                names.push(identity.clone());
            }
        }
        self.walks.insert(state, names);
    }

    /// 番地 `state` の一覧の次の鍵。終わりは `None`。
    ///
    /// # 契約
    /// - 後: 始めた後で消えた鍵は飛ばす @test(named_keys_match_a_model)
    pub fn walk(&mut self, state: u32) -> Result<Option<KeyName>, NotWalking> {
        let names = self.walks.get_mut(&state).ok_or(NotWalking)?;
        while let Some(identity) = names.pop() {
            if let Some(stored) = self.stored.get(&identity) {
                return Ok(Some(key_name(stored)));
            }
        }
        Ok(None)
    }

    /// [`NcryptKeys::walk`] が次に返すもの。一覧は進めない。
    ///
    /// # 契約
    /// - 後: 同じ番地の次の [`NcryptKeys::walk`] と同じ値 @test(named_keys_match_a_model)
    ///
    /// # Errors
    /// 始めていない番地。
    pub fn next_name(&self, state: u32) -> Result<Option<KeyName>, NotWalking> {
        let names = self.walks.get(&state).ok_or(NotWalking)?;
        Ok(names.iter().rev().find_map(|identity| self.stored.get(identity)).map(key_name))
    }

    /// 番地 `state` の一覧を忘れる (`NCryptFreeBuffer`)。
    ///
    /// # 契約
    /// - 後: [`NcryptKeys::walk`] は `NotWalking` @test(named_keys_match_a_model)
    pub fn end_walk(&mut self, state: u32) {
        self.walks.remove(&state);
    }
}
