//! ローカルのセキュリティの方針 (LSA のポリシー) を開いたハンドルと、開ける権利の計算。
//!
//! Windows 実機 808 の管理者に上げていないプロセス (整合性の水準は中) は、POLICY_VIEW_LOCAL_INFORMATION (0x1) と
//! POLICY_LOOKUP_NAMES (0x800) を開け、POLICY_CREATE_ACCOUNT (0x10) を含む 0x810 と POLICY_ALL_ACCESS (0xF0FFF) は
//! STATUS_ACCESS_DENIED になる (docs/measured/lsa.md)。LsaAddAccountRights は開いたハンドルの権利でなく、呼ぶプロセスが
//! 管理者に上げたものかで決まる。

pub mod blocks;
pub mod by_name;
pub mod by_sid;
pub mod call;
pub mod domains;
pub mod names;
pub mod policy;
pub mod query;
pub mod rights;
pub mod sids;
#[cfg(test)]
mod tests;

use sake_save::Save;

/// 誰でも開ける権利 (POLICY_VIEW_LOCAL_INFORMATION | POLICY_LOOKUP_NAMES)。
const PUBLIC: u32 = 0x0801;
/// POLICY_CREATE_ACCOUNT。
const CREATE_ACCOUNT: u32 = 0x0010;
/// 初めのハンドルの値。
const FIRST: u32 = 0x0A10_0000;
/// ハンドルの値の間隔。
const STRIDE: u32 = 8;

/// ポリシーの権利の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Access(pub u32);

/// 開くことを頼んだ結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// 開ける。
    Granted,
    /// STATUS_ACCESS_DENIED。
    Denied,
    /// 答えを測っていない権利の組。
    Unmeasured,
}

/// 権利 `access` のポリシーを開く頼み。`elevated` は管理者に上げたプロセスか。
///
/// # 契約
/// - 後: 誰でも開ける権利だけなら開ける。POLICY_CREATE_ACCOUNT を含めば管理者に上げたプロセスだけが開ける。他の権利の組と 0 は
///   測っていない @test(the_public_rights_open_without_elevation)
#[must_use]
pub const fn asked(access: u32, elevated: bool) -> Asked {
    if access & CREATE_ACCOUNT != 0 && !elevated {
        Asked::Denied
    } else if access != 0 && access & !(PUBLIC | CREATE_ACCOUNT) == 0 {
        Asked::Granted
    } else {
        Asked::Unmeasured
    }
}

/// 開いたポリシーのハンドル。
#[derive(Debug, Default, Save)]
pub struct Policies {
    /// 開いているハンドルと、開いたときの権利。
    opened: Vec<(u32, u32)>,
    /// これまでに作ったハンドルの数。
    made: u32,
}

impl Policies {
    /// 権利 `access` で開いたハンドルを足す。
    ///
    /// # 契約
    /// - 拒む: 番号が尽きれば `None`
    /// - 後: 開いているどれとも違う、0 でないハンドル @test(handles_are_distinct_until_closed)
    pub fn open(&mut self, access: Access) -> Option<u32> {
        let handle = self.made.checked_mul(STRIDE)?.checked_add(FIRST)?;
        self.made = self.made.checked_add(1)?;
        self.opened.push((handle, access.0));
        Some(handle)
    }

    /// ハンドル `handle` が開いているか。
    ///
    /// # 契約
    /// - 後: 開いて閉じていなければ真 @test(handles_are_distinct_until_closed)
    #[must_use]
    pub fn holds(&self, handle: u32) -> bool {
        self.access(handle).is_some()
    }

    /// 開いているハンドル `handle` の権利。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `None`
    /// - 後: 開いたときの権利 @test(handles_are_distinct_until_closed)
    #[must_use]
    pub fn access(&self, handle: u32) -> Option<Access> {
        self.opened.iter().find(|(open, _)| *open == handle).map(|&(_, access)| Access(access))
    }

    /// ハンドル `handle` を前に作って閉じたか。
    ///
    /// # 契約
    /// - 後: [`Policies::open`] の返した値で、開いていなければ真 @test(handles_are_distinct_until_closed)
    #[must_use]
    pub fn closed(&self, handle: u32) -> bool {
        let issued = handle.checked_sub(FIRST).is_some_and(|past| past % STRIDE == 0 && past / STRIDE < self.made);
        issued && !self.holds(handle)
    }

    /// ハンドル `handle` を閉じる。
    ///
    /// # 契約
    /// - 後: 開いていれば取り除いて真 @test(handles_are_distinct_until_closed)
    pub fn close(&mut self, handle: u32) -> bool {
        let before = self.opened.len();
        self.opened.retain(|(open, _)| *open != handle);
        self.opened.len() != before
    }
}
