//! 暗号のサービス (advapi32 の `CryptAcquireContext`・`CryptCreateHash`・`CryptDeriveKey`・`CryptGenKey` と、その仲間)。
//!
//! 規則は Windows 実機 (guest/crypta.golden・guest/cryptgen.golden・guest/cryptmd5.golden・guest/cryptrc4.golden・guest/cryptrsa.golden・
//! guest/cryptw.golden・guest/cryptaes.golden) で測った。ハンドルの値は Windows では確保したメモリの番地で、開いていない値を渡す使い方 (閉じた後の値も) は
//! Windows の答えが決まらないので止める。
//!
//! 開いているもの ([`state`]) と、渡し方 (このファイル) の上に、関数ごとの処理を並べる: 提供者と乱数 ([`provider`])・ハッシュ
//! ([`hashes`])・共通の鍵を作る ([`derive`]) と使う ([`cipher`]、AES の塊は `blocks`)・鍵の項目 ([`params`])・RSA の鍵の組
//! ([`pairs`])・公開鍵 ([`public`])。

use sake_winapi::word::Word;
use sake_core::end::Broken;
use sake_num::host_len;
use sake_winapi::args::Hcrypt;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use crate::cases::Advapi32Case;
use crate::key::Refused;

mod blocks;
pub mod cipher;
pub mod derive;
mod digest;
pub mod hashes;
pub mod pairs;
pub mod params;
#[cfg(kani)]
mod proofs;
pub mod provider;
pub mod public;
mod state;
#[cfg(test)]
mod testing;

pub use state::Crypt;
use state::Held;

/// TRUE。
const TRUE: u32 = 1;

/// 暗号のサービスの関数が借りるもの。
pub struct Crypto<'a> {
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// 開いているもの。
    pub state: &'a mut Crypt,
    /// 64 ビットのプログラムか。
    pub word: Word,
}

/// 処理が TRUE の前に終わる理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    /// 最後のエラーがこの番号の FALSE。
    Told(WinError),
    /// 止まる。
    Halt(Halt),
}

impl From<Halt> for Stop {
    fn from(halt: Halt) -> Self {
        Self::Halt(halt)
    }
}

/// 処理の終わり方 `done` の、関数の答え。
const fn finish(done: Result<Answer, Stop>) -> Result<Answer, Halt> {
    match done {
        Ok(answer) => Ok(answer),
        Err(Stop::Told(error)) => Ok(Answer::fail(error, 0)),
        Err(Stop::Halt(halt)) => Err(halt),
    }
}

/// 扱わない使い方 `case`。
fn unmeasured(case: Advapi32Case) -> Stop {
    Stop::Halt(Halt::Refused(case.into()))
}

/// 断る理由 `refused` の終わり方。測っていない組は `case` で止まる。
fn refusal(refused: Refused, case: Advapi32Case) -> Stop {
    Stop::Told(match refused {
        Refused::Algorithm => WinError::BAD_ALGID,
        Refused::Flags => WinError::BAD_FLAGS,
        Refused::Type => WinError::BAD_TYPE,
        Refused::Version => WinError::BAD_VER,
        Refused::Data => WinError::BAD_DATA,
        Refused::Length => WinError::BAD_LEN,
        Refused::KeyState => WinError::BAD_KEY_STATE,
        Refused::Range => WinError::INVALID_PARAMETER,
        Refused::Unmeasured => return unmeasured(case),
    })
}

/// 値の受け取り先への答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Room {
    /// 値を書いて TRUE。
    Write,
    /// 受け取り先が NULL: 要る大きさだけを答えて TRUE。
    Ask,
    /// 足りない: 要る大きさを書いて ERROR_MORE_DATA で FALSE。
    Short,
}

/// 受け取り先の持つ大きさと、値の要る大きさ (バイト)。
#[derive(Clone, Copy, Debug)]
struct Sizes {
    /// 持つ大きさ。
    held: u32,
    /// 要る大きさ。
    need: u32,
}

/// 値を受け取り先 `data` へ渡すときの答え。
///
/// # 契約
/// - 後: `data` が NULL なら `Ask`、持つ大きさが要る大きさ以上なら `Write`、他は `Short` @kani(advapi_crypt_param_answers) @test(sake::guests cryptmd5::the_default_host_matches_windows)
const fn room_for(data: Va, Sizes { held, need }: Sizes) -> Room {
    if data.get() == 0 {
        Room::Ask
    } else if held >= need {
        Room::Write
    } else {
        Room::Short
    }
}

/// 大きさの付いた値の受け取り先。
#[derive(Clone, Copy, Debug)]
struct Receiver {
    /// 値の受け取り先 (大きさだけを尋ねるなら NULL)。
    data: Va,
    /// 受け取り先の大きさを持ち、要る大きさを受け取る番地。
    size: Va,
}

/// 値の長さ。
fn length_of(value: &[u8]) -> Result<u32, Stop> {
    u32::try_from(value.len()).map_err(|_| Halt::Broken(Broken::State("暗号の値の長さ")).into())
}

impl Crypto<'_> {
    /// 番地 `at` から `len` バイト。
    fn bytes(&mut self, at: Va, len: u32) -> Result<Vec<u8>, Stop> {
        Ok(self.guest.read_vec(at, host_len(len))?)
    }

    /// 番地 `at` の 32 ビットの値。
    fn word(&mut self, at: Va) -> Result<u32, Stop> {
        let [value] = self.guest.words(at)?;
        Ok(value)
    }

    /// 長さ `need` の値を渡すときの答え。
    fn room(&mut self, Receiver { data, size }: Receiver, need: u32) -> Result<Room, Stop> {
        let held = self.word(size)?;
        Ok(room_for(data, Sizes { held, need }))
    }

    /// 値を書いた後で、要る大きさ `need` を書いて答える。
    fn sized(&mut self, size: Va, need: u32, room: Room) -> Result<Answer, Stop> {
        self.guest.write_words(size, &[need])?;
        match room {
            Room::Write | Room::Ask => Ok(Answer::new(TRUE)),
            Room::Short => Err(Stop::Told(WinError::MORE_DATA)),
        }
    }

    /// できている値 `value` を渡す。
    fn deliver(&mut self, to: Receiver, value: &[u8]) -> Result<Answer, Stop> {
        let need = length_of(value)?;
        let room = self.room(to, need)?;
        if room == Room::Write {
            self.guest.write(to.data, value)?;
        }
        self.sized(to.size, need, room)
    }

    /// 提供者 `provider` にハンドルを作らせる関数の初めの確かめ。
    fn maker(&self, provider: Hcrypt, out: WordOut) -> Result<(), Stop> {
        self.state.keyed_provider(provider)?;
        if out.at().get() == 0 { Err(Stop::Told(WinError::INVALID_PARAMETER)) } else { Ok(()) }
    }

    /// `held` を開いて、新しいハンドルを受け取り先へ書く。
    fn hand_out(&mut self, out: WordOut, held: Held) -> Result<Answer, Stop> {
        let handle = self.state.open(held)?;
        self.guest.write(out.at(), &out.encoded(handle))?;
        Ok(Answer::new(TRUE))
    }

    /// [`Crypto::hand_out`] の、プロセスの最初の一度だけは最後のエラーを 0 にするもの。
    fn hand_out_first(&mut self, out: WordOut, held: Held) -> Result<Answer, Stop> {
        let answer = self.hand_out(out, held)?;
        Ok(if core::mem::replace(&mut self.state.hashed, true) { answer } else { Answer::fail(WinError::SUCCESS, TRUE) })
    }
}
