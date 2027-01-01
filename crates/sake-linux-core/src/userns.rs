//! 利用者の名前空間の番号の対応と、`uid_map`・`gid_map`・`setgroups` を書くときの判断
//! (Linux の `kernel/user_namespace.c`)。
//!
//! 始めの名前空間の特権の利用者は名前空間を作らないので、対応を書けるのは自分の番号一つだけを対応させる者
//! か、親の名前空間の権限を持つ者で、親の対応に一つしか番号が無いので、どの名前空間も利用者とグループを一つ
//! ずつしか対応させない ([`Mapping`])。

use sake_num::{Absent, OrAbsent as _};

use crate::errno::Errno;

pub mod parse;
pub mod places;
pub mod table;

/// 対応の無い番号を見せる値 (`/proc/sys/kernel/overflowuid`・`overflowgid`)。
pub const OVERFLOW: u32 = 65534;

/// 始めの名前空間の番号。ファイルの持ち主もプロセスの番号もこれで持ち、ゲストへは [`Ids`] で言い換える。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Global(u32);

impl Global {
    /// 始めの名前空間の番号 `number`。
    #[must_use]
    pub const fn new(number: u32) -> Global {
        Global(number)
    }

    /// 始めの名前空間の番号。ゲストへ出す値は [`Ids::seen`] を使う。
    #[must_use]
    pub const fn number(self) -> u32 {
        self.0
    }
}

/// 名前空間の中の番号一つと、それが指す始めの名前空間の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mapping {
    /// 名前空間の中の番号。
    pub inside: u32,
    /// 始めの名前空間の番号。
    pub outside: Global,
}

/// ある名前空間から見た番号の対応。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ids {
    /// 始めの名前空間。番号はそのまま。
    Initial,
    /// 作った名前空間。対応を書くまではどの番号も無い。
    Mapped(Option<Mapping>),
}

impl Ids {
    /// 始めの番号 `global` が、この名前空間で持つ番号。無ければ `None`。
    #[must_use]
    pub const fn inside(self, global: Global) -> Option<u32> {
        match self {
            Ids::Initial => Some(global.0),
            Ids::Mapped(Some(mapping)) if mapping.outside.0 == global.0 => Some(mapping.inside),
            Ids::Mapped(_) => None,
        }
    }

    /// ゲストへ見せる番号。対応が無ければ [`OVERFLOW`]。
    #[must_use]
    pub fn seen(self, global: Global) -> u32 {
        self.inside(global).absent(Absent::NotFound, OVERFLOW)
    }

    /// ゲストの渡した番号 `number` の指す始めの番号。無ければ `None`。-1 はどこにも無い。
    #[must_use]
    pub const fn global(self, number: u32) -> Option<Global> {
        if number == u32::MAX {
            return None;
        }
        let Ids::Mapped(mapping) = self else {
            return Some(Global(number));
        };
        match mapping {
            Some(mapping) if mapping.inside == number => Some(mapping.outside),
            _ => None,
        }
    }
}

/// あるプロセスから見た、利用者とグループの番号の対応。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    /// 利用者。
    pub users: Ids,
    /// グループ。
    pub groups: Ids,
}

impl View {
    /// 始めの名前空間。
    pub const INITIAL: View = View { users: Ids::Initial, groups: Ids::Initial };
}

/// `uid_map` か `gid_map` を書く者。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Writer {
    /// 対応を書く名前空間の権限 (`CAP_SYS_ADMIN`) があるか。
    pub administers: bool,
    /// 対応を書く名前空間か、その親に居るか。
    pub near: bool,
    /// 親の名前空間の `CAP_SETUID`・`CAP_SETGID` があるか。
    pub over_parent: bool,
    /// 実効の番号 (書くものが利用者なら利用者、グループならグループ)。
    pub own: Global,
    /// 実効の利用者。
    pub user: Global,
}

/// 対応を書く相手の名前空間。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    /// まだ対応を書いていないか。
    pub unwritten: bool,
    /// 作った利用者。
    pub owner: Global,
    /// 親の名前空間の対応。
    pub parent: Ids,
    /// グループの対応を書くとき、`setgroups` を許しているか。利用者の対応なら `false`。
    pub setgroups_open: bool,
    /// 作った者が親の名前空間の `CAP_SETFCAP` を持っていたか。
    pub creator_capable: bool,
}

/// `text` を対応の表として書く。
///
/// # 契約
/// - 拒む: 書いてあるか、書く者に権限が無ければ EPERM、形が違えば EINVAL
/// - 後: 対応の指す始めの番号は、親の名前空間の対応にある @test(sake-linux-core userns::tests::an_accepted_map_points_into_the_parent)
pub fn map(text: &[u8], writer: Writer, target: Target) -> Result<Mapping, Errno> {
    if !target.unwritten || !writer.administers {
        return Err(Errno::NotPermitted);
    }
    let extents = parse::extents(text)?;
    let [extent] = extents.as_slice() else { return Err(Errno::NotPermitted) };
    // (親の特権の利用者を写すのは、権限を持つ者が作った名前空間だけ)
    if !writer.near || extent.count != 1 || extent.lower == 0 && matches!(target.parent, Ids::Mapped(_)) && !target.creator_capable {
        return Err(Errno::NotPermitted);
    }
    let Some(outside) = target.parent.global(extent.lower) else { return Err(Errno::NotPermitted) };
    let own_only = target.owner == writer.user && outside == writer.own && !target.setgroups_open;
    if own_only || writer.over_parent {
        Ok(Mapping { inside: extent.first, outside })
    } else {
        Err(Errno::NotPermitted)
    }
}

/// `setgroups` に書く値。
///
/// # 契約
/// - 拒む: 8 バイト以上か、`allow` と `deny` の他なら EINVAL。後ろの空白は許す
/// - 後: 許すなら `true` @test(sake-linux-core userns::tests::setgroups_words)
pub fn setgroups_word(text: &[u8]) -> Result<bool, Errno> {
    if text.len() >= 8 {
        return Err(Errno::Invalid);
    }
    let (allow, rest) = if let Some(rest) = text.strip_prefix(b"allow") {
        (true, rest)
    } else if let Some(rest) = text.strip_prefix(b"deny") {
        (false, rest)
    } else {
        return Err(Errno::Invalid);
    };
    // (終わりの 0 までを文字列として読む)
    let rest = rest.split(|byte| *byte == 0).next().absent(Absent::Empty, &[]);
    if rest.iter().all(|byte| parse::space(*byte)) { Ok(allow) } else { Err(Errno::Invalid) }
}

/// 名前空間の今の `setgroups` の様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setgroups {
    /// 許しているか。
    pub allowed: bool,
    /// グループの対応を書いたか。
    pub groups_written: bool,
}

/// `setgroups` を `allow` にするか `deny` にする。
///
/// # 契約
/// - 拒む: 禁じた後の許しと、グループの対応を書いた後の禁止は EPERM
/// - 後: 新しい値 @test(sake-linux-core userns::tests::setgroups_only_closes_before_the_group_map)
pub const fn setgroups_change(now: Setgroups, wanted: bool) -> Result<bool, Errno> {
    if wanted && !now.allowed || !wanted && now.groups_written { Err(Errno::NotPermitted) } else { Ok(wanted) }
}

/// `uid_map`・`gid_map` を読んだ内容。`lower` は読む側の名前空間から見た番号。
#[must_use]
pub fn map_line(mapping: Option<Mapping>, reader: Ids) -> Vec<u8> {
    let Some(mapping) = mapping else { return Vec::new() };
    let lower = reader.inside(mapping.outside).absent(Absent::NotFound, u32::MAX);
    format!("{:>10} {:>10} {:>10}\n", mapping.inside, lower, 1).into_bytes()
}

/// 始めの名前空間の `uid_map`・`gid_map` の内容。
pub const INITIAL_MAP: &[u8] = b"         0          0 4294967295\n";

#[cfg(test)]
mod tests;
