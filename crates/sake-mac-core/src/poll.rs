//! `poll` と `select` の計算: 記述子の様子から起きたことを決め、引数の形を読み、次の待ち方を決める。待つことはしない。

/// `POLLIN`・`POLLPRI`・`POLLRDNORM`・`POLLRDBAND`。
pub const READABLE: u16 = 0x0001 | 0x0040 | 0x0080;
/// `POLLOUT` (`POLLWRNORM`)・`POLLWRBAND`。
const WRITABLE: u16 = 0x0004 | 0x0100;
/// `POLLHUP`。頼まなくても知らせる。
const HUNG_UP: u16 = 0x0010;
/// `POLLNVAL`。開いていない記述子。
pub const INVALID: u16 = 0x0020;
/// `fd_set` の一語のビット数。
const WORD: u32 = 32;
/// `select` の記述子の数の上限 (`FD_SETSIZE`)。
pub const SET_SIZE: u32 = 1024;

/// 記述子の、今の様子。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// 待たずに読める。
    pub readable: bool,
    /// 待たずに書ける。
    pub writable: bool,
    /// 受ける向きがもう進まない。
    pub read_ended: bool,
    /// 送る向きがもう進まない。
    pub write_ended: bool,
}

/// `events` を頼んだ pollfd の `revents`。XNU の `poll` は頼まれた向きだけを見て (`POLLHUP` は受ける向きを頼む)、
/// 見た向きが終わっていれば `POLLHUP` を知らせ、`POLLOUT` は知らせない。
///
/// # 契約
/// - 後: 頼んだ読み書きのうち今できるものと、見た向きが終わっていれば `POLLHUP` @test(events_follow_the_state)
#[must_use]
#[flux_rs::spec(fn(u16, State) -> u16)]
pub const fn returned(events: u16, state: State) -> u16 {
    let reads = events & (READABLE | HUNG_UP) != 0;
    let writes = events & WRITABLE != 0;
    let hung = reads && state.read_ended || writes && state.write_ended;
    let read = if reads && state.readable { events & READABLE } else { 0 };
    let write = if state.writable && !hung { events & WRITABLE } else { 0 };
    read | write | if hung { HUNG_UP } else { 0 }
}

/// `count` 個の記述子を表す `fd_set` の、語の数。上限を超えれば `None`。
///
/// # 契約
/// - 後: `count` 個のビットが入る最小の語の数 @test(sets_hold_their_descriptors)
#[must_use]
#[flux_rs::spec(fn(u32) -> Option<u32>)]
pub const fn words(count: u32) -> Option<u32> {
    if count > SET_SIZE { None } else { Some(count.div_ceil(WORD)) }
}

/// `words` の中の、`count` より小さい番号で立っているビットの番号。小さい順。
///
/// # 契約
/// - 後: 立っているビットの番号で、`count` 未満 @test(sets_hold_their_descriptors)
#[must_use]
pub fn members(words: &[u32], count: u32) -> Vec<u32> {
    let mut found = Vec::new();
    for (at, word) in (0_u32..).step_by(32).zip(words) {
        for bit in 0..WORD {
            let number = at.saturating_add(bit);
            if number < count && word.checked_shr(bit).is_some_and(|rest| rest & 1 != 0) {
                found.push(number);
            }
        }
    }
    found
}

/// `numbers` のビットを立てた、`length` 語の `fd_set`。
///
/// # 契約
/// - 後: [`members`] の逆 @test(sets_hold_their_descriptors)
#[must_use]
pub fn set(numbers: &[u32], length: usize) -> Vec<u32> {
    let mut words = vec![0_u32; length];
    for number in numbers {
        let at = usize::try_from(number / WORD).ok().and_then(|at| words.get_mut(at));
        if let Some(word) = at {
            *word |= 1_u32.wrapping_shl(number % WORD);
        }
    }
    words
}

/// 一秒のナノ秒。
const SECOND: u64 = 1_000_000_000;

/// -1 より小さい `poll` の時間。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BadTimeout;

/// `poll` の時間 (ミリ秒) をナノ秒にする。-1 は限りなし (`None`)。それより小さい値は `BadTimeout`。
///
/// # 契約
/// - 後: 0 以上はミリ秒の百万倍 @test(times_become_nanoseconds)
pub fn milliseconds(timeout: i32) -> Result<Option<u64>, BadTimeout> {
    match u64::try_from(timeout) {
        Ok(millis) => Ok(Some(millis.saturating_mul(1_000_000))),
        Err(_) if timeout == -1 => Ok(None),
        Err(_) => Err(BadTimeout),
    }
}

/// `struct timeval` (秒の 8 バイトと、マイクロ秒の 4 バイトと詰め物) のナノ秒。秒が負か、マイクロ秒が一秒の中に無ければ `None`。
///
/// # 契約
/// - 後: 秒とマイクロ秒の和。数え切れない長さは最大の値 @test(times_become_nanoseconds)
#[must_use]
pub fn timeval(bytes: [u8; 16]) -> Option<u64> {
    let (seconds, micros) = crate::time::read_timeval(bytes);
    let seconds = u64::try_from(seconds).ok()?;
    let micros = u64::try_from(micros).ok()?;
    (micros < 1_000_000).then(|| seconds.saturating_mul(SECOND).saturating_add(micros.saturating_mul(1_000)))
}

/// 何も起きていない呼び出しの、待ち方を決める材料。
#[derive(Clone, Copy, Debug)]
pub struct Idle {
    /// 今の単調時刻 (ナノ秒)。
    pub now: u64,
    /// 前の実行で決めた期限。
    pub until: Option<u64>,
    /// 呼び出しの待つ時間 (ナノ秒)。無ければ限りなし。
    pub limit: Option<u64>,
    /// 標準入力が読めるのを待っている。
    pub input: bool,
    /// 機械の外の相手が起こせる記述子を待っている。
    pub outside: bool,
}

/// 次にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// 時間が過ぎたので、何も起きなかったと答える。
    Over,
    /// 呼び出す側に返して、同じ呼び出しをやり直す。期限を持ち越す。
    Again(Option<u64>),
    /// 標準入力を、長くてもこの時間 (ナノ秒、無ければ限りなし) 待って調べ直す。
    Input(Option<u64>),
    /// この時刻まで眠る。起こせる者はいないので、眠った後は何も起きなかったと答える。
    Sleep(u64),
    /// 起こせる者のいない限りない待ち。
    Endless,
}

/// 何も起きていないときに次にすること。
///
/// # 契約
/// - 後: 期限が過ぎていれば `Over`、外の相手を待てば `Again`、標準入力を待てば `Input`、どちらでもなければ `Sleep` か `Endless`
///   @test(idle_calls_wait_until_their_deadline)
#[must_use]
pub const fn next(idle: Idle) -> Next {
    let Idle { now, until, limit, input, outside } = idle;
    let until = match (until, limit) {
        (Some(until), _) => Some(until),
        (None, Some(limit)) => Some(now.saturating_add(limit)),
        (None, None) => None,
    };
    let left = match until {
        Some(until) if now >= until => return Next::Over,
        Some(until) => Some(until.saturating_sub(now)),
        None => None,
    };
    match (outside, input, until) {
        (true, _, _) => Next::Again(until),
        (false, true, _) => Next::Input(left),
        (false, false, Some(until)) => Next::Sleep(until),
        (false, false, None) => Next::Endless,
    }
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
