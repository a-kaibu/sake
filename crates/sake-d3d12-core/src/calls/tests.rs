//! 処理の関数の性質。区画を作る殻の代わりに、使っていない番地を配る小さな殻で最後まで進める。

use sake_num::guid;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, FeatureLevel};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::create::{Asked, CreateDevice, Replied};
use super::signature::NewBlob;
use super::unknown::Release;
use super::{Discard, Made, NewObject, State};
use crate::object::Runtime;

mod objects;
mod signatures;

/// 読む場所と書く場所と、記述を置く場所。
const IID: u32 = 0x1000;
const OUT: u32 = 0x2000;
const DESC: u32 = 0x1_0000;

/// ID3D12VersionedRootSignatureDeserializer の IID。
const READER: [u8; 16] = guid(0x7F91CE67_090C_4BB7_B78E_ED8FF2E31DA0);

/// 殻の代わり。
struct Shell {
    memory: BTreeMap<u32, u8>,
    runtime: Runtime,
    /// 次に配る番地。
    next: u32,
    /// 配って、まだ返っていない区画とブロック。
    out: Vec<u32>,
}

impl Shell {
    fn new() -> Self {
        let mut shell = Self { memory: BTreeMap::new(), runtime: Runtime::default(), next: 0x10_0000, out: Vec::new() };
        shell.place(OUT, &[0xCC; 16]);
        shell
    }

    fn place(&mut self, base: u32, bytes: &[u8]) {
        for (at, byte) in (base..).zip(bytes) {
            self.memory.insert(at, *byte);
        }
    }

    fn word(&self, base: u32) -> u32 {
        u32::from_le_bytes([0, 1, 2, 3].map(|step| self.memory.get(&base.saturating_add(step)).copied().unwrap_or_default()))
    }

    fn bytes(&self, base: u32, len: usize) -> Vec<u8> {
        (base..).take(len).map(|at| self.memory.get(&at).copied().unwrap_or_default()).collect()
    }

    fn state(&mut self) -> State<'_> {
        State { runtime: &mut self.runtime, guest: Guest::sole(&mut self.memory) }
    }

    /// `len` バイトの書ける番地。
    fn block(&mut self, len: usize) -> u32 {
        let at = self.next;
        self.place(at, &vec![0; len]);
        self.next = self.next.saturating_add(0x1_0000);
        self.out.push(at);
        at
    }

    fn make(&mut self, NewObject { kind, block }: NewObject) -> Made {
        let block = if block == 0 { 0 } else { self.block(sake_num::host_len(block)) };
        let mut faces = [0; 3];
        for (at, _) in faces.iter_mut().zip(kind.faces()) {
            *at = self.block(4);
        }
        Made { faces, block }
    }

    /// 物を作る関数を最後まで進める。
    fn making<O>(&mut self, args: O::Args) -> Result<Answer, Halt>
    where
        O: for<'a> Operation<State<'a> = State<'a>, Ask = NewObject>,
    {
        let mut step = O::start(self.state(), args)?;
        loop {
            match step {
                Step::Done(answer) => return Ok(answer),
                Step::Ask(ask, next) => {
                    let made = self.make(ask);
                    step = O::resume(self.state(), next, made)?;
                }
            }
        }
    }

    /// 直列化を最後まで進める。塊と知らせの文の中身は、配った番地に置く。
    fn writing<O>(&mut self, args: O::Args) -> Result<(Answer, Vec<Vec<u8>>), Halt>
    where
        O: for<'a> Operation<State<'a> = Guest<'a>, Ask = NewBlob>,
    {
        let mut blobs = Vec::new();
        let mut step = O::start(Guest::sole(&mut self.memory), args)?;
        loop {
            match step {
                Step::Done(answer) => return Ok((answer, blobs)),
                Step::Ask(NewBlob(bytes), next) => {
                    let blob = self.block(4);
                    blobs.push(bytes);
                    step = O::resume(Guest::sole(&mut self.memory), next, blob)?;
                }
            }
        }
    }

    /// D3D12CreateDevice を最後まで進める。渡されたアダプターの方法には `replies` の順に答える。
    fn create(&mut self, adapter: u32, level: u32, out: u32, replies: &[(u32, Vec<Vec<u8>>)]) -> Result<Answer, Halt> {
        let mut replies = replies.iter();
        let mut step = CreateDevice::start(self.state(), (ComObject(adapter), FeatureLevel(level), Va::new(IID), Va::new(out)))?;
        loop {
            match step {
                Step::Done(answer) => return Ok(answer),
                Step::Ask(ask, next) => {
                    let reply = match ask {
                        Asked::Make(object) => Replied::Made(self.make(object)),
                        Asked::Call { .. } => replies.next().map(|(result, contents)| Replied::Returned(*result, contents.clone())).ok_or(Halt::Exhausted(kome::Resource::Objects))?,
                    };
                    step = CreateDevice::resume(self.state(), next, reply)?;
                }
            }
        }
    }

    fn release(&mut self, this: u32) -> Result<Answer, Halt> {
        match Release::start(&mut self.runtime, (ComObject(this),))? {
            Step::Done(answer) => Ok(answer),
            Step::Ask(Discard(remains), next) => {
                self.out.retain(|at| !remains.faces.contains(at) && remains.block != Some(*at));
                match Release::resume(&mut self.runtime, next, ())? {
                    Step::Done(answer) => Ok(answer),
                    Step::Ask(..) => Err(Halt::Exhausted(kome::Resource::Objects)),
                }
            }
        }
    }
}

