//! 記述子を引く (`GetNamedSecurityInfo`・`GetSecurityInfo`)。

use sake_advapi32_core::acl::Base;
use sake_advapi32_core::cases::Advapi32Case;
use sake_advapi32_core::inherit::{Owners, Parts, Record};
use sake_winapi::encoding::Encoding;
use sake_winapi::args::{Flags, Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::{DACL, GROUP, Held, LABEL, OWNER, SACL, Securing, Stop, finish, found, guest, held, kept, of_file, record, refused, told};

/// 引ける部分。
const READABLE: u32 = OWNER | GROUP | DACL | SACL | LABEL;

/// 引く呼び出しの受け取り先。
struct Outputs {
    /// 引く部分。
    info: Flags,
    /// 所有者、組、DACL、SACL の番地の受け取り先。
    places: [WordOut; 4],
    /// 記述子の番地の受け取り先。
    descriptor: WordOut,
}

impl Outputs {
    /// 引く部分と記述子の、NULL でない受け取り先。
    fn asked(&self) -> Vec<WordOut> {
        let mut asked = Vec::new();
        for (part, place) in [OWNER, GROUP, DACL, SACL | LABEL].into_iter().zip(self.places) {
            if self.info.0 & part != 0 {
                asked.push(place);
            }
        }
        asked.push(self.descriptor);
        asked.retain(|place| place.at().get() != 0);
        asked
    }

    /// 受け取り先を NULL にする。書く所がどこにも無ければ ERROR_INVALID_PARAMETER を戻り値にする。
    fn blank(&self, state: &mut dyn Securing) -> Result<(), Stop> {
        let asked = self.asked();
        if asked.is_empty() {
            return Err(told(WinError::INVALID_PARAMETER));
        }
        for place in asked {
            guest(state).write(place.at(), &place.encoded(0))?;
        }
        Ok(())
    }

    /// `record` の `parts` の部分だけの自己相対の記述子をヒープに置き、受け取り先に記述子と中の番地を書く。
    ///
    /// 成れば 0 を返し、最後のエラーは ERROR_INVALID_PARAMETER (guest/namedsec.golden)。
    fn deliver(&self, state: &mut dyn Securing, record: &Record, parts: Parts) -> Result<Answer, Stop> {
        let exhausted = || refused(Advapi32Case::HeapExhausted);
        let descriptor = record.descriptor(parts).ok_or_else(exhausted)?;
        let size = sake_num::len32(descriptor.bytes.len()).ok_or_else(exhausted)?;
        let block = state.blocks().take(size, false)?.ok_or_else(exhausted)?;
        guest(state).write(Va::new(block), &descriptor.bytes)?;
        for (place, offset) in self.places.into_iter().zip([descriptor.owner, descriptor.group, descriptor.dacl]) {
            if place.at().get() != 0 && offset != 0 {
                guest(state).write(place.at(), &place.encoded(Base(block).at(offset)))?;
            }
        }
        if self.descriptor.at().get() != 0 {
            guest(state).write(self.descriptor.at(), &self.descriptor.encoded(block))?;
        }
        Ok(Answer::fail(WinError::INVALID_PARAMETER, WinError::SUCCESS.number()))
    }
}

/// 部分 `info` のうち、記述子に入れるもの。
const fn parts(info: Flags) -> Parts {
    Parts { owner: info.0 & OWNER != 0, group: info.0 & GROUP != 0, dacl: info.0 & DACL != 0 }
}

/// `GetNamedSecurityInfo(名前, 種類, 部分, 所有者, 組, DACL, SACL, 記述子)` の引数。
type Named = (Va, Number, Flags, WordOut, WordOut, WordOut, WordOut, WordOut);

/// A 版か W 版の `GetNamedSecurityInfo`。
fn reading_named(state: &mut dyn Securing, chars: Encoding, (name, kind, info, owner, group, dacl, sacl, descriptor): Named) -> Result<Answer, Stop> {
    let outputs = Outputs { info, places: [owner, group, dacl, sacl], descriptor };
    if name.get() == 0 {
        return Err(told(WinError::INVALID_PARAMETER));
    }
    outputs.blank(state)?;
    of_file(kind, info, READABLE)?;
    if info.0 & SACL != 0 && !state.elevated() {
        return Err(told(WinError::PRIVILEGE_NOT_HELD));
    }
    let (path, node) = found(state, chars, name)?;
    let record = record(state, &path, node)?;
    outputs.deliver(state, &record, parts(info))
}

/// `GetNamedSecurityInfoA(名前, 種類, 部分, 所有者, 組, DACL, SACL, 記述子)`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`、ファイルの他の種類の対象と、受け継ぐ中身を測っていないものは `Refused`
/// - 後: NULL の名前は ERROR_INVALID_PARAMETER (何にも触れない)。他は引く部分の受け取り先と記述子の受け取り先を NULL にし、知らない
///   種類、昇格していないときの SACL (ERROR_PRIVILEGE_NOT_HELD)、名前の誤りを戻り値にする。成れば頼んだ部分だけの自己相対の記述子を
///   ヒープに置き、受け取り先に記述子と中の番地を書いて 0 を返し、最後のエラーは ERROR_INVALID_PARAMETER
///   @test(a_descriptor_holds_the_asked_parts) @test(sake::guests namedsec::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn get_named_security_info_a<S: Securing>(mut state: S, args: Named) -> Result<Answer, Halt> {
    finish(reading_named(&mut state, Encoding::Ansi, args))
}

/// `GetNamedSecurityInfoW`。
///
/// # 契約
/// - 後: 名前が UTF-16 の [`get_named_security_info_a`] @test(a_descriptor_holds_the_asked_parts) @test(sake::guests namedsec::the_default_host_matches_windows)
///
/// # Errors
///
/// [`get_named_security_info_a`] と同じ。
pub fn get_named_security_info_w<S: Securing>(mut state: S, args: Named) -> Result<Answer, Halt> {
    finish(reading_named(&mut state, Encoding::Wide, args))
}

/// `GetSecurityInfo(ハンドル, 種類, 部分, 所有者, 組, DACL, SACL, 記述子)` の引数。
type Handled = (Handle, Number, Flags, WordOut, WordOut, WordOut, WordOut, WordOut);

/// `GetSecurityInfo`。
fn reading_handled(state: &mut dyn Securing, (handle, kind, info, owner, group, dacl, sacl, descriptor): Handled) -> Result<Answer, Stop> {
    if handle.0 == 0 {
        return Err(told(WinError::INVALID_HANDLE));
    }
    let outputs = Outputs { info, places: [owner, group, dacl, sacl], descriptor };
    outputs.blank(state)?;
    of_file(kind, info, READABLE)?;
    match held(state, handle) {
        Held::Nothing => Err(kept(WinError::INVALID_HANDLE)),
        Held::Event if info.0 == DACL => {
            // 中身の無い記述子を返し、最後のエラーは ERROR_INVALID_HANDLE。
            let given = outputs.deliver(state, &Record::root(Owners { owner: &[], group: &[] }), parts(Flags(0)))?;
            Ok(Answer::fail(WinError::INVALID_HANDLE, given.value))
        }
        Held::Event | Held::Other => Err(refused(Advapi32Case::OtherSecuredObject)),
        Held::File { path, node, rights } => {
            // SACL を読む権利 (ACCESS_SYSTEM_SECURITY) を持つハンドルは開けない。
            if info.0 & SACL != 0 || (info.0 != 0 && !rights.read_control) {
                return Err(kept(WinError::ACCESS_DENIED));
            }
            let record = record(state, &path, node)?;
            outputs.deliver(state, &record, parts(info))
        }
    }
}

/// `GetSecurityInfo(ハンドル, 種類, 部分, 所有者, 組, DACL, SACL, 記述子)`。
///
/// 触れてよいかは記述子でなくハンドルを開いたときの権利で決まる。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`、ファイルの他の種類の対象、イベントの DACL の他、ほかのもののハンドルは `Refused`
/// - 後: NULL のハンドルは ERROR_INVALID_HANDLE (何にも触れない)、受け取り先がどれも NULL なら ERROR_INVALID_PARAMETER。他は引く部分の
///   受け取り先と記述子の受け取り先を NULL にし、知らない種類は ERROR_INVALID_PARAMETER、開いていないハンドルは ERROR_INVALID_HANDLE、
///   READ_CONTROL の無いハンドルと SACL は ERROR_ACCESS_DENIED @test(rights_of_the_handle_decide) @test(sake::guests handlesec::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn get_security_info<S: Securing>(mut state: S, args: Handled) -> Result<Answer, Halt> {
    finish(reading_handled(&mut state, args))
}
