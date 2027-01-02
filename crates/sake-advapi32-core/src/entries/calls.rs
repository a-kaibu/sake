//! 明示の項目の並びを一覧に入れる advapi32 の `SetEntriesInAclA`・`W`。
//!
//! 並びと古い一覧を読み、[`merged`] で組んだ一覧をプロセスのヒープに置く。答えは戻り値の Win32 の番号で、最後のエラーは変えない。
//! 引数を見る順は Windows の実機の答え (guest/setacl.golden): 受け取り先が NULL、古い一覧、項目の順 (仕方と継承の旗を持ち主より先)。

#[cfg(test)]
mod tests;

use sake_winapi::encoding::Encoding;
use sake_winapi::alloc::Blocks;
use sake_winapi::args::{Capacity, Psid};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{ExplicitAccessAt, WordOut};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use crate::account::text::name_at;
use super::{Entry, Explicit, Inheritance, Mode, ObjectsAndName, ObjectsAndSid, Old, Position, Trustee, merged};
use crate::acl::memory::valid_acl;
use crate::cases::Advapi32Case;
use crate::sid::memory::read_valid;

/// ERROR_NONE_MAPPED。
const NONE_MAPPED: WinError = WinError::code::<1332>();

/// `SetEntriesInAcl(数, 項目の並び, 古い一覧, 新しい一覧の受け取り先)` の引数。
type Args = (Capacity, ExplicitAccessAt, Va, WordOut);

/// 読んだものか、戻り値にする番号。
type Read<T> = Result<Result<T, WinError>, Halt>;

/// 呼んだプログラムのメモリ。
fn memory(machine: &mut dyn Blocks) -> Guest<'_> {
    let process = machine.process();
    Guest::new(machine, process)
}

/// 構造体の中の番地の欄の値。4 GiB より先は扱わない。
fn low(value: u64) -> Result<u32, Halt> {
    u32::try_from(value).map_err(|_| Halt::Refused(Advapi32Case::HighAddress.into()))
}

/// 項目の並びの読み手。
struct Reader<'a> {
    guest: Guest<'a>,
    chars: Encoding,
    word: Word,
}

impl Reader<'_> {
    /// 番地 `at` の正しい SID。
    fn sid(&mut self, at: u32) -> Read<Vec<u8>> {
        Ok(read_valid(&mut self.guest, Psid(at))?.ok_or(WinError::INVALID_PARAMETER))
    }

    /// 番地 `at` の名前の持ち主。NULL の名前は空の名前と同じ。
    fn named(&mut self, at: u32) -> Read<Trustee> {
        let name = if at == 0 { Some(String::new()) } else { name_at(self.chars, &mut self.guest, Va::new(at))? };
        // 長すぎる名前と対になっていないサロゲートのある名前はどれでもない。
        Ok(name.as_deref().and_then(Trustee::named).ok_or(NONE_MAPPED))
    }

    /// 項目 `explicit` の持ち主。
    fn trustee(&mut self, explicit: Explicit) -> Read<Trustee> {
        let at = low(explicit.name)?;
        match explicit.form {
            0 => Ok(self.sid(at)?.map(Trustee::plain)),
            1 => self.named(at),
            3 => {
                self.guest.words::<1>(Va::new(ObjectsAndSid::sid_field(at, self.word)))?;
                let bytes = self.guest.read_vec(Va::new(at), if self.word.is_wide() { 48 } else { 40 })?;
                let (part, address) = ObjectsAndSid::read(&bytes, self.word).split();
                Ok(self.sid(low(address)?)?.map(|sid| Trustee { object: Some(part), sid }))
            }
            4 => {
                let bytes = self.guest.read_vec(Va::new(at), if self.word.is_wide() { 32 } else { 20 })?;
                let words = ObjectsAndName::read(&bytes, self.word);
                if words.names_type() {
                    return Ok(Err(WinError::INVALID_PARAMETER));
                }
                let (part, address) = words.split();
                Ok(self.named(low(address)?)?.map(|held| Trustee { object: Some(part), ..held }))
            }
            _ => Ok(Err(WinError::INVALID_PARAMETER)),
        }
    }

    /// 並び `list` の `count` 個の項目。
    fn entries(&mut self, count: Capacity, list: Va) -> Read<Vec<Entry>> {
        let mut read = Vec::new();
        for index in 0..count.0 {
            let at = Va::new(Explicit::at(list.get(), Position(index), self.word));
            let bytes = self.guest.read_vec(at, sake_num::host_len(Explicit::bytes(self.word)))?;
            let explicit = Explicit::read(&bytes, self.word);
            let shape = if explicit.operation == 0 { Mode::of(explicit.mode).zip(Inheritance::of(explicit.inheritance)) } else { None };
            let Some((mode, inheritance)) = shape else { return Ok(Err(WinError::INVALID_PARAMETER)) };
            match self.trustee(explicit)? {
                Ok(trustee) => read.push(Entry { mask: explicit.mask, mode, inheritance, trustee }),
                Err(error) => return Ok(Err(error)),
            }
        }
        Ok(Ok(read))
    }
}

/// 文字の形 `chars` の SetEntriesInAcl の、戻り値にする番号。
///
/// # 契約
/// - 拒む: 条件か属性の中身による項目のある古い一覧と、尽きたヒープ。触れない番地は `Fault`
/// - 後: 受け取り先が NULL か、古い一覧が正しくなければ ERROR_INVALID_PARAMETER (受け取り先に触れない)。新しい一覧をヒープに置いて受け取り先に書き 0。
///   項目も古い一覧も無ければ受け取り先は NULL。項目が正しくなければ ERROR_INVALID_PARAMETER、知らない名前は ERROR_NONE_MAPPED、大きさが 0xFFFF を
///   超えれば ERROR_INVALID_PARAMETER で、受け取り先は NULL @test(granted_entries_are_put_in_a_new_list) @test(bad_entries_leave_no_list) @test(sake::guests setacl::the_default_host_matches_windows)
fn set_entries(machine: &mut dyn Blocks, chars: Encoding, (count, list, old, out): Args) -> Result<WinError, Halt> {
    if out.at().get() == 0 {
        return Ok(WinError::INVALID_PARAMETER);
    }
    let old = if old.get() == 0 {
        None
    } else {
        let Some(bytes) = valid_acl(&mut memory(machine), old)? else { return Ok(WinError::INVALID_PARAMETER) };
        Some(bytes)
    };
    // 失敗の返しでは、受け取り先は NULL。
    memory(machine).write(out.at(), &out.encoded(0))?;
    let entries = match (Reader { guest: memory(machine), chars, word: list.width() }).entries(count, list.at())? {
        Ok(entries) => entries,
        Err(error) => return Ok(error),
    };
    let acl = match (old, entries.is_empty()) {
        (None, true) => return Ok(WinError::SUCCESS),
        // 項目が無ければ古い一覧のまま。
        (Some(old), true) => old,
        (old, false) => {
            let Some(acl) = merged(Old(old.as_deref()), &entries) else { return Ok(WinError::INVALID_PARAMETER) };
            acl
        }
    };
    let exhausted = Halt::Refused(Advapi32Case::HeapExhausted.into());
    let size = sake_num::len32(acl.len()).ok_or(exhausted)?;
    let block = machine.take(size, false)?.ok_or(exhausted)?;
    memory(machine).write(Va::new(block), &acl)?;
    memory(machine).write(out.at(), &out.encoded(block))?;
    Ok(WinError::SUCCESS)
}

/// `SetEntriesInAclA`。
///
/// # 契約
/// - 拒む: [`set_entries`] と同じ
/// - 後: ANSI の [`set_entries`] の番号を返す @test(granted_entries_are_put_in_a_new_list) @test(sake::guests setacl::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn set_entries_in_acl_a(machine: &mut dyn Blocks, args: Args) -> Result<Answer, Halt> {
    Ok(Answer::new(set_entries(machine, Encoding::Ansi, args)?.number()))
}

/// `SetEntriesInAclW`。
///
/// # 契約
/// - 拒む: [`set_entries`] と同じ
/// - 後: UTF-16 の [`set_entries`] の番号を返す @test(granted_entries_are_put_in_a_new_list) @test(sake::guests setacl::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn set_entries_in_acl_w(machine: &mut dyn Blocks, args: Args) -> Result<Answer, Halt> {
    Ok(Answer::new(set_entries(machine, Encoding::Wide, args)?.number()))
}
