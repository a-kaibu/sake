//! `select` の集合の扱い。
//!
//! Windows 実機 (guest/winselect.golden、docs/measured/ws2_32.md) で測った規則:
//! - 三つの集合は一つの待ち表にする。欄はソケットと問いで、読む組の後に書く組、例外の組の順に足す。書く組と例外の組を
//!   足すときは、足し始める前の欄へ合わせる相手を探す。探すのは前に合わせた欄の次の二つで、集合の中の位置も前に合わせた
//!   位置の次の二つまでのときに限る。合わせられないソケットは表の後ろに足す。
//! - 残す集合は待ち表の順で、同じソケットは一つになる。返る数は残った全ての集合の数の和。
//! - 期限は秒と百万分の一秒の和で、百万以上の百万分の一秒も足す。負の秒はすぐ戻る。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

#[cfg(test)]
mod tests;

/// 読む・書く・例外の三つの問いか、その答え。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Interest {
    /// 読める。
    #[save(1)]
    pub read: bool,
    /// 書ける。
    #[save(2)]
    pub write: bool,
    /// 例外がある。
    #[save(3)]
    pub except: bool,
}

impl Interest {
    /// 集合 `set` の問いだけ。
    fn only(set: Set) -> Interest {
        let mut made = Interest::default();
        made.add(set);
        made
    }

    /// 集合 `set` の問いを足す。
    const fn add(&mut self, set: Set) {
        match set {
            Set::Read => self.read = true,
            Set::Write => self.write = true,
            Set::Except => self.except = true,
        }
    }

    /// 三つの集合のうち `set` 番目 (0 が読む、1 が書く、2 が例外) の答え。
    #[must_use]
    pub const fn of(self, set: Set) -> bool {
        match set {
            Set::Read => self.read,
            Set::Write => self.write,
            Set::Except => self.except,
        }
    }

    /// 問い `self` のうち、答え `ready` が真のもの。
    #[must_use]
    pub const fn met(self, ready: Interest) -> Interest {
        Interest { read: self.read && ready.read, write: self.write && ready.write, except: self.except && ready.except }
    }
}

/// 三つの集合の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    /// readfds。
    Read,
    /// writefds。
    Write,
    /// exceptfds。
    Except,
}

/// 三つの集合。
pub const SETS: [Set; 3] = [Set::Read, Set::Write, Set::Except];

/// 呼び出しの三つの集合の中身 (番号の列)。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Listed {
    /// readfds。
    #[save(1)]
    pub read: Vec<u32>,
    /// writefds。
    #[save(2)]
    pub write: Vec<u32>,
    /// exceptfds。
    #[save(3)]
    pub except: Vec<u32>,
}

impl Listed {
    /// 集合 `set` の中身。
    #[must_use]
    pub fn of(&self, set: Set) -> &[u32] {
        match set {
            Set::Read => &self.read,
            Set::Write => &self.write,
            Set::Except => &self.except,
        }
    }

    /// 読む・書く・例外の順に見たソケットごとの問い。
    ///
    /// # 契約
    /// - 後: 同じソケットは一つで、問いは現れた集合の全て @test(sake-net-core winsock::select::tests::members_keep_their_first_order)
    ///
    /// 篩型で絞らない: どの中身でも
    #[must_use]
    pub fn members(&self) -> Vec<(u32, Interest)> {
        let mut members: Vec<(u32, Interest)> = Vec::new();
        for set in SETS {
            for &socket in self.of(set) {
                let at = members.iter().position(|&(other, _)| other == socket).absent(Absent::NotFound, members.len());
                if at == members.len() {
                    members.push((socket, Interest::default()));
                }
                if let Some((_, wanted)) = members.get_mut(at) {
                    wanted.add(set);
                }
            }
        }
        members
    }

    /// Windows の待ち表。欄の順が、残す集合の順になる。
    ///
    /// # 契約
    /// - 後: どの集合の中身も、その問いを持つ欄にある @test(sake-net-core winsock::select::tests::the_table_holds_every_member)
    ///
    /// 篩型で絞らない: どの中身でも
    #[must_use]
    pub fn table(&self) -> Vec<(u32, Interest)> {
        let mut table: Vec<(u32, Interest)> = Vec::new();
        for set in SETS {
            added(&mut table, self.of(set), set);
        }
        table
    }

    /// ソケットごとの答え `met` が真のものだけを待ち表の順に残した集合と、残った数の和。
    ///
    /// # 契約
    /// - 後: 残るのは答えが真のソケットの一つずつ @test(sake-net-core winsock::select::tests::chosen_keeps_what_was_met)
    /// - 後: Windows で測った順 @test(sake-net-core winsock::select::tests::chosen_follows_the_measured_order)
    ///
    /// 篩型で絞らない: どの答えでも
    #[must_use]
    pub fn chosen(&self, met: &[(u32, Interest)]) -> (Listed, u32) {
        let table = self.table();
        let mut total = 0u32;
        let mut kept = |set: Set| {
            let mut kept = Vec::new();
            for &(socket, wanted) in &table {
                if wanted.of(set) && !kept.contains(&socket) && met.iter().any(|&(other, answer)| other == socket && answer.of(set)) {
                    kept.push(socket);
                    total = total.saturating_add(1);
                }
            }
            kept
        };
        let chosen = Listed { read: kept(Set::Read), write: kept(Set::Write), except: kept(Set::Except) };
        (chosen, total)
    }
}

/// 待ち表 `table` に集合 `set` の中身 `sockets` を足す。
fn added(table: &mut Vec<(u32, Interest)>, sockets: &[u32], set: Set) {
    let before = table.len();
    // 前に合わせた欄と、集合の中の位置の、それぞれ次。
    let (mut entry, mut place) = (0usize, 0usize);
    for (at, &socket) in sockets.iter().enumerate() {
        let near = at <= place.saturating_add(1);
        let found = (entry..before).take(2).find(|&row| near && table.get(row).is_some_and(|&(other, _)| other == socket));
        let Some(row) = found else {
            table.push((socket, Interest::only(set)));
            continue;
        };
        if let Some((_, wanted)) = table.get_mut(row) {
            wanted.add(set);
        }
        (entry, place) = (row.saturating_add(1), at.saturating_add(1));
    }
}

/// `select` の期限の引数 (timeval)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Timeval {
    /// 秒。
    pub seconds: i32,
    /// 百万分の一秒。
    pub micros: i32,
}

/// 今の時刻 `now` (ナノ秒) から `time` 後の時刻。負の秒は `now`、負の百万分の一秒は `None` (Windows で測っていない)。
///
/// # 契約
/// - 後: 和の時刻 @test(sake-net-core winsock::select::tests::a_deadline_adds_both_parts)
///
/// 篩型で絞らない: どの値でも
#[must_use]
pub fn deadline(now: u64, time: Timeval) -> Option<u64> {
    let Ok(seconds) = u64::try_from(time.seconds) else { return Some(now) };
    let micros = u64::try_from(time.micros).ok()?;
    let span = seconds.saturating_mul(1_000_000).saturating_add(micros).saturating_mul(1000);
    Some(now.saturating_add(span))
}
