//! `pthread_rwlock_t` の状態の動き (macOS 26 Intel、kikizake の mac/objc/condition.m)。
//!
//! 状態はゲストの欄に置く。先頭から印・読む数・書く持ち主・待っている書き手の 8 バイトずつ。書き手が待つ間は、新しい読み手も待つ。

use crate::mutex::word;

/// `pthread_rwlock_init` の後の印。
const MADE: u64 = 0x5257_4C4B;
/// `PTHREAD_RWLOCK_INITIALIZER` の印。
const INITIALIZER: u64 = 0x2DA8_B3B4;
/// 欄のうち使う長さ。
pub const BYTES: usize = 32;

/// 作った rwlock。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rwlock {
    /// 読んでいる数。
    pub readers: u64,
    /// 書く持ち主の `pthread_t`。無ければ 0。
    pub writer: u64,
    /// 待っている書き手の一つの `pthread_t`。無ければ 0。
    pub waiting: u64,
}

/// 掛けようとした答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    /// 掛けた。
    Held(Rwlock),
    /// 解けるまで待つ。欄は書き直す。
    Wait(Rwlock),
    /// 書く持ち主がもう一度掛ける (macOS の答えを確かめていない)。
    Again,
}

impl Rwlock {
    /// 欄の rwlock。作っていないか壊した欄は `None`。静的な初期値は、掛かっていないもの。
    ///
    /// # 契約
    /// - 後: [`Rwlock::written`] の逆 @test(what_is_written_reads_back)
    #[must_use]
    pub fn read(bytes: &[u8]) -> Option<Rwlock> {
        match word(bytes, 0)? {
            INITIALIZER => Some(Rwlock::default()),
            MADE => Some(Rwlock { readers: word(bytes, 8)?, writer: word(bytes, 16)?, waiting: word(bytes, 24)? }),
            _ => None,
        }
    }

    /// 欄に書くバイト。
    ///
    /// # 契約
    /// - 後: [`Rwlock::read`] が読む @test(what_is_written_reads_back)
    #[must_use]
    pub fn written(self) -> [u8; BYTES] {
        let mut bytes = [0; BYTES];
        let words = [MADE, self.readers, self.writer, self.waiting];
        for (to, from) in bytes.iter_mut().zip(words.into_iter().flat_map(u64::to_le_bytes)) {
            *to = from;
        }
        bytes
    }

    /// 誰も掛けていないか (`pthread_rwlock_destroy` できる)。
    #[must_use]
    pub const fn free(self) -> bool {
        self.readers == 0 && self.writer == 0
    }

    /// `me` が読むために掛ける。
    ///
    /// # 契約
    /// - 後: 書き手がいるか待っていれば掛けない @test(locks_exclude_each_other)
    #[must_use]
    pub const fn read_by(self, me: u64) -> Taken {
        if self.writer == me {
            Taken::Again
        } else if self.writer != 0 || self.waiting != 0 {
            Taken::Wait(self)
        } else {
            Taken::Held(Rwlock { readers: self.readers.saturating_add(1), ..self })
        }
    }

    /// `me` が書くために掛ける。
    ///
    /// # 契約
    /// - 後: 掛けられるのは誰も掛けていないときだけ @test(locks_exclude_each_other)
    #[must_use]
    pub const fn write_by(self, me: u64) -> Taken {
        if self.writer == me {
            Taken::Again
        } else if self.free() {
            Taken::Held(Rwlock { writer: me, waiting: 0, ..self })
        } else {
            Taken::Wait(Rwlock { waiting: me, ..self })
        }
    }

    /// `me` が解く。掛けていない形は `None`。
    ///
    /// # 契約
    /// - 後: 書き手は自分の分を、読み手は一つ分を解く @test(locks_exclude_each_other)
    #[must_use]
    pub const fn released(self, me: u64) -> Option<Rwlock> {
        if self.writer == me {
            Some(Rwlock { writer: 0, ..self })
        } else if self.writer == 0 && self.readers > 0 {
            Some(Rwlock { readers: self.readers.saturating_sub(1), ..self })
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests;
