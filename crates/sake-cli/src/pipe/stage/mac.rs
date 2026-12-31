//! Mac の段。

use std::process::ExitCode;

use sake_guestmem::region::VecRegion;
use sake_host_native::NativeHost;
use sake_mac::Remembering;

use super::{Shared, Source, Step, failed};
use crate::{NOT_EXITED, USAGE};

/// Mac の段。
pub(in super::super) struct Mac<'r> {
    process: sake_mac::run::Process,
    files: sake_files::Files<sake_files::store::InMemory>,
    host: NativeHost,
    executor: &'r mut Remembering,
    options: sake_mac::run::Options,
}

pub(super) fn mac<'r>(shared: &mut Shared, executor: &'r mut Remembering, mut host: NativeHost, command: &[String], exe: &[u8]) -> Result<Mac<'r>, ExitCode> {
    let options = sake_mac::run::Options::default();
    let words: Vec<&[u8]> = command.iter().map(String::as_bytes).collect();
    let Some(path) = words.first().copied() else { return Err(ExitCode::from(USAGE)) };
    let contents = sake_mac::stack::Contents { path, arguments: &words, environment: &[] };
    let mut files = sake_mac::home::files().map_err(|why| failed("標準の記述子", &why))?;
    if shared.spaces.is_none() {
        let region = VecRegion::default();
        shared.spaces = Some(sake_mac::run::spaces(&mut host, region, options.limits).map_err(|why| failed("カーネル", &why))?);
    }
    let spaces = shared.spaces("Mac")?;
    let process = sake_mac::run::Process::load(spaces, &mut files, exe, contents, options).map_err(|why| failed("Mac", &why))?;
    Ok(Mac { process, files, host, executor, options })
}

impl Mac<'_> {
    pub(super) fn step(&mut self, shared: &mut Shared, input: &mut Source<'_>) -> Result<Step, ExitCode> {
        let spaces = shared.spaces("Mac")?;
        match self.process.step(spaces, &mut self.host, input, self.executor, &mut self.files, self.options) {
            Ok(sake_mac::run::Progress::Ran) => Ok(Step::Ran),
            Ok(sake_mac::run::Progress::Waiting) => Ok(Step::Starved),
            Ok(sake_mac::run::Progress::Over(end)) | Err(end) => {
                use sake_mac::end::End;
                Ok(Step::Over(match end {
                    End::Exited(code) => code,
                    End::Signaled(signal) => signal.number().saturating_add(128),
                    End::Refused(_) | End::ArgumentsTooLong | End::Unsupported(_) | End::Aborted(_) | End::Host(_) => {
                        eprintln!("sake: Mac: {end:?}");
                        NOT_EXITED
                    }
                }))
            }
        }
    }
}
