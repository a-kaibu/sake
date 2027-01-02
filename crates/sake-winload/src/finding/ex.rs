//! `GetModuleHandleExW`: 名前かアドレスのモジュールを引き、読み込んだ数を変える。

use sake_kernel32_core::cases::Kernel32Case;
use sake_winapi::args::{Flags, Hinstance};
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt, Step};

use super::module_named;
use crate::loading::calls::Request;
use crate::loading::{Errand, Loading, Next, Turn, done, leave, read_text, refused};
use crate::modules::Counting;

/// プログラムの使う番地の終わり。
const USER_LAST: u32 = 0x7FFF_FFFF;

/// GetModuleHandleExW の旗。
const PIN: u32 = 1;

const UNCHANGED_REFCOUNT: u32 = 2;

const FROM_ADDRESS: u32 = 4;

/// 測った最大の旗。
const LAST_MEASURED_FLAGS: u32 = 8;

/// GetModuleHandleExW が引く物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sought {
    /// 実行ファイル (名前が NULL)。
    Exe,
    /// 名前のモジュール。
    Name,
    /// アドレスを含むモジュール。
    Address,
}

/// GetModuleHandleExW の旗と名前の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExRequest {
    /// NULL を書いて FALSE と ERROR_INVALID_PARAMETER。
    Invalid,
    /// この物を引き、見つけたらこのとおり数える。
    Find(Sought, Counting),
    /// 測っていない旗。
    Unmeasured,
}

/// 旗 `flags` と名前 (かアドレス) `name` の GetModuleHandleExW の答え。
///
/// # 契約
/// - 後: 8 より大きい旗は `Unmeasured`。8、PIN と UNCHANGED_REFCOUNT の組、FROM_ADDRESS で NULL のアドレスは `Invalid`。他は FROM_ADDRESS ならアドレス、名前が NULL なら実行ファイル、そうでなければ名前を、旗の数え方で引く (guest/modex.golden の flags.*) @kani(module_ex_request_rules)
pub(super) const fn ex_request(flags: u32, name: u32) -> ExRequest {
    if flags > LAST_MEASURED_FLAGS {
        return ExRequest::Unmeasured;
    }
    let by_address = flags & FROM_ADDRESS != 0;
    if flags == LAST_MEASURED_FLAGS || by_address && name == 0 {
        return ExRequest::Invalid;
    }
    let counting = match (flags & PIN != 0, flags & UNCHANGED_REFCOUNT != 0) {
        (true, true) => return ExRequest::Invalid,
        (true, false) => Counting::Pinned,
        (false, true) => Counting::Unchanged,
        (false, false) => Counting::Added,
    };
    let sought = match (by_address, name == 0) {
        (true, _) => Sought::Address,
        (false, true) => Sought::Exe,
        (false, false) => Sought::Name,
    };
    ExRequest::Find(sought, counting)
}

/// `GetModuleHandleExW(旗, 名前かアドレス, 基底の出力)`。出力を書いてから数え、最後のエラーは見つからない時だけ変える。
#[derive(Debug)]
pub struct GetModuleHandleExW;

impl Request for GetModuleHandleExW {
    type Args = (Flags, Va, HandleOut);

    fn request(loads: &mut dyn Loading, (flags, name, output): (Flags, Va, HandleOut)) -> Turn {
        let found = match ex_request(flags.0, name.get()) {
            ExRequest::Unmeasured => return Err(refused(Kernel32Case::UnmeasuredModuleFlags)),
            ExRequest::Invalid => Err(WinError::INVALID_PARAMETER),
            ExRequest::Find(sought, counting) => match sought_base(loads, sought, name)? {
                Some(base) => Ok((base, counting)),
                None => Err(WinError::MOD_NOT_FOUND),
            },
        };
        let (base, counting) = match found {
            Ok(found) => found,
            Err(error) => {
                give(loads, output, 0)?;
                return done(Answer::fail(error, 0));
            }
        };
        give(loads, output, base.0)?;
        if loads.placed_at(base).is_some() && counting != Counting::Unchanged {
            return Ok(Step::Ask(Errand::Enter, Next::Count(base.0, counting)));
        }
        count_table(loads, base, counting)
    }
}

/// 基底 `base` を出力に書く。
fn give(loads: &mut dyn Loading, output: HandleOut, base: u32) -> Result<(), Halt> {
    loads.guest().write(output.at(), &output.encoded(base))
}

/// `sought` の基底。無ければ `None`。
fn sought_base(loads: &mut dyn Loading, sought: Sought, name: Va) -> Result<Option<Hinstance>, Halt> {
    match sought {
        Sought::Exe => Ok(Some(loads.exe().base)),
        Sought::Name => {
            let text = read_text(loads, name, Encoding::Wide)?;
            module_named(loads, &text)
        }
        Sought::Address => match loads.image_at(name) {
            None if name.get() > USER_LAST => Err(refused(Kernel32Case::AddressInBuiltinDll)),
            found => Ok(found),
        },
    }
}

/// 錠に入ったので、ゲストの DLL を `counting` のとおりに数える。
pub(crate) fn count_guest(loads: &mut dyn Loading, base: Hinstance, counting: Counting) -> Turn {
    loads.count(base, counting)?;
    leave(loads, Answer::new(1))
}

/// 表の DLL を `counting` のとおりに数える (guest/modex.golden の count.*)。実行ファイルは放されないので数えない。
fn count_table(loads: &mut dyn Loading, base: Hinstance, counting: Counting) -> Turn {
    if let Some(stem) = loads.ledger().named(base).map(str::to_owned) {
        match counting {
            Counting::Unchanged => {}
            Counting::Added => loads.ledger_mut().count(&stem, None).map_err(refused)?,
            Counting::Pinned if loads.ledger().pinned(&stem) => {}
            Counting::Pinned => return Err(refused(Kernel32Case::PinnedLoadedDll)),
        }
    }
    done(Answer::new(1))
}
