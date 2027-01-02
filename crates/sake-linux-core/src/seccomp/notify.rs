//! SECCOMP_RET_USER_NOTIF の知らせの列 (Linux の `kernel/seccomp.c` の `struct notification`)。
//!
//! 呼び出しを断られたスレッドは知らせを一つ置いて答えを待ち、見張る側は記述子の ioctl で受け取って答える。

use super::data::Data;
use crate::errno::Errno;

/// `struct seccomp_notif` のバイト数。
pub const NOTICE_BYTES: usize = 80;
/// `struct seccomp_notif_resp` のバイト数。
pub const REPLY_BYTES: usize = 24;
/// 答えの旗: 呼び出しをそのまま行う。
const CONTINUE: u32 = 1;
/// `SECCOMP_USER_NOTIF_FD_SYNC_WAKE_UP`。
const SYNC_WAKE_UP: u64 = 1;

/// 答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    /// 呼び出しを行わず、この値を戻す。
    Returns(u64),
    /// 呼び出しを行う。
    Continues,
}

impl Reply {
    /// `struct seccomp_notif_resp` の語を読み、知らせの番号と答えにする。
    ///
    /// # 契約
    /// - 拒む: 知らない旗か、CONTINUE と値を同時に持てば EINVAL
    /// - 後: `error` が 0 でなければその値、0 なら `val` @test(sake-linux-core seccomp::notify::tests::replies_are_parsed)
    pub fn parsed(bytes: [u8; REPLY_BYTES]) -> Result<(u64, Reply), Errno> {
        let ([id, value, rest], []) = bytes.as_chunks::<8>() else { return Err(Errno::Invalid) };
        let ([error, flags], []) = rest.as_chunks::<4>() else { return Err(Errno::Invalid) };
        let (id, value) = (u64::from_le_bytes(*id), u64::from_le_bytes(*value));
        let (error, flags) = (i32::from_le_bytes(*error), u32::from_le_bytes(*flags));
        if flags & !CONTINUE != 0 || (flags == CONTINUE && (error != 0 || value != 0)) {
            return Err(Errno::Invalid);
        }
        if flags == CONTINUE {
            return Ok((id, Reply::Continues));
        }
        Ok((id, Reply::Returns(if error == 0 { value } else { i64::from(error).cast_unsigned() })))
    }
}

/// 知らせの進み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// まだ受け取られていない。
    Waiting,
    /// 受け取られて、答えを待つ。
    Sent,
    /// 答えた。
    Answered(Reply),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Notice {
    id: u64,
    thread: u32,
    data: Data,
    state: State,
}

/// 一つの記述子の知らせの列。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Queue {
    /// 置いた順。
    notices: Vec<Notice>,
    /// 次の知らせの番号。
    next: u64,
    /// 受け取りを起こせる数 (Linux の `requests`)。受け取る前に取り下げた知らせの分は残る。
    wakeups: u64,
    /// `SECCOMP_IOCTL_NOTIF_SET_FLAGS` の旗。
    flags: u64,
    /// 受け取った後は、終わらせるシグナルだけが待ちを中断する (`SECCOMP_FILTER_FLAG_WAIT_KILLABLE_RECV`)。
    killable: bool,
    /// 濾過を持つスレッドが残っていない。
    orphaned: bool,
}

/// 受け取りの結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Received {
    /// 知らせがまだ無いので待つ。
    Waits,
    /// 受け取った。
    Notice {
        /// 知らせの番号。
        id: u64,
        /// 呼んだスレッド。
        thread: u32,
        /// 呼び出し。
        data: Data,
    },
}

impl Queue {
    /// 番号を `first` から振る、空の列。
    #[must_use]
    pub const fn new(first: u64, killable: bool) -> Queue {
        Queue { notices: Vec::new(), next: first, wakeups: 0, flags: 0, killable, orphaned: false }
    }

    /// `thread` の呼び出し `data` の知らせを置き、番号を返す。
    ///
    /// # 契約
    /// - 後: 受け取りを一つ起こせて、番号は重ならない @test(sake-linux-core seccomp::notify::tests::notices_move_through_their_states)
    pub fn post(&mut self, thread: u32, data: Data) -> u64 {
        let id = self.next;
        self.next = self.next.wrapping_add(1);
        self.wakeups = self.wakeups.saturating_add(1);
        self.notices.push(Notice { id, thread, data, state: State::Waiting });
        id
    }

    /// 濾過を持つスレッドが居なくなった。
    ///
    /// # 契約
    /// - 後: 受け取りは待たず、[`Queue::hung`] は真 @test(sake-linux-core seccomp::notify::tests::notices_move_through_their_states)
    pub const fn orphan(&mut self) {
        self.orphaned = true;
    }

    /// 濾過を持つスレッドが居ないか (`EPOLLHUP`)。
    ///
    /// # 契約
    /// - 後: [`Queue::orphan`] の後は真 @test(sake-linux-core seccomp::notify::tests::notices_move_through_their_states)
    #[must_use]
    pub const fn hung(&self) -> bool {
        self.orphaned
    }

    /// `SECCOMP_IOCTL_NOTIF_RECV`。
    ///
    /// # 契約
    /// - 拒む: 起こされたのに知らせが無ければ ENOENT
    /// - 後: 一番古い受け取られていない知らせを受け取り済みにする。起こすものが無く、濾過を持つスレッドがあれば待つ
    ///   @test(sake-linux-core seccomp::notify::tests::notices_move_through_their_states)
    pub fn receive(&mut self) -> Result<Received, Errno> {
        match self.wakeups.checked_sub(1) {
            Some(left) => self.wakeups = left,
            None if !self.orphaned => return Ok(Received::Waits),
            None => {}
        }
        let notice = self.notices.iter_mut().find(|notice| notice.state == State::Waiting).ok_or(Errno::NoEntry)?;
        notice.state = State::Sent;
        Ok(Received::Notice { id: notice.id, thread: notice.thread, data: notice.data })
    }

    /// 受け取った知らせを書けなかったので、受け取られていない状態に戻す。
    ///
    /// # 契約
    /// - 後: 次の受け取りがもう一度受け取る @test(sake-linux-core seccomp::notify::tests::notices_move_through_their_states)
    pub fn put_back(&mut self, id: u64) {
        if let Some(notice) = self.notices.iter_mut().find(|notice| notice.id == id) {
            notice.state = State::Waiting;
            self.wakeups = self.wakeups.saturating_add(1);
        }
    }

    /// `SECCOMP_IOCTL_NOTIF_SEND`。
    ///
    /// # 契約
    /// - 拒む: 知らせが無ければ ENOENT、受け取り済みで未回答でなければ EINPROGRESS
    /// - 後: 答えた知らせになる @test(sake-linux-core seccomp::notify::tests::notices_move_through_their_states)
    pub fn answer(&mut self, id: u64, reply: Reply) -> Result<(), Errno> {
        let notice = self.notices.iter_mut().find(|notice| notice.id == id).ok_or(Errno::NoEntry)?;
        if notice.state != State::Sent {
            return Err(Errno::InProgress);
        }
        notice.state = State::Answered(reply);
        Ok(())
    }

    /// 知らせ `id` を受け取って、まだ答えていないか (`SECCOMP_IOCTL_NOTIF_ID_VALID` と ADDFD)。
    ///
    /// # 契約
    /// - 拒む: 知らせが無ければ ENOENT、受け取り済みで未回答でなければ EINPROGRESS
    /// - 後: 呼んだスレッド @test(sake-linux-core seccomp::notify::tests::notices_move_through_their_states)
    pub fn sent(&self, id: u64) -> Result<u32, Errno> {
        let notice = self.notices.iter().find(|notice| notice.id == id).ok_or(Errno::NoEntry)?;
        if notice.state != State::Sent {
            return Err(Errno::InProgress);
        }
        Ok(notice.thread)
    }

    /// 知らせ `id` の答え。まだ無ければ無し。
    ///
    /// # 契約
    /// - 後: [`Queue::answer`] の答え @test(sake-linux-core seccomp::notify::tests::notices_move_through_their_states)
    #[must_use]
    pub fn answered(&self, id: u64) -> Option<Reply> {
        self.notices.iter().find(|notice| notice.id == id).and_then(|notice| match notice.state {
            State::Answered(reply) => Some(reply),
            State::Waiting | State::Sent => None,
        })
    }

    /// 呼んだスレッドがもう待っていない知らせを取り除く。`waiting` は、スレッドと知らせの番号が今も待っているか。
    ///
    /// # 契約
    /// - 後: 待っている知らせだけが残る @test(sake-linux-core seccomp::notify::tests::notices_move_through_their_states)
    pub fn retain(&mut self, waiting: impl Fn(u32, u64) -> bool) {
        self.notices.retain(|notice| waiting(notice.thread, notice.id));
    }

    /// 待ちをやめた知らせを取り除く。
    ///
    /// # 契約
    /// - 後: 知らせは無くなり、起こせる数は変わらない @test(sake-linux-core seccomp::notify::tests::notices_move_through_their_states)
    pub fn withdraw(&mut self, id: u64) {
        self.notices.retain(|notice| notice.id != id);
    }

    /// 知らせ `id` の待ちを、終わらせるシグナルだけが中断するか。
    ///
    /// # 契約
    /// - 後: 受け取った知らせで、`WAIT_KILLABLE_RECV` の列だけ @test(sake-linux-core seccomp::notify::tests::received_notices_may_wait_killably)
    #[must_use]
    pub fn waits_killably(&self, id: u64) -> bool {
        self.killable && self.notices.iter().any(|notice| notice.id == id && notice.state != State::Waiting)
    }

    /// `SECCOMP_IOCTL_NOTIF_SET_FLAGS`。
    ///
    /// # 契約
    /// - 拒む: 知らない旗は EINVAL
    /// - 後: 旗を覚える @test(sake-linux-core seccomp::notify::tests::received_notices_may_wait_killably)
    pub const fn set_flags(&mut self, flags: u64) -> Result<(), Errno> {
        if flags & !SYNC_WAKE_UP != 0 {
            return Err(Errno::Invalid);
        }
        self.flags = flags;
        Ok(())
    }

    /// poll の、読める (受け取られていない知らせがある) と書ける (答えを待つ知らせがある)。
    ///
    /// # 契約
    /// - 後: それぞれの状態の知らせがあるとき @test(sake-linux-core seccomp::notify::tests::notices_move_through_their_states)
    #[must_use]
    pub fn ready(&self) -> (bool, bool) {
        (self.notices.iter().any(|notice| notice.state == State::Waiting), self.notices.iter().any(|notice| notice.state == State::Sent))
    }
}

#[cfg(test)]
mod tests;
