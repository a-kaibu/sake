//! 読み込みの決まりが借りるプロセスの模型。

mod directories;

use sake_host::HostPath;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::environ::{Environment, Text};
use sake_kernel32_core::ledger::Ledger;
use sake_kernel32_core::ledger::deeds::Deeds;
use sake_kernel32_core::ledger::left::Left;
use sake_ordered::BTreeMap;
use sake_text::Wtf8;
use sake_winapi::args::Hinstance;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke};
use sake_winapi::step::{Answer, Halt, Operation as _, Step};
use sake_winapi::word::Word;

use super::super::calls::{Loads, Request};
use super::super::{DataFile, Errand, Exe, Loading, Placing, Reply, state};
use super::library::{Home, Library, file, image, read_file};
use super::name;
use crate::modules::leaving::Leaving;
use crate::modules::{Counting, Modules, Placed};

/// 実行ファイルの基底。
pub(super) const EXE: Hinstance = Hinstance(0x40_0000);
/// 名前を置く番地。
const NAME: u32 = 0x1_1000;
/// 答えを書く番地。
pub(super) const OUT: u32 = 0x1_0000;

/// 番号 `index` の DLL の基底。
pub(super) fn base(index: usize) -> u32 {
    u32::try_from(index).unwrap().saturating_add(1).saturating_mul(0x100_0000)
}

/// 基底 `base` の DLL の初期化の関数。
const fn entry(base: u32) -> u32 {
    base.saturating_add(0x10)
}

pub(super) struct World {
    memory: BTreeMap<u32, u8>,
    current: HostPath,
    environment: Environment,
    pub(super) libraries: Vec<Library>,
    pub(super) modules: Modules<()>,
    pub(super) ledger: Ledger,
    /// 知らせた DLL の番号と訳。
    pub(super) told: Vec<(usize, u32)>,
    /// 状態を捨てた表の DLL。
    pub(super) unloaded: Vec<String>,
    /// 置いたデータファイル (基底から) の、他の書き込みを断るか。
    pub(super) data: BTreeMap<u32, bool>,
    /// 錠の深さ。
    pub(super) depth: u32,
    /// 実行ファイルが TLS の関数を持つ。
    pub(super) notices: bool,
    /// 実行ファイルと同じ所を探さない。
    pub(super) unsearched: bool,
    /// 終わったスレッドの終了コード。
    pub(super) exited: Option<u32>,
}

impl World {
    pub(super) fn new(libraries: Vec<Library>) -> World {
        let mut environment = Environment::default();
        let text = |bytes: &[u8]| Text::from_bytes(bytes.to_vec(), CodePage::Western).unwrap();
        environment.set(text(b"PATH"), Some(text(b"C:\\path;;C:\\nowhere")), CodePage::Western).unwrap();
        World { memory: BTreeMap::new(), current: HostPath::new(vec![Wtf8::from("here")]), environment, libraries, modules: Modules::default(), ledger: Ledger::default(), told: Vec::new(), unloaded: Vec::new(), data: BTreeMap::new(), depth: 0, notices: false, unsearched: false, exited: None }
    }

    /// 読み込んだ DLL の、名前ごとのパスと読み込んだ数。
    pub(super) fn counted(&self) -> BTreeMap<String, (String, u32)> {
        self.modules.iter().map(|module| (module.name.clone(), (module.path.clone(), module.usage()))).collect()
    }

    /// ANSI の名前 `name` を置いて、関数 `R` を呼ぶ。
    pub(super) fn load<R: Request>(&mut self, name: &str, args: impl FnOnce(Va) -> R::Args) -> Result<Answer, Halt> {
        self.ask(name, |world, name| world.run::<R>(args(name)))
    }

    /// UTF-16 の名前 `name` を置いて、関数 `R` を呼ぶ。
    pub(super) fn load_wide<R: Request>(&mut self, name: &str, args: impl FnOnce(Va) -> R::Args) -> Result<Answer, Halt> {
        self.ask_wide(name, |world, name| world.run::<R>(args(name)))
    }

    pub(super) fn run<R: Request>(&mut self, args: R::Args) -> Result<Answer, Halt> {
        let mut step = Loads::<R>::start(self, args)?;
        loop {
            match step {
                Step::Done(answer) => return Ok(answer),
                Step::Ask(errand, next) => {
                    let reply = self.carry(errand)?;
                    step = Loads::<R>::resume(self, next, reply)?;
                }
            }
        }
    }

    fn carry(&mut self, errand: Errand) -> Result<Reply, Halt> {
        Ok(match errand {
            Errand::Enter => {
                self.depth = self.depth.saturating_add(1);
                Reply::Done
            }
            Errand::Read(read) => Reply::Read(read_file(&self.libraries, &read.path)),
            Errand::Place(placing) => Reply::Placed(self.place(&placing)?),
            Errand::Remove(names) => {
                for name in names {
                    self.modules.remove(&name).ok_or(state("外す DLL が無い"))?;
                }
                Reply::Done
            }
            Errand::Tell(Invoke { target, args }) => {
                let [Argument::Value(base), Argument::Value(reason), Argument::Value(0)] = args[..] else { return Err(state("知らせの引数")) };
                let index = (0..self.libraries.len()).find(|index| self::base(*index) == base).ok_or(state("知らせる DLL が無い"))?;
                if target != entry(base) || self.depth == 0 {
                    return Err(state("知らせの入口か錠"));
                }
                self.told.push((index, reason));
                Reply::Told(u32::from(self.libraries[index].agrees))
            }
            Errand::Unloaded(stem) => {
                self.unloaded.push(stem);
                Reply::Done
            }
            Errand::Controls => Reply::Controls(Some(true)),
            Errand::Exit(code) => {
                self.exited = Some(code);
                return Err(state("スレッドが終わった"));
            }
        })
    }

    /// 答えを書く所と、名前 `text` だけがあるメモリにする。
    fn hold(&mut self, text: impl Iterator<Item = u8>) {
        self.memory = (OUT..).zip([0xCC; 4]).chain((NAME..).zip(text)).collect();
    }

    /// ANSI の名前 `text` を置いて、関数 `ask` を呼ぶ。
    pub(super) fn ask(&mut self, text: &str, ask: impl FnOnce(&mut World, Va) -> Result<Answer, Halt>) -> Result<Answer, Halt> {
        self.hold(text.bytes().chain([0]));
        ask(self, Va::new(NAME))
    }

    /// UTF-16 の名前 `text` を置いて、関数 `ask` を呼ぶ。
    pub(super) fn ask_wide(&mut self, text: &str, ask: impl FnOnce(&mut World, Va) -> Result<Answer, Halt>) -> Result<Answer, Halt> {
        self.hold(text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        ask(self, Va::new(NAME))
    }

    /// [`OUT`] に書かれた答え。
    pub(super) fn written(&mut self) -> [u8; 4] {
        Guest::sole(&mut self.memory).read(Va::new(OUT)).unwrap()
    }

    /// 読んだ DLL を、import される側から置く。
    fn place(&mut self, Placing { root, found, altered }: &Placing) -> Result<Vec<String>, Halt> {
        let first = self.modules.len();
        let root_at = (0..self.libraries.len()).find(|index| name(*index) == *root).ok_or(state("置く DLL が無い"))?;
        let mut waiting = vec![(root_at, false)];
        while let Some((at, ready)) = waiting.pop() {
            if self.modules.named(&name(at)).is_some() {
                continue;
            }
            let library = self.libraries[at].clone();
            if !ready {
                waiting.push((at, true));
                waiting.extend(library.needs.iter().rev().map(|need| (*need, false)));
                continue;
            }
            let path = match found.iter().find(|(known, _)| **known == name(at)) {
                Some((_, plug)) if *plug.bytes == *image(&library.needs) => plug.path.clone(),
                None if library.home == Home::Beside && !altered => file(&self.libraries, at),
                Some(_) | None => return Err(state("読んでいない DLL を置く")),
            };
            let base = base(at);
            self.modules.add(Placed { name: name(at), path, base, entry: library.entry.then_some(entry(base)), needs: library.needs.iter().map(|need| name(*need)).collect(), word: Word::Narrow }, ());
        }
        Ok(self.modules.brought(first, root, &[], |_| false))
    }
}

impl Loading for World {
    fn exe(&self) -> Exe<'_> {
        Exe { base: EXE, file: "game.exe", path: "C:\\game.exe", notices: self.notices, unsearched: self.unsearched }
    }

    fn word(&self) -> Word {
        Word::Narrow
    }

    fn placed(&self, name: &str) -> Option<&Placed> {
        self.modules.named(name).map(|module| &**module)
    }

    fn placed_at(&self, base: Hinstance) -> Option<&Placed> {
        self.modules.based(base).map(|module| &**module)
    }

    fn placed_path(&self, path: &str) -> Option<Hinstance> {
        self.modules.pathed(path).map(|module| Hinstance(module.base))
    }

    fn placed_stem(&self, stem: &str) -> Option<Hinstance> {
        self.modules.stemmed(stem).map(|module| Hinstance(module.base))
    }

    fn image_at(&self, at: Va) -> Option<Hinstance> {
        let base = Hinstance(at.get() & !0xFFFF);
        (base == EXE || self.placed_at(base).is_some()).then_some(base)
    }

    fn silence(&mut self, base: Hinstance) -> Result<(), Halt> {
        self.modules.silence(base)
    }

    fn search_exe_dir(&mut self, searched: bool) {
        self.unsearched = !searched;
    }

    fn present_known(&self) -> bool {
        true
    }

    fn count(&mut self, base: Hinstance, counting: Counting) -> Result<(), Halt> {
        self.modules.count(base, counting)
    }

    fn release(&mut self, base: Hinstance) -> Result<Leaving, Halt> {
        self.modules.release(base)
    }

    fn ledger(&self) -> &Ledger {
        &self.ledger
    }

    fn ledger_mut(&mut self) -> &mut Ledger {
        &mut self.ledger
    }

    fn deeds(&self) -> Deeds {
        Deeds::default()
    }

    fn beside_exe(&self, wanted: &str) -> bool {
        self.libraries.iter().enumerate().any(|(index, library)| library.home == Home::Beside && name(index) == wanted)
    }

    fn served(&self, stem: &str) -> bool {
        ["version", "comctl32", "user32"].contains(&stem)
    }

    fn runtime(&self, _: &str) -> bool {
        false
    }

    fn table_runtime(&self, _: &str) -> bool {
        false
    }

    fn left_rule(&self, _: &str) -> Option<Left> {
        None
    }

    fn page(&mut self, stem: &str) -> Result<Hinstance, Halt> {
        if self.ledger.page(stem).is_none() {
            let page = Hinstance(u32::try_from(stem.len()).unwrap().saturating_mul(0x1000).saturating_add(0x7000_0000));
            self.ledger.place(stem, page);
        }
        self.ledger.page(stem).ok_or(state("置いたページが無い"))
    }

    fn hold_data(&mut self, data: DataFile) -> Result<Option<u32>, Halt> {
        let base = u32::try_from(self.data.len()).unwrap().saturating_mul(0x1_0000).saturating_add(0x5000_0000);
        self.data.insert(base, data.exclusive);
        Ok(Some(base))
    }

    fn drop_data(&mut self, base: Hinstance) -> Result<bool, Halt> {
        Ok(self.data.remove(&base.0).is_some())
    }

    fn leave(&mut self) -> Result<(), Halt> {
        self.depth = self.depth.checked_sub(1).ok_or(state("持っていない錠から出た"))?;
        Ok(())
    }
}
