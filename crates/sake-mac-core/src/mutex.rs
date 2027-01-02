//! `pthread_mutex_t` と `pthread_mutexattr_t` の状態の動き (macOS 26 Intel、kikizake の組 dynamic)。
//!
//! 状態はゲストの欄に置く。mutex は先頭から印・種類・持ち主・重ねた回数の 8 バイトずつ、属性は印と種類。

/// `pthread_mutex_init` の後の印。
const MADE: u64 = 0x4D55_5458;
/// `PTHREAD_MUTEX_INITIALIZER` の印。
const INITIALIZER: u64 = 0x32AA_ABA7;
/// `pthread_mutexattr_init` の後の印。
const ATTRIBUTES: u64 = 0x4D54_5841;
/// mutex の欄のうち使う長さと、属性の欄の長さ。
pub const BYTES: usize = 32;
/// 属性の欄のうち使う長さ。
pub const ATTRIBUTE_BYTES: usize = 16;

/// errno の値。
pub const NOT_OWNER: u8 = 1;
/// 持ち主がもう一度掛けた (EDEADLK)。
pub const DEADLOCK: u8 = 11;
/// 掛かっている (EBUSY)。
pub const BUSY: u8 = 16;
/// 作っていないか、知らない種類 (EINVAL)。
pub const INVALID: u8 = 22;

/// mutex の種類 (`PTHREAD_MUTEX_NORMAL`・`ERRORCHECK`・`RECURSIVE`)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// 持ち主がもう一度掛けると、解けるまで待ち続ける。解除は持ち主を確かめない。
    #[default]
    Normal,
    /// 持ち主がもう一度掛けるのも、持ち主でない解除も誤り。
    ErrorCheck,
    /// 持ち主は重ねて掛けられる。
    Recursive,
}

impl Kind {
    /// `pthread_mutexattr_settype` の値の種類。
    #[must_use]
    pub const fn from_number(number: u64) -> Option<Kind> {
        match number {
            0 => Some(Kind::Normal),
            1 => Some(Kind::ErrorCheck),
            2 => Some(Kind::Recursive),
            _ => None,
        }
    }

    const fn number(self) -> u64 {
        match self {
            Kind::Normal => 0,
            Kind::ErrorCheck => 1,
            Kind::Recursive => 2,
        }
    }
}

/// 作った mutex。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mutex {
    /// 種類。
    pub kind: Kind,
    /// 持ち主の `pthread_t`。掛かっていなければ 0。
    pub owner: u64,
    /// 掛けた回数。
    pub count: u64,
}

/// 掛けられない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// 解けるまで待つ。
    Wait,
    /// 呼んだ側に返す errno。
    Refused(u8),
}

pub(crate) fn word(bytes: &[u8], at: usize) -> Option<u64> {
    bytes.get(at..).and_then(|rest| rest.first_chunk()).map(|word| u64::from_le_bytes(*word))
}

fn put(bytes: &mut [u8], at: usize, value: u64) {
    for (to, from) in bytes.iter_mut().skip(at).zip(value.to_le_bytes()) {
        *to = from;
    }
}

/// 属性の欄の種類。`pthread_mutexattr_init` していなければ `None`。
///
/// # 契約
/// - 後: [`attributes`] の逆 @test(what_is_written_reads_back)
#[must_use]
pub fn kind_of(bytes: &[u8]) -> Option<Kind> {
    (word(bytes, 0)? == ATTRIBUTES).then(|| word(bytes, 8).and_then(Kind::from_number))?
}

/// 種類 `kind` の属性の欄。
///
/// # 契約
/// - 後: [`kind_of`] が `kind` を読む @test(what_is_written_reads_back)
#[must_use]
pub fn attributes(kind: Kind) -> [u8; ATTRIBUTE_BYTES] {
    let mut bytes = [0; ATTRIBUTE_BYTES];
    put(&mut bytes, 0, ATTRIBUTES);
    put(&mut bytes, 8, kind.number());
    bytes
}

impl Mutex {
    /// 欄の mutex。作っていないか壊した欄は `None`。静的な初期値は、掛かっていない普通の mutex。
    ///
    /// # 契約
    /// - 後: [`Mutex::written`] の逆 @test(what_is_written_reads_back)
    #[must_use]
    pub fn read(bytes: &[u8]) -> Option<Mutex> {
        match word(bytes, 0)? {
            INITIALIZER => Some(Mutex::default()),
            MADE => Some(Mutex { kind: Kind::from_number(word(bytes, 8)?)?, owner: word(bytes, 16)?, count: word(bytes, 24)? }),
            _ => None,
        }
    }

    /// この mutex の欄。
    ///
    /// # 契約
    /// - 後: [`Mutex::read`] が同じ値を読む @test(what_is_written_reads_back)
    #[must_use]
    pub fn written(self) -> [u8; BYTES] {
        let mut bytes = [0; BYTES];
        put(&mut bytes, 0, MADE);
        put(&mut bytes, 8, self.kind.number());
        put(&mut bytes, 16, self.owner);
        put(&mut bytes, 24, self.count);
        bytes
    }

    /// スレッド `me` が掛けた後。
    ///
    /// # 契約
    /// - 拒む: 他が持っていれば待ち、持ち主がもう一度なら普通は待ち、誤り調べは EDEADLK @test(one_thread_holds_at_a_time)
    pub fn lock(self, me: u64) -> Result<Mutex, Held> {
        if self.count == 0 {
            Ok(Mutex { owner: me, count: 1, ..self })
        } else if self.owner != me || self.kind == Kind::Normal {
            Err(Held::Wait)
        } else if self.kind == Kind::Recursive {
            Ok(Mutex { count: self.count.saturating_add(1), ..self })
        } else {
            Err(Held::Refused(DEADLOCK))
        }
    }

    /// `pthread_mutex_trylock`。
    ///
    /// # 契約
    /// - 拒む: 待つ所は EBUSY @test(one_thread_holds_at_a_time)
    pub fn try_lock(self, me: u64) -> Result<Mutex, u8> {
        match self.lock(me) {
            Ok(mutex) => Ok(mutex),
            Err(Held::Wait | Held::Refused(_)) => Err(BUSY),
        }
    }

    /// スレッド `me` が解いた後。
    ///
    /// # 契約
    /// - 拒む: 誤り調べと再帰は、持ち主でなければ EPERM。普通の mutex は持ち主を確かめず、誰の呼び出しでも解く
    ///   @test(one_thread_holds_at_a_time)
    pub fn unlock(self, me: u64) -> Result<Mutex, u8> {
        if self.kind == Kind::Normal {
            return Ok(Mutex { owner: 0, count: 0, ..self });
        }
        if self.count == 0 || self.owner != me {
            return Err(NOT_OWNER);
        }
        let count = self.count.saturating_sub(1);
        Ok(Mutex { owner: if count == 0 { 0 } else { me }, count, ..self })
    }
}

#[cfg(test)]
mod tests;
