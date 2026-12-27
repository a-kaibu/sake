//! CredReadDomainCredentials の、問いに合う資格情報の選び方。

use sake_num::{Absent, OrAbsent};

use super::names::{cut, fold, without_dot};
use super::{CACHE_TARGET, Found, Kind, Refusal, Store, Stored, WILDCARD_MATCH};

/// domain の名前の問い。大文字にした、問いの名前とその最初の `.` の前。
#[derive(Clone, Copy)]
struct Question<'a> {
    /// 問いの名前。
    asked: &'a [u16],
    /// 最初の `.` の前。
    first: &'a [u16],
}

impl Question<'_> {
    /// 置き場の名前 `name` の合い方。大きいほど先に選ぶ。合わなければ `None`。
    ///
    /// # 契約
    /// - 後: 同じ名前は 3、最初の `.` の前は 2、末尾の合う `*.` の形は 1 (長いほど大きい)、`*Session` は 0 @test(domain_reads_prefer_the_closest_name)
    fn rank(self, name: &[u16]) -> Option<(u8, usize)> {
        if name == self.asked {
            return Some((3, 0));
        }
        if name == self.first {
            return Some((2, 0));
        }
        if let Some(suffix) = name.strip_prefix(&[u16::from(b'*')])
            && suffix.first() == Some(&u16::from(b'.'))
            && self.asked.ends_with(suffix)
        {
            return Some((1, suffix.len()));
        }
        (name == "*SESSION".encode_utf16().collect::<Vec<u16>>()).then_some((0, 0))
    }
}

impl Store {
    /// CredReadDomainCredentials。`target` は TARGET_INFORMATION の TargetName。
    ///
    /// domain のパスワードと証明書のそれぞれで、名前が同じもの、最初の `.` の前が同じもの、末尾の合う `*.` の形 (長いものが先)、
    /// `*Session` の順に一つを選び、新しく書いた順に並べる。
    ///
    /// # 契約
    /// - 拒む: 受けない旗と名前の無い問いは `Parameter`、一つも無ければ `NotFound` @test(domain_reads_prefer_the_closest_name)
    pub fn domain(&self, target: Option<&[u16]>, flags: u32) -> Result<Vec<Found<'_>>, Refusal> {
        if flags & !CACHE_TARGET != 0 {
            return Err(Refusal::Parameter);
        }
        let asked = match target {
            Some(target) if !target.is_empty() => fold(without_dot(target)),
            Some(_) | None => return Err(Refusal::Parameter),
        };
        let dot = u16::from(b'.');
        let star_dot = [u16::from(b'*'), dot];
        if asked.first() == Some(&dot) || asked.starts_with(&star_dot) {
            return Err(Refusal::Parameter);
        }
        let first = cut(&asked, dot).map(|(head, _)| head).absent(Absent::NotFound, asked.as_slice());
        let question = Question { asked: &asked, first };
        let mut chosen: Vec<(usize, u8, &Stored)> = Vec::new();
        for kind in [Kind::DomainPassword, Kind::DomainCertificate] {
            let mut best: Option<((u8, usize), usize, &Stored)> = None;
            for (index, entry) in self.entries.iter().enumerate() {
                let key = entry.key();
                if entry.kind != kind || !key.is_default(kind) {
                    continue;
                }
                if let Some(rank) = question.rank(&fold(&key.name))
                    && best.is_none_or(|(held, ..)| rank > held)
                {
                    best = Some((rank, index, entry));
                }
            }
            if let Some(((class, _), index, entry)) = best {
                chosen.push((index, class, entry));
            }
        }
        chosen.sort_by_key(|&(index, _, _)| core::cmp::Reverse(index));
        if chosen.is_empty() {
            return Err(Refusal::NotFound);
        }
        let mut found = Vec::new();
        for (_, class, stored) in chosen {
            found.push(Found { stored, target: stored.target.clone(), flags: if class <= 1 { WILDCARD_MATCH } else { 0 } });
        }
        Ok(found)
    }
}
