//! 開くパネルと保存のパネル、`NSURL`、道を返す関数と配列の呼び出し。パネルの状態と選び方は sake-mac-core の
//! `appkit::views` が持つ。

use sake_core::host::{Clock, Console};
use sake_files::Path;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::appkit::library::{Class, FileMethod};
use sake_mac_core::appkit::views::{Filing, Purpose};
use sake_mac_core::foundation::string;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{app, argument, receiver, yes};
use crate::calls::{Messaging, Service, Stop};

/// 利用者のディレクトリ。
const HOME: &str = "/Users/sake";

/// `arrayWithObjects:` の引数の数の上限。
const ARGUMENTS_MOST: u64 = 1024;

/// パネルと道の、オブジェクトの状態。
#[derive(Clone, Debug, Default)]
pub(super) struct Filings {
    /// パネルのオブジェクトから、設定と選んだもの。
    pub(super) panels: BTreeMap<u64, Filing>,
    /// `NSURL` のオブジェクトから、道。
    urls: BTreeMap<u64, Vec<u8>>,
    /// 中のオブジェクトを持ち続ける配列。
    holding: Vec<u64>,
}

impl Filings {
    /// 解放するオブジェクト `at` の状態を捨てる。中のオブジェクトを持っていた配列なら `true`。
    pub(super) fn forget(&mut self, at: u64) -> bool {
        self.panels.remove(&at);
        self.urls.remove(&at);
        let held = self.holding.len();
        self.holding.retain(|&array| array != at);
        self.holding.len() < held
    }
}

/// `NSSearchPathDirectory` の番号の、利用者のディレクトリの名前。
const fn directory_name(directory: u64) -> Option<&'static str> {
    match directory {
        9 => Some("Documents"),
        12 => Some("Desktop"),
        15 => Some("Downloads"),
        _ => None,
    }
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// パネル、`NSURL`、配列、道の関数の呼び出し。
    pub(super) fn files_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: FileMethod) -> Result<(), Stop> {
        let (this, value) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        let answer = match method {
            FileMethod::SavePanel => self.new_panel(messaging, this, Class::SavePanel)?,
            FileMethod::OpenPanel => self.new_panel(messaging, this, Class::OpenPanel)?,
            FileMethod::SetCanCreate => {
                self.filing(messaging, this)?.can_create = yes(value);
                0
            }
            FileMethod::CanCreate => u64::from(self.filing(messaging, this)?.can_create),
            FileMethod::SetFiles => {
                self.filing(messaging, this)?.choosing.files = yes(value);
                0
            }
            FileMethod::SetDirectories => {
                self.filing(messaging, this)?.choosing.directories = yes(value);
                0
            }
            FileMethod::SetMultiple => {
                self.filing(messaging, this)?.choosing.multiple = yes(value);
                0
            }
            FileMethod::Files => u64::from(self.filing(messaging, this)?.choosing.files),
            FileMethod::Directories => u64::from(self.filing(messaging, this)?.choosing.directories),
            FileMethod::Multiple => u64::from(self.filing(messaging, this)?.choosing.multiple),
            FileMethod::SetTypes => {
                // (nil は、何でも選べる)
                let listed = if value == 0 { Vec::new() } else { app(messaging)?.arrays.get(&value).cloned().ok_or_else(argument)? };
                let mut types = Vec::new();
                for text in listed {
                    types.push(string::utf8(&self.units(messaging, text)?).ok_or_else(argument)?);
                }
                self.filing(messaging, this)?.types = types;
                0
            }
            FileMethod::SetDirectory => {
                let path = if value == 0 { None } else { Some(app(messaging)?.filings.urls.get(&value).cloned().ok_or_else(argument)?) };
                self.filing(messaging, this)?.directory = path;
                0
            }
            FileMethod::SetName => {
                let name = self.units(messaging, value)?;
                self.filing(messaging, this)?.name = name;
                0
            }
            FileMethod::Name => {
                let name = self.filing(messaging, this)?.name.clone();
                let state = app(messaging)?;
                let shown = state.screen.browser.as_ref().is_some_and(|browser| browser.parts.window == this);
                let name = if shown { state.screen.typed_name() } else { name };
                self.made(messaging, name)?
            }
            FileMethod::Url => {
                let first = self.filing(messaging, this)?.chosen.first().cloned();
                match first {
                    Some(path) => self.url(messaging, path)?,
                    None => 0,
                }
            }
            FileMethod::Urls => {
                let chosen = self.filing(messaging, this)?.chosen.clone();
                let mut urls = Vec::new();
                for path in chosen {
                    urls.push(self.url(messaging, path)?);
                }
                self.array(messaging, urls)?
            }
            FileMethod::Path => {
                let path = app(messaging)?.filings.urls.get(&this).cloned().ok_or_else(receiver)?;
                let units = string::from_utf8(&path).ok_or_else(argument)?;
                self.made(messaging, units)?
            }
            FileMethod::FileUrl => {
                let mut path = string::utf8(&self.units(messaging, value)?).ok_or_else(argument)?;
                // (相対の道は、作業ディレクトリからの道になる形を扱わない)
                if !path.starts_with(b"/") {
                    return Err(argument());
                }
                while path.len() > 1 && path.ends_with(b"/") {
                    path.pop();
                }
                self.url(messaging, path)?
            }
            FileMethod::FirstObject => {
                let array = app(messaging)?.arrays.get(&this).ok_or_else(receiver)?;
                array.first().copied().absent(Absent::Empty, 0)
            }
            FileMethod::ArrayWithObjects => {
                let objects = self.listed_objects(cpu)?;
                self.array(messaging, objects)?
            }
            FileMethod::SearchPaths => self.search_paths(messaging, cpu)?,
            FileMethod::RunModal => return self.begin_modal(messaging, this),
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }

    /// `class` の新しいパネル。
    fn new_panel(&mut self, messaging: &mut Messaging, this: u64, class: Class) -> Result<u64, Stop> {
        if this != app(messaging)?.class(class)? {
            return Err(receiver());
        }
        self.instance(messaging, class)
    }

    /// パネル `this` の設定。初めて使うときは、作ったばかりの値。
    pub(super) fn filing<'m>(&mut self, messaging: &'m mut Messaging, this: u64) -> Result<&'m mut Filing, Stop> {
        let isa = self.pointer(this)?;
        let state = app(messaging)?;
        let purpose = if isa == state.class(Class::OpenPanel)? {
            Purpose::Open
        } else if isa == state.class(Class::SavePanel)? {
            Purpose::Save
        } else {
            return Err(receiver());
        };
        Ok(state.filings.panels.entry(this).or_insert_with(|| Filing::new(purpose)))
    }

    /// 道 `path` の `NSURL`。
    fn url(&mut self, messaging: &mut Messaging, path: Vec<u8>) -> Result<u64, Stop> {
        let at = self.instance(messaging, Class::Url)?;
        app(messaging)?.filings.urls.insert(at, path);
        Ok(at)
    }

    /// 中身が `objects` の自動解放する配列。配列は中のオブジェクトを持つ。
    pub(super) fn array(&mut self, messaging: &mut Messaging, objects: Vec<u64>) -> Result<u64, Stop> {
        let at = self.instance(messaging, Class::Array)?;
        for &object in &objects {
            messaging.objects.retain(object);
        }
        let state = app(messaging)?;
        state.arrays.insert(at, objects);
        state.filings.holding.push(at);
        Ok(at)
    }

    /// nil で終わる可変長の引数: RDX、R10 (呼び口で RCX から移した)、R8、R9、続きはスタック。
    fn listed_objects(&mut self, cpu: &Cpu) -> Result<Vec<u64>, Stop> {
        let mut objects = Vec::new();
        for index in 0..ARGUMENTS_MOST {
            let object = match index {
                0 => cpu.reg(Reg::Rdx),
                1 => cpu.reg(Reg::R10),
                2 => cpu.reg(Reg::R8),
                3 => cpu.reg(Reg::R9),
                // (スタックの先頭は戻り先)
                _ => self.pointer(cpu.reg(Reg::Rsp).wrapping_add(index.wrapping_sub(3).wrapping_mul(8)))?,
            };
            if object == 0 {
                return Ok(objects);
            }
            objects.push(object);
        }
        Err(argument())
    }

    /// `NSSearchPathForDirectoriesInDomains(directory, mask, expandTilde)`。利用者のドメインの Desktop・Documents・
    /// Downloads。macOS の利用者には初めからあるディレクトリで、聞かれたときに作る。
    fn search_paths(&mut self, messaging: &mut Messaging, cpu: &Cpu) -> Result<u64, Stop> {
        let (directory, mask, expand) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rsi), yes(cpu.reg(Reg::Rdx)));
        // (`NSUserDomainMask` だけ)
        let name = directory_name(directory).filter(|_| mask == 1).ok_or_else(argument)?;
        self.user_directory(name)?;
        let home = if expand { HOME } else { "~" };
        let text = self.made(messaging, format!("{home}/{name}").encode_utf16().collect())?;
        self.array(messaging, vec![text])
    }

    /// 利用者のディレクトリ `name` を、無ければ作って、その道を返す。
    pub(super) fn user_directory(&mut self, name: &str) -> Result<Vec<u8>, Stop> {
        let path = format!("{HOME}/{name}").into_bytes();
        for at in ["/Users", HOME].map(str::as_bytes).into_iter().chain([path.as_slice()]) {
            if self.files.stat(Path::here(at), true).is_err() {
                self.files.make_directory(Path::here(at), 0o700)?;
            }
        }
        Ok(path)
    }
}
