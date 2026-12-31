//! 暗号のサービスのハッシュの計算: CALG_MD5・CALG_SHA1・CALG_SHA_256・CALG_SHA_384・CALG_SHA_512。

use sake_save::Save;

use sake_cng_core::{Hash, Running};

/// CALG_MD5。
const CALG_MD5: u32 = 0x8003;
/// CALG_SHA1。
const CALG_SHA1: u32 = 0x8004;
/// CALG_SHA_256・CALG_SHA_384・CALG_SHA_512。
const CALG_SHA_256: u32 = 0x800C;
const CALG_SHA_384: u32 = 0x800D;
const CALG_SHA_512: u32 = 0x800E;
/// 測ったどの提供者も NTE_BAD_ALGID で断る、ハッシュの番号。
const REFUSED_HASHES: [u32; 2] = [0x800B, 0x800F];

/// ハッシュの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Algorithm {
    /// CALG_MD5。
    Md5,
    /// CALG_SHA1。
    Sha1,
    /// CALG_SHA_256。
    Sha256,
    /// CALG_SHA_384。
    Sha384,
    /// CALG_SHA_512。
    Sha512,
}

impl Algorithm {
    /// `id` の種類。
    ///
    /// # 契約
    /// - 拒む: 扱うハッシュの番号でなければ `None`
    /// - 後: 番号の種類 @kani(advapi_crypt_algorithms)
    pub(super) const fn of(id: u32) -> Option<Algorithm> {
        match id {
            CALG_MD5 => Some(Algorithm::Md5),
            CALG_SHA1 => Some(Algorithm::Sha1),
            CALG_SHA_256 => Some(Algorithm::Sha256),
            CALG_SHA_384 => Some(Algorithm::Sha384),
            CALG_SHA_512 => Some(Algorithm::Sha512),
            _ => None,
        }
    }

    /// 計算する種類。
    ///
    /// # 契約
    /// - 後: 番号の名前のハッシュ @test(sake::guests cryptsha2::the_default_host_matches_windows)
    pub(super) const fn hash(self) -> Hash {
        match self {
            Algorithm::Md5 => Hash::Md5,
            Algorithm::Sha1 => Hash::Sha1,
            Algorithm::Sha256 => Hash::Sha256,
            Algorithm::Sha384 => Hash::Sha384,
            Algorithm::Sha512 => Hash::Sha512,
        }
    }

    /// ALG_ID (HP_ALGID の答え)。
    ///
    /// # 契約
    /// - 後: [`Algorithm::of`] の逆 @kani(advapi_crypt_algorithms)
    pub(super) const fn id(self) -> u32 {
        match self {
            Algorithm::Md5 => CALG_MD5,
            Algorithm::Sha1 => CALG_SHA1,
            Algorithm::Sha256 => CALG_SHA_256,
            Algorithm::Sha384 => CALG_SHA_384,
            Algorithm::Sha512 => CALG_SHA_512,
        }
    }

    /// 値の長さ (HP_HASHSIZE の答え)。
    ///
    /// # 契約
    /// - 後: MD5 は 16、SHA-1 は 20、SHA-2 は名前のビット数を 8 で割ったバイト @kani(advapi_crypt_algorithms) @test(sake::guests cryptsha2::the_default_host_matches_windows)
    pub(super) const fn size(self) -> u32 {
        match self {
            Algorithm::Md5 => 16,
            Algorithm::Sha1 => 20,
            Algorithm::Sha256 => 32,
            Algorithm::Sha384 => 48,
            Algorithm::Sha512 => 64,
        }
    }
}

/// 種類 `id` を断るのが、提供者によらず NTE_BAD_ALGID か。
pub(super) fn refused_everywhere(id: u32) -> bool {
    REFUSED_HASHES.contains(&id)
}

/// 取っている途中か、値を取り出したハッシュ。
#[derive(Clone, Debug, Save)]
enum State {
    /// データを足せる。
    Open(Running),
    /// 値を取り出した (もうデータを足せない)。
    Done(Vec<u8>),
}

/// 一つのハッシュ。
#[derive(Clone, Debug, Save)]
pub(super) struct Hashing {
    /// 種類。
    algorithm: Algorithm,
    /// 計算の状態。
    state: State,
}

impl Hashing {
    /// 種類 `algorithm` の空のハッシュ。
    ///
    /// # 契約
    /// - 後: データを足せる空のハッシュ @test(sake::guests crypta::the_default_host_matches_windows)
    pub(super) const fn new(algorithm: Algorithm) -> Hashing {
        Hashing { algorithm, state: State::Open(Running::new(algorithm.hash())) }
    }

    /// 種類。
    ///
    /// # 契約
    /// - 後: 作ったときの種類 @test(sake::guests cryptmd5::the_default_host_matches_windows)
    pub(super) const fn algorithm(&self) -> Algorithm {
        self.algorithm
    }

    /// もうデータを足せないか。
    ///
    /// # 契約
    /// - 後: 値を取り出した後なら真 @test(sake::guests cryptmd5::the_default_host_matches_windows)
    pub(super) const fn finished(&self) -> bool {
        matches!(self.state, State::Done(_))
    }

    /// `bytes` を足す。
    ///
    /// # 契約
    /// - 前: 値を取り出していない (後なら何も変えない)
    /// - 後: 今までのデータの後に `bytes` を続けたハッシュ @test(sake::guests crypta::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u8]))]
    pub(super) fn add(&mut self, bytes: &[u8]) {
        match &mut self.state {
            State::Open(running) => running.add(bytes),
            State::Done(_) => {}
        }
    }

    /// ハッシュの値。取り出すとデータを足せなくなる。
    ///
    /// # 契約
    /// - 後: 足したデータのハッシュ ([`Algorithm::size`] バイト)。何度でも同じ値 @test(sake::guests cryptmd5::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> Vec<u8>)]
    pub(super) fn value(&mut self) -> Vec<u8> {
        let value = match &self.state {
            State::Open(running) => running.clone().value(),
            State::Done(value) => value.clone(),
        };
        self.state = State::Done(value.clone());
        value
    }
}
