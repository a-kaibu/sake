//! 暗号のサービスのハッシュの計算: CALG_MD5 と CALG_SHA1。

use md5::{Digest, Md5};
use sha1::Sha1;

/// CALG_MD5。
const CALG_MD5: u32 = 0x8003;
/// CALG_SHA1。
const CALG_SHA1: u32 = 0x8004;

/// ハッシュの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Algorithm {
    /// CALG_MD5。
    Md5,
    /// CALG_SHA1。
    Sha1,
}

impl Algorithm {
    /// `id` の種類。
    ///
    /// # 契約
    /// - 拒む: CALG_MD5 と CALG_SHA1 でなければ `None`
    /// - 後: 番号の種類 @kani(advapi_crypt_algorithms)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(u32) -> Option<Algorithm>)]
    pub(super) const fn of(id: u32) -> Option<Algorithm> {
        match id {
            CALG_MD5 => Some(Algorithm::Md5),
            CALG_SHA1 => Some(Algorithm::Sha1),
            _ => None,
        }
    }

    /// ALG_ID (HP_ALGID の答え)。
    ///
    /// # 契約
    /// - 後: [`Algorithm::of`] の逆 @kani(advapi_crypt_algorithms)
    ///
    /// 篩型で絞らない: 種類ごとに決まった値を返すだけ
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn id(self) -> u32 {
        match self {
            Algorithm::Md5 => CALG_MD5,
            Algorithm::Sha1 => CALG_SHA1,
        }
    }

    /// 値の長さ (HP_HASHSIZE の答え)。
    ///
    /// # 契約
    /// - 後: MD5 は 16、SHA-1 は 20 バイト @kani(advapi_crypt_algorithms) @test(sake::guests crypta::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 種類ごとに決まった値を返すだけ
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn size(self) -> u32 {
        match self {
            Algorithm::Md5 => 16,
            Algorithm::Sha1 => 20,
        }
    }
}

/// データを足している途中のハッシュ。
#[derive(Clone, Debug)]
enum Running {
    /// CALG_MD5。
    Md5(Md5),
    /// CALG_SHA1。
    Sha1(Sha1),
}

/// 取っている途中か、値を取り出したハッシュ。
#[derive(Clone, Debug)]
enum State {
    /// データを足せる。
    Open(Running),
    /// 値を取り出した (もうデータを足せない)。
    Done(Vec<u8>),
}

/// 一つのハッシュ。
#[derive(Clone, Debug)]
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
    #[flux_rs::spec(fn(Algorithm) -> Hashing)]
    pub(super) fn new(algorithm: Algorithm) -> Hashing {
        let running = match algorithm {
            Algorithm::Md5 => Running::Md5(Md5::new()),
            Algorithm::Sha1 => Running::Sha1(Sha1::new()),
        };
        Hashing { algorithm, state: State::Open(running) }
    }

    /// 種類。
    ///
    /// # 契約
    /// - 後: 作ったときの種類 @test(sake::guests cryptmd5::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> Algorithm)]
    pub(super) const fn algorithm(&self) -> Algorithm {
        self.algorithm
    }

    /// もうデータを足せないか。
    ///
    /// # 契約
    /// - 後: 値を取り出した後なら真 @test(sake::guests cryptmd5::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(super) const fn finished(&self) -> bool {
        matches!(self.state, State::Done(_))
    }

    /// `bytes` を足す。
    ///
    /// # 契約
    /// - 前: 値を取り出していない (後なら何も変えない)
    /// - 後: 今までのデータの後に `bytes` を続けたハッシュ @test(sake::guests crypta::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (足すだけ)
    #[flux_rs::spec(fn(&mut Self, &[u8]))]
    pub(super) fn add(&mut self, bytes: &[u8]) {
        match &mut self.state {
            State::Open(Running::Md5(md5)) => md5.update(bytes),
            State::Open(Running::Sha1(sha1)) => sha1.update(bytes),
            State::Done(_) => {}
        }
    }

    /// ハッシュの値。取り出すとデータを足せなくなる。
    ///
    /// # 契約
    /// - 後: 足したデータのハッシュ ([`Algorithm::size`] バイト)。何度でも同じ値 @test(sake::guests cryptmd5::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値はどのバイトでも (ハッシュの値)
    #[flux_rs::spec(fn(&mut Self) -> Vec<u8>)]
    pub(super) fn value(&mut self) -> Vec<u8> {
        let value = match &mut self.state {
            State::Open(Running::Md5(md5)) => md5.finalize_reset().to_vec(),
            State::Open(Running::Sha1(sha1)) => sha1.finalize_reset().to_vec(),
            State::Done(value) => value.clone(),
        };
        self.state = State::Done(value.clone());
        value
    }
}
