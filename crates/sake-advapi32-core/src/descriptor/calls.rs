//! 記述子の頭を読み書きする関数 (advapi32 の `InitializeSecurityDescriptor`・`SetSecurityDescriptorDacl`・`GetSecurityDescriptorOwner` など)。
//! 答えは Windows 実機 (guest/acls.golden) のとおり。

#[cfg(test)]
mod tests;

use sake_winapi::args::{Bool32, Psd, Psid, Revision};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::{At, Head, List, Principal, REVISION};
use crate::cases::Advapi32Case;

/// 記述子の関数の借りるもの。
pub struct Described<'a> {
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// 番地で指す形の欄の幅。
    pub word: Word,
}

impl Described<'_> {
    /// 記述子 `at` の頭を読む。番地で指す形の欄の幅はプログラムの番地の幅で、自分に続く形はどちらの幅でも 20 バイト。
    ///
    /// # 契約
    /// - 拒む: 触れなければ `Fault`。4 GiB より先を指す番地
    /// - 後: 欄の値 @test(a_set_principal_is_got_back) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests x64secdesc::the_default_host_matches_windows)
    pub(super) fn head(&mut self, at: Va) -> Result<Head, Halt> {
        let head = Head::read(self.guest.read(at)?);
        if self.word == Word::Narrow || head.relative() {
            return Ok(head);
        }
        Head::read_wide(self.guest.read(at)?).ok_or_else(|| Halt::Refused(Advapi32Case::DescriptorAddress.into()))
    }

    /// 版が 1 の頭。違えば ERROR_UNKNOWN_REVISION で FALSE の答え。
    ///
    /// # 契約
    /// - 拒む: [`Described::head`] と同じ
    /// - 後: 版 1 の頭 @test(another_revision_is_refused) @test(sake::guests acls::the_default_host_matches_windows)
    fn known(&mut self, at: Va) -> Result<Result<Head, Answer>, Halt> {
        let head = self.head(at)?;
        Ok(if head.revision == REVISION { Ok(head) } else { Err(Answer::fail(WinError::UNKNOWN_REVISION, 0)) })
    }

    /// 記述子 `at` へ頭 `head` を書く。
    ///
    /// # 契約
    /// - 拒む: 触れない番地は `Fault`
    /// - 後: 頭 (番地で指す x64 の形は 40 バイト、他は 20 バイト) を書いて TRUE (最後のエラーは変えない) @test(a_set_principal_is_got_back) @test(sake::guests acls::the_default_host_matches_windows)
    fn put(&mut self, at: Va, head: Head) -> Result<Answer, Halt> {
        if self.word == Word::Wide && !head.relative() {
            self.guest.write(at, &head.bytes_wide())?;
        } else {
            self.guest.write(at, &head.bytes())?;
        }
        Ok(Answer::new(1))
    }

    /// 番地で指す形の記述子 `at` の頭を `changed` に書き換える。
    ///
    /// # 契約
    /// - 拒む: [`Described::head`] と同じ
    /// - 後: 版が 1 でなければ ERROR_UNKNOWN_REVISION、自分に続く形なら ERROR_INVALID_SECURITY_DESCR で FALSE。他は書いて TRUE (最後のエラーは
    ///   変えない) @test(another_revision_is_refused) @test(sake::guests acls::the_default_host_matches_windows)
    fn change(&mut self, at: Psd, changed: impl FnOnce(Head) -> Head) -> Result<Answer, Halt> {
        let at = Va::new(at.0);
        match self.known(at)? {
            Ok(head) if head.relative() => Ok(Answer::fail(WinError::INVALID_SECURITY_DESCR, 0)),
            Ok(head) => self.put(at, changed(head)),
            Err(answer) => Ok(answer),
        }
    }

    /// SID の欄 `principal` の番地 (無ければ 0) と既定の旗 (0 か 1) を順に書く。
    ///
    /// # 契約
    /// - 拒む: [`Described::head`] と同じ
    /// - 後: 版が 1 でなければ ERROR_UNKNOWN_REVISION で FALSE、他は TRUE (最後のエラーは変えない) @test(a_set_principal_is_got_back) @test(sake::guests acls::the_default_host_matches_windows)
    fn tell(&mut self, at: Psd, principal: Principal, (sid, defaulted): (WordOut, Va)) -> Result<Answer, Halt> {
        let head = match self.known(Va::new(at.0))? {
            Ok(head) => head,
            Err(answer) => return Ok(answer),
        };
        self.guest.write(sid.at(), &sid.encoded(head.principal(At(at.0), principal)))?;
        self.guest.write_words(defaulted, &[u32::from(head.principal_defaulted(principal))])?;
        Ok(Answer::new(1))
    }
}

/// `InitializeSecurityDescriptor(記述子, 版)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`
/// - 後: 版が 1 でなければ何も書かずに ERROR_UNKNOWN_REVISION で FALSE。1 なら版の他が全て 0 の頭を書いて TRUE (最後のエラーは変えない)
///   @test(a_set_principal_is_got_back) @test(sake::guests acls::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn initialize_security_descriptor(mut described: Described<'_>, (at, revision): (Psd, Revision)) -> Result<Answer, Halt> {
    if revision.0 != u32::from(REVISION) {
        return Ok(Answer::fail(WinError::UNKNOWN_REVISION, 0));
    }
    described.put(Va::new(at.0), Head::EMPTY)
}

/// `SetSecurityDescriptorOwner(記述子, SID, 既定か)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`。4 GiB より先を指す番地
/// - 後: SID を確かめずに所有者の欄を書き、既定の旗を `defaulted` が 0 でないかにして TRUE (最後のエラーは変えない) @test(a_set_principal_is_got_back) @test(sake::guests acls::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn set_security_descriptor_owner(mut described: Described<'_>, (at, sid, defaulted): (Psd, Psid, Bool32)) -> Result<Answer, Halt> {
    described.change(at, |head| head.with_principal(Principal::Owner, sid.0, defaulted.0 != 0))
}

/// `SetSecurityDescriptorGroup(記述子, SID, 既定か)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`。4 GiB より先を指す番地
/// - 後: SID を確かめずに組の欄を書き、既定の旗を `defaulted` が 0 でないかにして TRUE (最後のエラーは変えない) @test(a_set_principal_is_got_back) @test(sake::guests acls::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn set_security_descriptor_group(mut described: Described<'_>, (at, sid, defaulted): (Psd, Psid, Bool32)) -> Result<Answer, Halt> {
    described.change(at, |head| head.with_principal(Principal::Group, sid.0, defaulted.0 != 0))
}

/// `GetSecurityDescriptorOwner(記述子, SID の出力先, 既定かの出力先)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`。4 GiB より先を指す番地
/// - 後: [`Described::tell`] で所有者を答える @test(a_set_principal_is_got_back) @test(sake::guests acls::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn get_security_descriptor_owner(mut described: Described<'_>, (at, sid, defaulted): (Psd, WordOut, Va)) -> Result<Answer, Halt> {
    described.tell(at, Principal::Owner, (sid, defaulted))
}

/// `GetSecurityDescriptorGroup(記述子, SID の出力先, 既定かの出力先)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`。4 GiB より先を指す番地
/// - 後: [`Described::tell`] で組を答える @test(a_set_principal_is_got_back) @test(sake::guests acls::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn get_security_descriptor_group(mut described: Described<'_>, (at, sid, defaulted): (Psd, WordOut, Va)) -> Result<Answer, Halt> {
    described.tell(at, Principal::Group, (sid, defaulted))
}

/// `SetSecurityDescriptorDacl(記述子, 一覧があるか, 一覧, 既定か)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`。4 GiB より先を指す番地
/// - 後: 許可の一覧を確かめずに [`Head::with_list`] の頭を書いて TRUE (最後のエラーは変えない) @test(a_set_list_is_got_back) @test(sake::guests acls::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn set_security_descriptor_dacl(mut described: Described<'_>, (at, present, acl, defaulted): (Psd, Bool32, Va, Bool32)) -> Result<Answer, Halt> {
    described.change(at, |head| head.with_list(List::Dacl, (present.0 != 0).then_some(acl.get()), defaulted.0 != 0))
}

/// `SetSecurityDescriptorSacl(記述子, 一覧があるか, 一覧, 既定か)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`。4 GiB より先を指す番地
/// - 後: システムの一覧を確かめずに [`Head::with_list`] の頭を書いて TRUE (最後のエラーは変えない) @test(a_set_list_is_got_back) @test(sake::guests acls::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn set_security_descriptor_sacl(mut described: Described<'_>, (at, present, acl, defaulted): (Psd, Bool32, Va, Bool32)) -> Result<Answer, Halt> {
    described.change(at, |head| head.with_list(List::Sacl, (present.0 != 0).then_some(acl.get()), defaulted.0 != 0))
}

/// `GetSecurityDescriptorDacl(記述子, 一覧があるかの出力先, 一覧の出力先, 既定かの出力先)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`。4 GiB より先を指す番地
/// - 後: 版が 1 でなければ ERROR_UNKNOWN_REVISION で FALSE。許可の一覧があれば一覧の番地 (NULL の一覧は 0)・1・既定の旗 (0 か 1) を、無ければ 0 と
///   0 を順に書いて TRUE (最後のエラーは変えない) @test(a_set_list_is_got_back) @test(sake::guests acls::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn get_security_descriptor_dacl(mut described: Described<'_>, (at, present, acl, defaulted): (Psd, Va, WordOut, Va)) -> Result<Answer, Halt> {
    let head = match described.known(Va::new(at.0))? {
        Ok(head) => head,
        Err(answer) => return Ok(answer),
    };
    let list = head.list(At(at.0), List::Dacl);
    if let Some(list) = list {
        described.guest.write(acl.at(), &acl.encoded(list))?;
    }
    described.guest.write_words(present, &[u32::from(list.is_some())])?;
    described.guest.write_words(defaulted, &[u32::from(list.is_some() && head.list_defaulted(List::Dacl))])?;
    Ok(Answer::new(1))
}

/// `GetSecurityDescriptorControl(記述子, 旗の出力先, 版の出力先)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`
/// - 後: 版を 32 ビットで書く。版が 1 でなければ旗を書かずに ERROR_UNKNOWN_REVISION で FALSE、1 なら旗を 16 ビットで書いて TRUE (最後のエラーは
///   変えない) @test(another_revision_is_refused) @test(a_set_list_is_got_back) @test(sake::guests acls::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn get_security_descriptor_control(Described { mut guest, .. }: Described<'_>, (at, control, revision): (Psd, Va, Va)) -> Result<Answer, Halt> {
    let head = Head::read(guest.read(Va::new(at.0))?);
    guest.write_words(revision, &[u32::from(head.revision)])?;
    if head.revision != REVISION {
        return Ok(Answer::fail(WinError::UNKNOWN_REVISION, 0));
    }
    guest.write(control, &head.control.to_le_bytes())?;
    Ok(Answer::new(1))
}
