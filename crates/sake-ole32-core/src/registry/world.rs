//! ole32 の処理の関数を、参照の数を数えるオブジェクトの居る小さなプロセスで動かす模型。

use core::num::NonZeroU32;

use kome::{InstanceId, ThreadId};
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Answer, KeepError, Operation, Step};
use sake_winapi::word::Word;

use super::{Catalog, Done, Errand, Registry};
pub(crate) use sheets::Sheets;
use crate::activate::Aggregation;
use crate::classobj::Classes;
use crate::coinit::calls::Companions;
use crate::coinit::{Apartment, Com, Entered};
use crate::dragdrop::Endpoints;
use crate::errinfo::Errors;
use crate::guid::Clsid;
use crate::marshal::Marshals;
use crate::request::{Request, Told};
use crate::security::Security;

mod sheets;

/// 全てのオブジェクトの関数の表。QueryInterface・AddRef・Release・CreateInstance の番地は 0xA0 から。
const TABLE: u32 = 0x20;
/// オブジェクトの番地。
pub(crate) const OBJECTS: [u32; 4] = [0x40, 0x44, 0x48, 0x4C];
/// GUID を書く場所。
pub(crate) const CLSID: Va = Va::new(0x60);
/// 求める IID を書く場所。
pub(crate) const IID: Va = Va::new(0x70);
/// 出力先。
pub(crate) const OUT: Va = Va::new(0x10);
/// IUnknown の始めの 4 バイト (0) と違う、IMarshal と REGCLS_AGILE の口の始めの 4 バイト。
const REFUSED: [[u8; 4]; 2] = [[3, 0, 0, 0], [0x1F, 0x39, 0x4D, 0x33]];

/// 模型のプロセス。
#[derive(Default)]
pub(crate) struct World {
    pub(crate) memory: BTreeMap<u32, u8>,
    pub(crate) com: Com,
    pub(crate) errors: Errors,
    pub(crate) classes: Classes,
    pub(crate) marshals: Marshals,
    pub(crate) drops: Endpoints,
    security: Security,
    loads: Loads,
    /// 葉の DLL のクラス。
    pub(crate) leaf: Leaf,
    /// ole32 の流れ。
    pub(crate) sheets: Sheets,
    /// AddRef (と口の受け渡し) から Release を引いた数。
    pub(crate) counts: BTreeMap<u32, i64>,
    /// 呼んだスレッドの最後のエラー。
    pub(crate) error: Option<u32>,
}

/// 測っていない読み込みの数。
#[derive(Default)]
struct Loads(u32);

impl Companions for Loads {
    fn entered(&mut self, _: Apartment) {}

    fn unmeasured(&mut self) {
        self.0 = self.0.saturating_add(1);
    }
}

/// 葉の DLL のクラスは一つだけ。
#[derive(Default)]
pub(crate) struct Leaf(pub(crate) Option<(Clsid, Aggregation)>);

impl Catalog for Leaf {
    fn aggregation(&self, class: &Clsid) -> Option<Aggregation> {
        self.0.filter(|(id, _)| id == class).map(|(_, aggregation)| aggregation)
    }
}

/// 呼ぶスレッド。
pub(crate) fn thread() -> ThreadId {
    ThreadId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

impl World {
    /// 一本のアパートメントに一度入ったスレッドの居るプロセス。
    pub(crate) fn new() -> Self {
        let mut world = Self { memory: (0..0x80).map(|at| (at, 0)).collect(), ..Self::default() };
        world.com.entered.insert(thread(), Entered { apartment: Apartment::Single, count: NonZeroU32::MIN });
        let mut guest = Guest::sole(&mut world.memory);
        for (at, function) in (TABLE..).step_by(4).zip(0xA0_u32..0xA4) {
            guest.write(Va::new(at), &function.to_le_bytes()).unwrap();
        }
        for object in OBJECTS {
            guest.write(Va::new(object), &TABLE.to_le_bytes()).unwrap();
        }
        world
    }

    /// `at` へ書く。
    pub(crate) fn put(&mut self, at: Va, bytes: &[u8]) {
        Guest::sole(&mut self.memory).write(at, bytes).unwrap();
    }

    /// `at` の語。
    pub(crate) fn word(&mut self, at: Va) -> u32 {
        u32::from_le_bytes(Guest::sole(&mut self.memory).read(at).unwrap())
    }

    pub(crate) fn state(&mut self) -> Registry<'_> {
        Registry {
            guest: Guest::sole(&mut self.memory),
            word: Word::Narrow,
            com: &mut self.com,
            errors: &mut self.errors,
            classes: &mut self.classes,
            marshals: &mut self.marshals,
            drops: &mut self.drops,
            security: &mut self.security,
            companions: &mut self.loads,
            catalog: &self.leaf,
            streams: &self.sheets,
            wmi_idle: true,
            thread: thread(),
        }
    }

    /// `object` の参照の数を `by` だけ変える。
    pub(crate) fn count(&mut self, object: u32, by: i64) {
        let count = self.counts.entry(object).or_default();
        *count = count.saturating_add(by);
    }

    /// 参照の数の残るオブジェクトと、その数。
    pub(crate) fn held(&self) -> Vec<(u32, i64)> {
        self.counts.iter().filter(|(_, count)| **count != 0).map(|(object, count)| (*object, *count)).collect()
    }

    /// オブジェクトの関数を呼ぶ。口は自分自身で、IMarshal と REGCLS_AGILE の口は断る。CreateInstance は最後のオブジェクトを渡す。
    fn call(&mut self, Invoke { target, args }: Invoke) -> Returned {
        let mut blocks: Vec<Vec<u8>> = args.iter().filter_map(|arg| if let Argument::Block(block) = arg { Some(block.clone()) } else { None }).collect();
        let Some(&Argument::Value(object)) = args.first() else { panic!("オブジェクトの無い呼び出し") };
        let value = match target {
            0xA0 if blocks.first().is_some_and(|iid| REFUSED.iter().any(|refused| iid.starts_with(refused))) => 0x8000_4002,
            0xA0 => {
                self.count(object, 1);
                match (blocks.get_mut(1), args.get(2)) {
                    (Some(block), _) => *block = object.to_le_bytes().to_vec(),
                    (None, Some(&Argument::Value(out))) => self.put(Va::new(out), &object.to_le_bytes()),
                    (None, _) => panic!("出力先の無い QueryInterface"),
                }
                0
            }
            0xA1 => {
                self.count(object, 1);
                2
            }
            0xA2 => {
                self.count(object, -1);
                1
            }
            0xA3 => {
                let [_, _, _, made] = OBJECTS;
                let Some(&Argument::Value(out)) = args.get(3) else { panic!("出力先の無い CreateInstance") };
                self.count(made, 1);
                self.put(Va::new(out), &made.to_le_bytes());
                0
            }
            _ => panic!("表に無い関数"),
        };
        Returned { value, blocks }
    }

    /// どの行からも運べる頼みを済ませる。
    pub(crate) fn plain(&mut self, request: Request) -> Told {
        match request {
            Request::Error(KeepError(error)) => {
                self.error = Some(error);
                Told::Kept
            }
            Request::Call(invoke) => Told::Returned(self.call(invoke)),
        }
    }

    /// 葉の DLL や部品にも及ぶ頼みを済ませる。作り手は IID の始めの 1 バイトが 0 なら最後のオブジェクトを作る。
    pub(crate) fn errand(&mut self, errand: Errand) -> Done {
        match errand {
            Errand::Plain(request) => Done::Plain(self.plain(request)),
            Errand::Unload { .. } => Done::Unloaded { automation: false },
            Errand::Make { iid: [0, ..], .. } => {
                let [_, _, _, made] = OBJECTS;
                self.count(made, 1);
                Done::Made(Some(made))
            }
            Errand::Make { .. } => Done::Made(None),
            Errand::Stream(ask) => Done::Stream(self.sheets.serve(ask)),
            Errand::Load(_) => panic!("模型に部品は無い"),
        }
    }

    /// 関数 `O` を答えまで進める。
    pub(crate) fn run<O>(&mut self, args: O::Args, carry: fn(&mut Self, O::Ask) -> <O::Ask as sake_winapi::step::Ask>::Reply) -> Answer
    where
        O: for<'a> Operation<State<'a> = Registry<'a>>,
    {
        let mut step = O::start(self.state(), args).unwrap();
        loop {
            match step {
                Step::Done(answer) => {
                    if let Some(error) = answer.error {
                        self.error = Some(error.number());
                    }
                    return answer;
                }
                Step::Ask(ask, next) => {
                    let reply = carry(self, ask);
                    step = O::resume(self.state(), next, reply).unwrap();
                }
            }
        }
    }
}
