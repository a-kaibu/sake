//! ハッシュの提供者とハッシュのハンドルの表: `BCryptOpenAlgorithmProvider` ("MD5"・"SHA1"・"SHA256"・"SHA384"・"SHA512")・
//! `BCryptGetProperty`・`BCryptCreateHash`・`BCryptHashData`・`BCryptFinishHash`・`BCryptDestroyHash`。
//!
//! 全て Windows 実機 (guest/x64bcrypt.golden) で測った。提供者のハンドルは乱数の提供者と同じ所が渡し、ここはその種類を持つ。
//! 測っていない使い方は `None` で答え、呼び出し側が拒む。

use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::{BUFFER_TOO_SMALL, Hash, INVALID_HANDLE, INVALID_PARAMETER, Running, SUCCESS};

/// BCRYPT_ALG_HANDLE_HMAC_FLAG。
pub const HMAC: u32 = 8;
/// 最初に渡すハッシュのハンドル。
const FIRST: u32 = 0x00BE_0000;
/// ハンドルの間隔。
const STEP: u32 = 0x10;

/// ハッシュの提供者。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub struct Provider {
    /// ハッシュの種類。
    #[save(1)]
    pub hash: Hash,
    /// HMAC か。
    #[save(2)]
    pub keyed: bool,
}

/// 作ったハッシュ。
#[derive(Debug, Clone, PartialEq, Eq, Save)]
struct Object {
    #[save(1)]
    hash: Hash,
    /// データを足している所 (値を取り出した後は無い)。
    #[save(2)]
    inner: Option<Running>,
    /// HMAC の外の始まり。
    #[save(3)]
    outer: Option<Running>,
}

/// ハッシュの表。
#[derive(Debug, Default, Save)]
pub struct Hashes {
    /// 開いているハッシュの提供者。
    #[save(1)]
    providers: BTreeMap<u32, Provider>,
    /// 渡したハッシュのハンドルの数。
    #[save(2)]
    made: u32,
    /// 使えるハッシュ。
    #[save(3)]
    live: BTreeMap<u32, Object>,
}

impl Hashes {
    /// 提供者のハンドル `handle` の種類を覚える。
    pub fn opened(&mut self, handle: u32, provider: Provider) {
        self.providers.insert(handle, provider);
    }

    /// 提供者のハンドル `handle` を忘れる。
    pub fn closed(&mut self, handle: u32) {
        self.providers.remove(&handle);
    }

    /// 開いているハッシュの提供者 `handle`。
    #[must_use]
    pub fn provider(&self, handle: u32) -> Option<Provider> {
        self.providers.get(&handle).copied()
    }

    /// 提供者 `provider` のハッシュを作ってハンドルを渡す。HMAC でない提供者は鍵を受けない。
    ///
    /// # 契約
    /// - 拒む: 開いていない提供者、鍵の有無が提供者の種類と合わないとき、渡し尽くしたときは `None`
    /// - 後: 前に渡していないハンドル @test(a_hash_is_fed_and_finished_once)
    /// - 変える: self
    pub fn create(&mut self, provider: u32, secret: Option<&[u8]>) -> Option<u32> {
        let Provider { hash, keyed } = self.provider(provider)?;
        let (inner, outer) = match (keyed, secret) {
            (true, Some(secret)) => {
                let (inner, outer) = Running::keyed(hash, secret);
                (inner, Some(outer))
            }
            (false, None) => (Running::new(hash), None),
            (true, None) | (false, Some(_)) => return None,
        };
        let handle = self.made.checked_mul(STEP)?.checked_add(FIRST)?;
        self.made = self.made.checked_add(1)?;
        self.live.insert(handle, Object { hash, inner: Some(inner), outer });
        Some(handle)
    }

    /// `BCryptHashData` の答え。
    ///
    /// # 契約
    /// - 拒む: 使っていないハンドルは `None`
    /// - 後: 値を取り出す前なら `data` を足して STATUS_SUCCESS、後なら STATUS_INVALID_HANDLE @test(a_hash_is_fed_and_finished_once)
    /// - 変える: self
    pub fn add(&mut self, handle: u32, data: &[u8]) -> Option<u32> {
        let object = self.live.get_mut(&handle)?;
        let Some(inner) = object.inner.as_mut() else { return Some(INVALID_HANDLE) };
        inner.add(data);
        Some(SUCCESS)
    }

    /// `BCryptFinishHash` の答えと、成功なら書く値。
    ///
    /// # 契約
    /// - 拒む: 使っていないハンドルは `None`
    /// - 後: 取り出した後なら STATUS_INVALID_HANDLE、`room` が値の長さと違えば STATUS_INVALID_PARAMETER で何も変えない。他は値 @test(a_hash_is_fed_and_finished_once)
    /// - 変える: self
    pub fn finish(&mut self, handle: u32, room: usize) -> Option<(u32, Vec<u8>)> {
        let object = self.live.get_mut(&handle)?;
        if object.inner.is_none() {
            return Some((INVALID_HANDLE, Vec::new()));
        }
        if room != object.hash.size() {
            return Some((INVALID_PARAMETER, Vec::new()));
        }
        let mut value = object.inner.take()?.value();
        if let Some(mut outer) = object.outer.take() {
            outer.add(&value);
            value = outer.value();
        }
        Some((SUCCESS, value))
    }

    /// `BCryptDestroyHash` の答え。
    ///
    /// # 契約
    /// - 拒む: 使っていないハンドルは `None`
    /// - 後: 忘れて STATUS_SUCCESS @test(a_hash_is_fed_and_finished_once)
    /// - 変える: self
    pub fn destroy(&mut self, handle: u32) -> Option<u32> {
        self.live.remove(&handle).map(|_| SUCCESS)
    }
}

/// ハッシュのオブジェクトの大きさ (BCRYPT_OBJECT_LENGTH)。
///
/// # 契約
/// - 後: Windows の答える大きさ @test(sake::guests x64bcrypt::the_default_host_matches_windows)
#[must_use]
pub const fn object_length(provider: Provider) -> u32 {
    match (provider.hash, provider.keyed) {
        (Hash::Md5, false) => 0x136,
        (Hash::Sha1 | Hash::Sha256, false) => 0x146,
        (Hash::Md5, true) => 0x196,
        (Hash::Sha384 | Hash::Sha512, false) | (Hash::Sha1 | Hash::Sha256, true) => 0x1a6,
        (Hash::Sha384 | Hash::Sha512, true) => 0x246,
    }
}

/// `BCryptGetProperty` の答える 4 バイトの値と、その結果の状態。
///
/// # 契約
/// - 拒む: 測っていない名前は `None`
/// - 後: "ObjectLength" はオブジェクトの大きさ、"HashDigestLength" は値の長さ @test(the_two_properties_are_known)
#[must_use]
pub fn property(provider: Provider, name: &[u16]) -> Option<u32> {
    if name.iter().copied().eq("ObjectLength".encode_utf16()) {
        return Some(object_length(provider));
    }
    name.iter().copied().eq("HashDigestLength".encode_utf16()).then(|| u32::try_from(provider.hash.size()).ok()).flatten()
}

/// 4 バイトの値の入れ物 `room` への `BCryptGetProperty` の答え。`room` が無ければ大きさだけを答える。
///
/// # 契約
/// - 後: 入れ物が無いか 4 バイト以上なら STATUS_SUCCESS、他は STATUS_BUFFER_TOO_SMALL @test(the_two_properties_are_known)
#[must_use]
pub const fn property_status(room: Option<u32>) -> u32 {
    match room {
        Some(room) if room < 4 => BUFFER_TOO_SMALL,
        Some(_) | None => SUCCESS,
    }
}

#[cfg(test)]
mod tests {
    use super::{Hashes, Provider, object_length, property, property_status};
    use crate::{Hash, INVALID_HANDLE, INVALID_PARAMETER, Running, SUCCESS};
    use proptest::prelude::*;

    proptest! {
        /// 足して一度だけ取り出せる。取り出した後は足せない。
        #[test]
        fn a_hash_is_fed_and_finished_once(data in prop::collection::vec(any::<u8>(), 0..100), key in prop::collection::vec(any::<u8>(), 0..100), keyed: bool) {
            let mut table = Hashes::default();
            table.opened(1, Provider { hash: Hash::Sha256, keyed });
            let secret = keyed.then_some(key.as_slice());
            prop_assert_eq!(table.create(2, secret), None);
            prop_assert_eq!(table.create(1, (!keyed).then_some(key.as_slice())), None);
            let handle = table.create(1, secret).unwrap();
            prop_assert_eq!(table.add(handle, &data), Some(SUCCESS));
            prop_assert_eq!(table.finish(handle, 31), Some((INVALID_PARAMETER, Vec::new())));
            let expected = if keyed {
                let (mut inner, mut outer) = Running::keyed(Hash::Sha256, &key);
                inner.add(&data);
                outer.add(&inner.value());
                outer.value()
            } else {
                let mut running = Running::new(Hash::Sha256);
                running.add(&data);
                running.value()
            };
            prop_assert_eq!(table.finish(handle, 32), Some((SUCCESS, expected)));
            prop_assert_eq!(table.add(handle, &data), Some(INVALID_HANDLE));
            prop_assert_eq!(table.finish(handle, 32), Some((INVALID_HANDLE, Vec::new())));
            prop_assert_eq!(table.destroy(handle), Some(SUCCESS));
            prop_assert_eq!(table.destroy(handle), None);
            table.closed(1);
            prop_assert_eq!(table.provider(1), None);
        }

        /// 二つの性質の他は答えない。4 バイトより小さい入れ物は断る。
        #[test]
        fn the_two_properties_are_known(room in prop::option::of(0_u32..16), keyed: bool) {
            let provider = Provider { hash: Hash::Sha384, keyed };
            let wide = |name: &str| name.encode_utf16().collect::<Vec<u16>>();
            prop_assert_eq!(property(provider, &wide("HashDigestLength")), Some(48));
            prop_assert_eq!(property(provider, &wide("ObjectLength")), Some(object_length(provider)));
            prop_assert_eq!(property(provider, &wide("BlockLength")), None);
            let status = property_status(room);
            prop_assert_eq!(status == SUCCESS, room.is_none_or(|room| room >= 4));
        }
    }
}
