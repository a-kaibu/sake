//! `select` の集合の扱い。
//!
//! Windows 実機 (guest/winselect.golden) で測った規則:
//! - 残す集合では同じソケットは一つになり、返る数は残った全ての集合の数の和。一つの集合だけを問う呼び出しは入力の
//!   順を保つ。二つ以上の集合に問うと、Windows の残す順は入力の順と違うことがあり、順の規則は分かっていない。sake は
//!   どの呼び出しでも各集合の入力の順を保つ。
//! - 期限は秒と百万分の一秒の和で、百万以上の百万分の一秒も足す。負の秒はすぐ戻る。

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

/// 三つの集合の中身 (読む・書く・例外) を、初めて現れた順の、ソケットごとの問いにする。
///
/// # 契約
/// - 後: 同じソケットは一つで、問いは現れた集合の全て @test(sake-net-core winsock::select::tests::members_keep_their_first_order)
///
/// 篩型で絞らない: どの中身でも
#[must_use]
pub fn gather(sets: [&[u32]; 3]) -> Vec<(u32, Interest)> {
    let mut members: Vec<(u32, Interest)> = Vec::new();
    for (set, sockets) in SETS.into_iter().zip(sets) {
        for &socket in sockets {
            let at = members.iter().position(|&(other, _)| other == socket).unwrap_or(members.len());
            if at == members.len() {
                members.push((socket, Interest::default()));
            }
            if let Some((_, wanted)) = members.get_mut(at) {
                match set {
                    Set::Read => wanted.read = true,
                    Set::Write => wanted.write = true,
                    Set::Except => wanted.except = true,
                }
            }
        }
    }
    members
}

/// 集合の中身 `set` の、初めて現れた順の、重なりの無い列。
///
/// # 契約
/// - 後: 中の番号は一度ずつで、順は初めて現れた順 @test(sake-net-core winsock::select::tests::distinct_keeps_the_first_of_each)
///
/// 篩型で絞らない: どの中身でも
#[must_use]
pub fn distinct(set: &[u32]) -> Vec<u32> {
    let mut kept = Vec::new();
    for &socket in set {
        if !kept.contains(&socket) {
            kept.push(socket);
        }
    }
    kept
}

/// 今の時刻 `now` (ナノ秒) から `seconds` 秒と `micros` 百万分の一秒後の時刻。負の秒は `now`、負の百万分の一秒は `None`
/// (Windows で測っていない)。
///
/// # 契約
/// - 後: 和の時刻 @test(sake-net-core winsock::select::tests::a_deadline_adds_both_parts)
///
/// 篩型で絞らない: どの値でも
#[must_use]
pub fn deadline(now: u64, (seconds, micros): (i32, i32)) -> Option<u64> {
    let Ok(seconds) = u64::try_from(seconds) else { return Some(now) };
    let micros = u64::try_from(micros).ok()?;
    let span = seconds.saturating_mul(1_000_000).saturating_add(micros).saturating_mul(1000);
    Some(now.saturating_add(span))
}
