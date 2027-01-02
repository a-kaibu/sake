//! `-[NSBundle loadNibNamed:owner:topLevelObjects:]` と `NSApplicationMain` の主の nib: 束の nib を読み、することを並べる。進めるのは [`steps`]。
//!
//! 順は本物の macOS の記録 (kikizake の `mac/objc/golden/appkit-nib.stdout`): 接続の順に outlet を入れ、次に `awakeFromNib`
//! (窓はまだ出ていない)、その後で見える窓を出す。

mod steps;

use sake_files::Links;
use std::collections::VecDeque;

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_files::{Kind, Path};
use sake_guestmem::region::Region;
use sake_mac_core::appkit::bundle;
use sake_mac_core::appkit::library::NibMethod;
use sake_mac_core::appkit::nib::{self, Placed, Program, keyed};
use sake_mac_core::foundation::string;
use sake_mac_core::plist;
use sake_nib::{Connection, Interface, Item, Reference};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{app, argument, receiver};
use crate::calls::{Messaging, Service, Stop};
use crate::flags;

/// 一度に読む大きさ。
const BLOCK: usize = 1 << 16;
/// nib のファイルの大きさの上限。
const MOST: usize = 1 << 24;

/// 次にすること。
#[derive(Clone, Debug)]
enum Step {
    /// 自分のクラスの物を `+alloc` する。
    Alloc { class: u64 },
    /// `+alloc` の答えに `-init` を送り、その答えを `id` の物にする。
    Init,
    /// 前の `-init` の答えを `id` の物にする。
    Keep { id: Reference },
    /// 窓・部品・メニューを作って画面に置く。
    Build,
    /// 一つの接続。
    Connect(Connection),
    /// `awakeFromNib`。
    Awake,
}

/// 読み込みの頼み。
#[derive(Clone, Copy)]
struct Asked {
    owner: u64,
    out: u64,
    keeping: bool,
}

/// 読んでいる nib。
#[derive(Clone, Debug)]
pub(super) struct Loading {
    interface: Interface,
    placed: Placed,
    steps: VecDeque<Step>,
    /// 一番上の物の配列を書く所 (無ければ 0)。
    out: u64,
    /// 自分で作る物を、アプリが終わるまで持つ (主の nib)。
    keeping: bool,
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// nib を読み始める。
    pub(super) fn nib_call(&mut self, messaging: &mut Messaging, cpu: &Cpu, method: NibMethod) -> Result<(), Stop> {
        let loading = match method {
            // (RDX が名前、R10 が持ち主、R8 が配列を書く所。nib が無ければ答えは NO)
            NibMethod::Load => {
                let name = string::utf8(&self.units(messaging, cpu.reg(Reg::Rdx))?).and_then(|bytes| String::from_utf8(bytes).ok()).ok_or_else(argument)?;
                let asked = Asked { owner: cpu.reg(Reg::R10), out: cpu.reg(Reg::R8), keeping: false };
                self.loading(messaging, &name, asked)?
            }
            NibMethod::Main => self.main_nib(messaging)?,
        };
        app(messaging)?.loading.push(loading);
        Ok(())
    }

    /// `Info.plist` の主の nib を、アプリを持ち主にして読み始める。nib の名前が無ければ読まない。
    fn main_nib(&mut self, messaging: &mut Messaging) -> Result<Option<Loading>, Stop> {
        // (束でないプログラムの `NSApplicationMain` は測っていない)
        let path = bundle::information(&messaging.shared.path).ok_or_else(argument)?;
        let bytes = self.file_bytes(path)?.ok_or_else(argument)?;
        let information = plist::parse(&bytes).map_err(|_| argument())?;
        let launching = bundle::launching(&information).ok_or_else(argument)?;
        // (`NSApplication` の下のクラスと、storyboard から起動する形は測っていない)
        if launching.principal.as_deref() != Some("NSApplication") || launching.storyboard {
            return Err(argument());
        }
        let Some(name) = launching.nib else { return Ok(None) };
        let owner = app(messaging)?.page.shared;
        // (無い主の nib は測っていない)
        self.loading(messaging, &name, Asked { owner, out: 0, keeping: true })?.map(Some).ok_or_else(argument)
    }

    /// 束の nib `name` を読み、することを並べる。無ければ `None`。
    fn loading(&mut self, messaging: &mut Messaging, name: &str, asked: Asked) -> Result<Option<Loading>, Stop> {
        let Asked { owner, out, keeping } = asked;
        let Some(bytes) = self.nib_bytes(messaging, name)? else { return Ok(None) };
        let archive = keyed::read(&bytes).ok_or_else(argument)?;
        let interface = Interface::read(&archive).map_err(|_| argument())?;
        let mut placed = Placed::default();
        let mut steps = VecDeque::new();
        // (持ち主が nil なら、持ち主への接続は無いのと同じ)
        if owner != 0 {
            placed.0.insert(interface.owner.0, owner);
        }
        if let Some(application) = interface.application {
            let shared = app(messaging)?.page.shared;
            placed.0.insert(application.0, shared);
        }
        for item in &interface.items {
            if let Item::Custom { id, class } = item {
                let class = messaging.runtime.named(class.as_bytes()).ok_or_else(receiver)?;
                steps.extend([Step::Alloc { class }, Step::Init, Step::Keep { id: *id }]);
            }
        }
        steps.push_back(Step::Build);
        steps.extend(interface.connections.iter().cloned().map(Step::Connect));
        steps.push_back(Step::Awake);
        Ok(Some(Loading { interface, placed, steps, out, keeping }))
    }

    /// 束の中の nib のバイト列。無ければ `None`。
    fn nib_bytes(&mut self, messaging: &Messaging, name: &str) -> Result<Option<Vec<u8>>, Stop> {
        for mut path in nib::places(Program(&messaging.shared.path), name) {
            let Ok(found) = self.files.stat(Path::here(&path), Links::Follow) else { continue };
            if matches!(found.kind, Kind::Directory) {
                path.extend_from_slice(b"/keyedobjects.nib");
            }
            return self.file_bytes(path);
        }
        Ok(None)
    }

    /// 道のファイルの中身。無ければ `None`。
    fn file_bytes(&mut self, path: Vec<u8>) -> Result<Option<Vec<u8>>, Stop> {
        if self.files.stat(Path::here(&path), Links::Follow).is_err() {
            return Ok(None);
        }
        let how = flags::opening(0, 0).map_err(|_| argument())?;
        let fd = self.files.open(Path::here(&path), how)?;
        let mut bytes = Vec::new();
        loop {
            let mut block = vec![0; BLOCK];
            let got = self.files.read(fd, &mut block)?;
            if got == 0 {
                break;
            }
            bytes.extend(block.into_iter().take(got));
            if bytes.len() > MOST {
                return Err(argument());
            }
        }
        self.files.close(fd)?;
        Ok(Some(bytes))
    }
}
