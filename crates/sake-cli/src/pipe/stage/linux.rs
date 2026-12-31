//! Linux の段。

use std::ffi::CString;
use std::process::ExitCode;

use sake::host::Clock;
use sake_guestmem::region::VecRegion;
use sake_host_native::{NativeHost, Pipe};
use sake_linux::disk::{Executable, home};
use sake_linux::machine::Machine;
use sake_linux::stack::{Contents, Identity};
use sake_mac::input::Span;

use super::super::channel::Reading;
use super::{Shared, Source, Step, failed};
use crate::{NOT_EXITED, USAGE};

/// Linux の段。
pub(in super::super) struct Linux<M: Machine> {
    processes: sake_linux::run::Processes<M>,
    disk: sake_linux::disk::Disk<sake_files::store::InMemory>,
    host: NativeHost,
    options: sake_linux::run::Options,
}

pub(super) fn linux<M: Machine<Region = VecRegion>>(shared: &mut Shared, mut machine: M, mut host: NativeHost, command: &[String], exe: &[u8]) -> Result<Linux<M>, ExitCode> {
    let owned: Vec<CString> = command.iter().map(|word| CString::new(word.as_str())).collect::<Result<_, _>>().map_err(|error| failed("引数", &error))?;
    let arguments: Vec<_> = owned.iter().map(CString::as_c_str).collect();
    let Some(name) = arguments.first().copied() else { return Err(ExitCode::from(USAGE)) };
    let identity = Identity { user: 1000, group: 1000, process: std::process::id(), parent: 1, process_group: 1, session: 1 };
    let contents = Contents { path: name, arguments: &arguments, environment: &[], identity };
    let options = sake_linux::run::Options { yields: true, ..Default::default() };
    let mut disk = home(identity, host.wall(), Executable { name, contents: exe }).map_err(|why| failed("ファイルの木", &why))?;
    if shared.spaces.is_none() {
        let region = machine.begin();
        shared.spaces = Some(sake_linux::run::spaces(&mut host, region, options.limits).map_err(|why| failed("カーネル", &why))?);
    }
    let spaces = shared.spaces("Linux")?;
    // 読み込みでは入力を読まないので、空のパイプを渡す。
    let mut none = Pipe::default();
    let processes = sake_linux::run::Processes::load(spaces, &mut host, &mut Reading(&mut none), &mut disk, machine, contents, options).map_err(|why| failed("Linux", &why))?;
    Ok(Linux { processes, disk, host, options })
}

impl<M: Machine<Region = VecRegion>> Linux<M> {
    pub(super) fn step(&mut self, shared: &mut Shared, input: &mut Source<'_>) -> Result<Step, ExitCode> {
        let spaces = shared.spaces("Linux")?;
        match self.processes.advance(spaces, &mut self.host, input, &mut self.disk, self.options) {
            Ok(sake_linux::run::Progress::Ran) => Ok(Step::Ran),
            Ok(sake_linux::run::Progress::Waiting) => Ok(Step::Starved),
            Ok(sake_linux::run::Progress::Dozing(until)) => Ok(Step::Sleeping(Span::from_nanos(until.nanos().saturating_sub(self.host.now().nanos())))),
            Ok(sake_linux::run::Progress::Over(end)) | Err(end) => {
                use sake_linux::end::End;
                Ok(Step::Over(match &end {
                    End::Exited(code) => *code,
                    End::Signaled(signal) => signal.number().saturating_add(128),
                    end @ (End::Unsupported(_) | End::BadImage(_) | End::ArgumentsTooLong | End::Aborted(_) | End::Host(_)) => {
                        eprintln!("sake: Linux: {end:?}");
                        NOT_EXITED
                    }
                }))
            }
        }
    }
}
