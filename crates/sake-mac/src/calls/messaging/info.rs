//! `NSLog` と、`NSProcessInfo`・`NSBundle` のメソッド。

use sake_core::host::{Clock, Console, WallClock};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::calendar;
use sake_mac_core::foundation::library::Info;
use sake_mac_core::foundation::log::Line;
use sake_mac_core::foundation::string;
use sake_num::{Absent, OrAbsent as _};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{Messaging, unhandled};
use crate::calls::{Service, Stop};
use crate::end;

/// プロセスの名前と、一つだけのオブジェクト。
#[derive(Debug, Default)]
pub(super) struct Shared {
    /// 実行ファイルの名前 (道の最後)。
    pub(super) program: Vec<u8>,
    /// `+processInfo` のオブジェクト (無ければ 0)。
    process: u64,
    /// `+mainBundle` のオブジェクト (無ければ 0)。
    bundle: u64,
}

impl Messaging {
    /// プロセスの名前の UTF-16。
    pub(super) fn program_units(&self) -> Vec<u16> {
        String::from_utf8_lossy(&self.shared.program).encode_utf16().collect()
    }

    /// 実行ファイルの道 `path` の最後をプロセスの名前にする。
    pub(crate) fn named(mut self, path: &[u8]) -> Messaging {
        self.shared.program = path.rsplit(|byte| *byte == b'/').next().absent(Absent::Empty, path).to_vec();
        self
    }
}

const fn argument() -> Stop {
    unhandled(end::Messaging::Argument)
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `method` を行い、答えを RAX に置く。
    pub(super) fn info_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: Info) -> Result<(), Stop> {
        let (receiver, value) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        let answer = match method {
            Info::Log => {
                self.log(messaging, cpu, receiver)?;
                0
            }
            Info::ProcessInfo | Info::MainBundle => {
                let held = if method == Info::ProcessInfo { messaging.shared.process } else { messaging.shared.bundle };
                if held == 0 {
                    // (受け手はそのクラスで、オブジェクトは一つだけ作り、手放さない)
                    let at = self.autoreleased(messaging, receiver, &[])?;
                    messaging.objects.retain(at);
                    if method == Info::ProcessInfo {
                        messaging.shared.process = at;
                    } else {
                        messaging.shared.bundle = at;
                    }
                    at
                } else {
                    held
                }
            }
            Info::ProcessName => {
                let units = string::from_utf8(&messaging.shared.program).ok_or_else(argument)?;
                self.made(messaging, units)?
            }
            // (束のリソースは無いので、答えは `value` で、無いか空なら鍵。`table` の表も無い)
            Info::Localized => {
                if value == 0 {
                    return Err(argument());
                }
                let given = cpu.reg(Reg::R10);
                if given != 0 && !self.units(messaging, given)?.is_empty() { given } else { value }
            }
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }

    /// `NSLog(format, ...)`: 標準エラー出力へ一行を書く。可変長引数は RSI・RDX・R10・R8・R9 の次がスタック。
    fn log(&mut self, messaging: &Messaging, cpu: &Cpu, format: u64) -> Result<(), Stop> {
        let format = string::utf8(&self.units(messaging, format)?).ok_or_else(argument)?;
        let message = self.format_logged(cpu, &format, messaging)?;
        let now = self.host.wall().utc.saturating_sub(WallClock::EPOCH_1970);
        let moment = sake_mac_core::time::moment(now);
        let time = i64::try_from(moment.seconds).ok().and_then(calendar::broken_down).ok_or_else(argument)?;
        let millis = moment.microseconds / 1000;
        let process = self.files.process().0;
        let line = Line { time, millis, program: &messaging.shared.program, process, thread: self.thread_number(process), message: &message }.written();
        // (書けない標準エラー出力の失敗は、呼んだ側に伝わらない)
        match self.print_standard(2, &line) {
            Err(Stop::Errno(_)) | Ok(()) => Ok(()),
            Err(other) => Err(other),
        }
    }
}
