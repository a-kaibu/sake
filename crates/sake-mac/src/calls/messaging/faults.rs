//! `NSError`。説明の文は sake-mac-core の `foundation::errors`。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::foundation::errors;
use sake_mac_core::foundation::library::Added;
use sake_mac_core::foundation::string;
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::values::Held;
use super::{Messaging, unhandled};
use crate::calls::{Service, Stop};
use crate::end;

/// 一つの `NSError`。
#[derive(Clone)]
pub(super) enum Fault {
    /// プログラムが作ったもの。領域の文字列と、番号と、持っている情報の辞書 (無ければ 0)。
    Made { domain: u64, code: i64, info: u64 },
    /// 無いファイルを読んだもの。情報の辞書は測っていない。
    File { description: String },
}

impl Fault {
    pub(super) const fn file(description: String) -> Self {
        Self::File { description }
    }

    /// 持っているオブジェクト。
    pub(super) fn held(self) -> Vec<u64> {
        match self {
            Self::Made { domain, info, .. } => [domain, info].into_iter().filter(|&object| object != 0).collect(),
            Self::File { .. } => Vec::new(),
        }
    }
}

const fn argument() -> Stop {
    unhandled(end::Messaging::Argument)
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `NSError` の `method` を行う。
    pub(super) fn fault_call(&mut self, messaging: &mut Messaging, cpu: &Cpu, method: Added) -> Result<u64, Stop> {
        let (this, first) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        if method == Added::Error {
            let domain = self.fixed(messaging, first)?;
            let fault = Fault::Made { domain, code: cpu.reg(Reg::R10).cast_signed(), info: cpu.reg(Reg::R8) };
            let at = self.autoreleased(messaging, this, &[])?;
            for object in fault.clone().held() {
                messaging.objects.retain(object);
            }
            messaging.held.errors.insert(at, fault);
            return Ok(at);
        }
        let fault = messaging.held.errors.get(&this).cloned().ok_or_else(|| unhandled(end::Messaging::Receiver))?;
        if method == Added::Code {
            return Ok(match fault {
                Fault::Made { code, .. } => code.cast_unsigned(),
                Fault::File { .. } => errors::NO_SUCH_FILE.cast_unsigned(),
            });
        }
        if method == Added::Domain {
            return match fault {
                Fault::Made { domain, .. } => Ok(domain),
                Fault::File { .. } => self.made(messaging, errors::COCOA.encode_utf16().collect()),
            };
        }
        if method == Added::Description {
            return self.description(messaging, fault);
        }
        if method == Added::UserInfo {
            return self.user_info(messaging, this, fault);
        }
        if method == Added::SameError {
            return self.same_fault(messaging, &fault, first);
        }
        Err(argument())
    }

    fn description(&mut self, messaging: &mut Messaging, fault: Fault) -> Result<u64, Stop> {
        let text = match fault {
            Fault::File { description } => description,
            Fault::Made { domain, code, info } => {
                if let Some(Held::Dictionary(entries)) = messaging.values.held.get(&info) {
                    let key: Vec<u16> = "NSLocalizedDescription".encode_utf16().collect();
                    if let Some(entry) = entries.iter().find(|entry| entry.units == key) {
                        return Ok(entry.value);
                    }
                }
                let units = self.units(messaging, domain)?;
                let domain = string::utf8(&units).and_then(|bytes| String::from_utf8(bytes).ok()).ok_or_else(argument)?;
                errors::undescribed(&domain, code).ok_or_else(argument)?
            }
        };
        self.made(messaging, text.encode_utf16().collect())
    }

    fn user_info(&mut self, messaging: &mut Messaging, this: u64, fault: Fault) -> Result<u64, Stop> {
        let Fault::Made { domain, code, info } = fault else { return Err(argument()) };
        if info != 0 {
            return Ok(info);
        }
        // (情報の無い誤りは、空の辞書を返す)
        let isa = messaging.runtime.named(b"NSDictionary").ok_or_else(argument)?;
        let empty = self.fresh(messaging, isa, Held::Dictionary(Vec::new()))?;
        messaging.objects.retain(empty);
        messaging.held.errors.insert(this, Fault::Made { domain, code, info: empty });
        Ok(empty)
    }

    /// `isEqual:`。情報の辞書は、同じ物か、どちらも空か、組の数が違う場合だけ比べられる。
    fn same_fault(&mut self, messaging: &Messaging, fault: &Fault, other: u64) -> Result<u64, Stop> {
        let Some(other) = messaging.held.errors.get(&other).cloned() else { return Ok(0) };
        let (Fault::Made { domain, code, info }, Fault::Made { domain: their_domain, code: their_code, info: their_info }) = (fault, &other) else { return Err(argument()) };
        if code != their_code || self.units(messaging, *domain)? != self.units(messaging, *their_domain)? {
            return Ok(0);
        }
        let count = |info: &u64| match messaging.values.held.get(info) {
            Some(Held::Dictionary(entries)) => entries.len(),
            Some(Held::Array(_) | Held::Attributed { .. } | Held::Number(_) | Held::Set(_)) | None => 0,
        };
        let (mine, theirs) = (count(info), count(their_info));
        if info == their_info || (mine == 0 && theirs == 0) {
            Ok(1)
        } else if mine != theirs {
            Ok(0)
        } else {
            Err(argument())
        }
    }
}
