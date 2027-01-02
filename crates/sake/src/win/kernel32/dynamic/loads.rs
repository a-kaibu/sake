//! 実行中の DLL の読み込みと解放の決まり ([`Loading`]) に、プロセスの状態を貸す。

use sake_core::end::Broken;
use sake_kernel32_core::ledger::Ledger;
use sake_kernel32_core::ledger::deeds::Deeds;
use sake_kernel32_core::ledger::left::Left;
use sake_kernel32_core::mapping::{calls, create::{self, Load}};
use sake_kernel32_core::sync::SectionProtect;
use sake_kernel32_core::datafile;
use sake_winapi::args::{Handle, Hinstance};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;
use sake_winload::loading::{DataFile, Exe, Loading};
use sake_winload::modules::leaving::Leaving;
use sake_winload::modules::{Counting, Placed};

use crate::win::companions::left_rule;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::library::served;
use crate::win::modules::{runtime, table_runtime};
use crate::win::kernel32::mapping::sections;
use crate::win::resources::Datafile;
use crate::win::step::stopped;
use crate::win::word::Word;

const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

impl Loading for Ctx<'_, '_, Kernel32> {
    fn exe(&self) -> Exe<'_> {
        Exe { base: Hinstance(self.core().image_base), file: self.view().exe_file_name(), path: self.view().exe_path(), notices: self.view().exe_tls().is_some(), unsearched: self.dll().exe_dir_unsearched }
    }

    fn word(&self) -> Word {
        self.view().word()
    }

    fn placed(&self, name: &str) -> Option<&Placed> {
        self.core().modules.named(name).map(|module| &**module)
    }

    fn placed_at(&self, base: Hinstance) -> Option<&Placed> {
        self.core().modules.based(base).map(|module| &**module)
    }

    fn placed_path(&self, path: &str) -> Option<Hinstance> {
        self.core().modules.pathed(path).map(|module| Hinstance(module.base))
    }

    fn placed_stem(&self, stem: &str) -> Option<Hinstance> {
        self.core().modules.stemmed(stem).map(|module| Hinstance(module.base))
    }

    fn image_at(&self, at: Va) -> Option<Hinstance> {
        self.core().guest_image_at(at.get()).map(|(base, _, _)| Hinstance(base))
    }

    fn silence(&mut self, base: Hinstance) -> Result<(), Halt> {
        self.parts().1.modules.silence(base)
    }

    fn search_exe_dir(&mut self, searched: bool) {
        self.dll_mut().exe_dir_unsearched = !searched;
    }

    fn present_known(&self) -> bool {
        self.view().present_modules().is_ok()
    }

    fn count(&mut self, base: Hinstance, counting: Counting) -> Result<(), Halt> {
        self.parts().1.modules.count(base, counting)
    }

    fn release(&mut self, base: Hinstance) -> Result<Leaving, Halt> {
        self.parts().1.modules.release(base)
    }

    fn ledger(&self) -> &Ledger {
        &self.dll().ledger
    }

    fn ledger_mut(&mut self) -> &mut Ledger {
        &mut self.dll_mut().ledger
    }

    fn deeds(&self) -> Deeds {
        self.core().deeds
    }

    fn beside_exe(&self, name: &str) -> bool {
        self.view().beside_exe(name)
    }

    fn served(&self, stem: &str) -> bool {
        served(stem)
    }

    fn runtime(&self, name: &str) -> bool {
        runtime(name).is_some()
    }

    fn table_runtime(&self, name: &str) -> bool {
        table_runtime(name)
    }

    fn left_rule(&self, stem: &str) -> Option<Left> {
        left_rule(stem)
    }

    fn page(&mut self, stem: &str) -> Result<Hinstance, Halt> {
        let (win, env) = self.whole();
        win.table_page(env, stem).map(Hinstance).map_err(stopped)
    }

    fn hold_data(&mut self, DataFile { path, bytes, resources, exclusive }: DataFile) -> Result<Option<u32>, Halt> {
        let len = u32::try_from(bytes.len()).map_err(|_| broken("読んだファイルが 4 GiB を超える"))?;
        let load = Load { len, asked: len, protect: SectionProtect::ReadOnly, name: None, image: false };
        let (mapping, key) = create::backed(sections(self), load, core::iter::once((0, &bytes[..])))?;
        let key = key.ok_or(broken("名前の無い写像が在った"))?;
        self.dll_mut().mappings.get_mut(key).ok_or(broken("作った写像が無い"))?.file = Some(path.clone());
        let Some(base) = datafile::place(sections(self), (Handle(mapping.value), key), len)? else { return Ok(None) };
        let (_, core, _) = self.parts();
        core.files.pin(base, path, exclusive);
        core.datafiles.insert(base, Datafile::hold(resources));
        Ok(Some(base))
    }

    fn drop_data(&mut self, Hinstance(base): Hinstance) -> Result<bool, Halt> {
        if self.parts().1.datafiles.remove(&base).is_none() {
            return Ok(false);
        }
        calls::unmap_view_of_file(sections(self), (Va::new(base),))?;
        self.parts().1.files.unpin(base);
        Ok(true)
    }

    fn leave(&mut self) -> Result<(), Halt> {
        let thread = self.thread();
        let (win, env) = self.whole();
        win.loader_leave(env, thread).map_err(stopped)
    }
}
