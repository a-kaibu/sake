//! 暗号のサービスの関数の試験で共に使う、一つのプロセスの模型。

use sake_winapi::word::Word;
use sake_winapi::alloc::SoleHeap;
use sake_winapi::args::{AlgorithmId, Capacity, Flags, Hcrypt, ProviderType};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::hashes::{crypt_create_hash, crypt_hash_data};
use super::provider::crypt_acquire_context_a;
use super::{Crypt, Crypto};

/// ハンドルの受け取り先。
pub(crate) const OUT: Va = Va::new(0x40);
/// 大きさの番地。
pub(crate) const SIZE: Va = Va::new(0x50);
/// 値の番地。
pub(crate) const DATA: Va = Va::new(0x400);
/// 二つ目の値の番地。
pub(crate) const OTHER: Va = Va::new(0x4000);
/// NULL。
pub(crate) const NULL: Va = Va::new(0);
/// NULL のハンドル。
pub(crate) const NONE: Hcrypt = Hcrypt(0);
/// 旗の無いこと。
pub(crate) const PLAIN: Flags = Flags(0);
/// 書いていない所の語。
pub(crate) const UNTOUCHED: u32 = 0xCCCC_CCCC;
/// CALG_MD5 と CALG_SHA1。
pub(crate) const MD5: AlgorithmId = AlgorithmId(0x8003);
pub(crate) const SHA1: AlgorithmId = AlgorithmId(0x8004);

/// 最後のエラーを変えない TRUE。
pub(crate) const DONE: Result<Answer, Halt> = Ok(Answer::new(1));
/// 最後のエラーを 0 にする TRUE。
pub(crate) const CLEARED: Result<Answer, Halt> = Ok(Answer::fail(WinError::SUCCESS, 1));

/// 最後のエラーが `error` の FALSE。
pub(crate) const fn told(error: WinError) -> Result<Answer, Halt> {
    Ok(Answer::fail(error, 0))
}

/// 扱わない使い方で止まったか。
pub(crate) const fn stopped(done: &Result<Answer, Halt>) -> bool {
    matches!(done, Err(Halt::Refused(_)))
}

/// 一つのプロセス。
pub(crate) struct Machine {
    pub(crate) heap: SoleHeap,
    pub(crate) state: Crypt,
    pub(crate) word: Word,
}

impl Machine {
    pub(crate) fn new() -> Self {
        Self { heap: SoleHeap::new(), state: Crypt::default(), word: Word::Narrow }
    }

    /// 関数が借りるもの。
    pub(crate) fn crypto(&mut self) -> Crypto<'_> {
        Crypto { guest: self.heap.guest(), state: &mut self.state, word: self.word }
    }

    pub(crate) fn word(&mut self, at: Va) -> u32 {
        let [value] = self.heap.guest().words(at).unwrap();
        value
    }

    pub(crate) fn set(&mut self, at: Va, value: u32) {
        self.heap.guest().write_words(at, &[value]).unwrap();
    }

    pub(crate) fn bytes(&mut self, at: Va, len: usize) -> Vec<u8> {
        self.heap.guest().read_vec(at, len).unwrap()
    }

    /// `bytes` を `at` に置く。その大きさ。
    pub(crate) fn put(&mut self, at: Va, bytes: &[u8]) -> Capacity {
        self.heap.guest().write(at, bytes).unwrap();
        Capacity(u32::try_from(bytes.len()).unwrap())
    }

    /// 受け取ったハンドル。
    pub(crate) fn handle(&mut self) -> Hcrypt {
        Hcrypt(self.word(OUT))
    }

    /// 新しい提供者。
    pub(crate) fn provider(&mut self) -> Hcrypt {
        let args = (out(), NULL, NULL, ProviderType(1), Flags(0xF000_0000));
        assert_eq!(crypt_acquire_context_a(self.crypto(), args), CLEARED);
        self.handle()
    }

    /// `provider` の、`data` を足したハッシュ。
    pub(crate) fn hash(&mut self, provider: Hcrypt, algorithm: AlgorithmId, data: &[u8]) -> Hcrypt {
        assert!(crypt_create_hash(self.crypto(), (provider, algorithm, NONE, PLAIN, out())).is_ok_and(|answer| answer.value == 1));
        let hash = self.handle();
        let size = self.put(DATA, data);
        assert_eq!(crypt_hash_data(self.crypto(), (hash, DATA, size, PLAIN)), DONE);
        hash
    }
}

/// ハンドルの受け取り先。
pub(crate) const fn out() -> WordOut {
    WordOut::narrow(OUT)
}
