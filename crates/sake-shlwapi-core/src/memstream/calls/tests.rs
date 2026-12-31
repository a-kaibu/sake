//! 流れの方法を、バイトの列と位置だけの素朴なファイルと比べる性質。ヒープは、望む大きさの確保を断ることもある模型。

use std::cell::RefCell;
use std::rc::Rc;

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, DataLength, Flags, SeekOrigin};
use sake_winapi::error::WinError;
use sake_winapi::portable::{LargeInteger, StatStgAt, WordOut};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Streams, query_interface, read, seek, stat};
use crate::heap::Heap;
use crate::memstream::held::{Dropped, rest};
use crate::memstream::life::{Create, Release, Twin};
use crate::memstream::resize::{CopyTo, Resized, SetSize, Write};
use crate::memstream::streams::MemStreams;
use crate::memstream::want::{Got, Want};

/// 引数の読み書きに使う番地。
const INPUT: u32 = 0x1000;
const OUTPUT: u32 = 0x2000;
const IID: u32 = 0x3000;

/// ゲストのメモリ・ヒープ・流れの記録。
struct World {
    memory: BTreeMap<u32, u8>,
    streams: MemStreams,
    next: u32,
    /// 伸ばす確保を断る回数の残り。
    refusals: u32,
    /// 直前の確保を断ったか (続けては断らないので、長さちょうどの確保は取れる)。
    refused: bool,
    /// 空けていないブロック。
    blocks: BTreeMap<u32, u32>,
}

impl World {
    fn new(refusals: u32) -> Self {
        let mut memory = BTreeMap::new();
        for at in [INPUT, OUTPUT, IID] {
            memory.extend((at..at.saturating_add(0x800)).map(|at| (at, 0)));
        }
        Self { memory, streams: MemStreams::default(), next: 0x1_0000, refusals, refused: false, blocks: BTreeMap::new() }
    }

    fn view(&mut self) -> Streams<'_> {
        Streams { guest: Guest::sole(&mut self.memory), streams: &mut self.streams }
    }

    fn place(&mut self, at: u32, bytes: &[u8]) {
        self.memory.extend((at..).zip(bytes.iter().copied()));
    }

    fn word(&self, at: u32) -> u32 {
        u32::from_le_bytes(core::array::from_fn(|index| self.memory.get(&at.saturating_add(u32::try_from(index).expect("4 より小さい"))).copied().expect("出力先")))
    }

    fn serve(&mut self, want: Want) -> Got {
        match want {
            Want::Heap(Heap::Block(size)) => {
                self.refused = self.refusals > 0 && size > 64 && !self.refused;
                if self.refused {
                    self.refusals = self.refusals.saturating_sub(1);
                    return Got::Address(None);
                }
                let block = self.next;
                self.next = self.next.saturating_add(size).saturating_add(16);
                self.memory.extend((block..block.saturating_add(size)).map(|at| (at, 0xCC)));
                self.blocks.insert(block, size);
                Got::Address(Some(block))
            }
            Want::Heap(Heap::Return(block)) => {
                assert!(self.blocks.remove(&block).is_some(), "返すのは確保したブロックだけ");
                Got::Address(Some(block))
            }
            // 流れはゼロ埋めの確保もゲストの番地の解放も頼まない。
            Want::Heap(Heap::Zeroed(_) | Heap::Free(_)) => Got::Address(None),
            Want::Open => {
                let at = self.next;
                self.next = at.saturating_add(16);
                Got::Address(Some(at))
            }
            Want::Close(addr) => Got::Address(Some(addr)),
            Want::LoadStreams => Got::Loaded(Some(WinError::FILE_NOT_FOUND)),
        }
    }

    fn run<O>(&mut self, args: O::Args) -> Answer
    where
        O: for<'a> Operation<State<'a> = Streams<'a>, Ask = Want>,
    {
        let mut step = O::start(self.view(), args).expect("受ける呼び出し");
        loop {
            match step {
                Step::Done(answer) => return answer,
                Step::Ask(want, next) => {
                    let got = self.serve(want);
                    step = O::resume(self.view(), next, got).expect("受ける呼び出し");
                }
            }
        }
    }
}

/// 開いている流れと、その素朴なファイル (中身は Clone と分け合う)。
struct Model {
    this: u32,
    file: Rc<RefCell<Vec<u8>>>,
    at: usize,
}

#[derive(Clone, Debug)]
enum Call {
    Read(usize, u32),
    Write(usize, Vec<u8>),
    Seek(usize, u32),
    SetSize(usize, u32),
    CopyTo(usize, usize, u32),
    Twin(usize),
    Release(usize),
    Query(usize),
}

fn call() -> impl Strategy<Value = Call> {
    let at = 0usize..4;
    prop_oneof![
        (at.clone(), 0u32..200).prop_map(|(s, n)| Call::Read(s, n)),
        (at.clone(), prop::collection::vec(any::<u8>(), 0..100)).prop_map(|(s, b)| Call::Write(s, b)),
        (at.clone(), 0u32..200).prop_map(|(s, n)| Call::Seek(s, n)),
        (at.clone(), 0u32..200).prop_map(|(s, n)| Call::SetSize(s, n)),
        (at.clone(), at.clone(), 0u32..200).prop_map(|(a, b, n)| Call::CopyTo(a, b, n)),
        at.clone().prop_map(Call::Twin),
        at.clone().prop_map(Call::Release),
        at.prop_map(Call::Query),
    ]
}

fn size(len: usize) -> u32 {
    u32::try_from(len).expect("小さい数")
}

/// 素朴なファイルの今の位置から `count` バイトまで読む。
fn take(model: &mut Model, count: u32) -> Vec<u8> {
    let file = model.file.borrow();
    let got: Vec<u8> = file.iter().skip(model.at).take(usize::try_from(count).expect("小さい数")).copied().collect();
    model.at = model.at.saturating_add(got.len());
    got
}

/// 素朴なファイルの今の位置に書く。
fn put(model: &mut Model, bytes: &[u8]) {
    let end = model.at.saturating_add(bytes.len());
    if !bytes.is_empty() {
        let mut file = model.file.borrow_mut();
        let len = file.len().max(end);
        file.resize(len, 0);
        file.splice(model.at..end, bytes.iter().copied());
    }
    model.at = end;
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どの順で呼んでも、素朴なファイルと同じバイトを読み、同じ位置と長さを答える。手放した後に残るブロックは無い。
    #[test]
    fn streams_are_shared_growing_files(initial in prop::collection::vec(any::<u8>(), 0..100), refusals in 0u32..3, calls in prop::collection::vec(call(), 0..40)) {
        let mut world = World::new(0);
        world.place(INPUT, &initial);
        let first = world.run::<Create>((Va::new(INPUT), DataLength(size(initial.len()))));
        prop_assert_eq!(first.error, Some(WinError::FILE_NOT_FOUND));
        // 伸ばすときの確保だけを断る (作るときの確保が取れなければ、流れは作れない)。
        world.refusals = refusals;
        let mut open = vec![Model { this: first.value, file: Rc::new(RefCell::new(initial)), at: 0 }];
        for call in calls {
            if open.is_empty() {
                break;
            }
            let many = open.len();
            let pick = |index: usize| index.checked_rem(many).expect("開いた流れがある");
            match call {
                Call::Read(index, count) => {
                    let model = &mut open[pick(index)];
                    let this = ComObject(model.this);
                    let answer = read(world.view(), (this, Va::new(OUTPUT), DataLength(count), Va::new(OUTPUT.saturating_add(0x400)))).expect("読める");
                    let want = take(model, count);
                    prop_assert_eq!(answer.value, u32::from(count != 0 && want.is_empty()));
                    prop_assert_eq!(world.word(OUTPUT.saturating_add(0x400)), size(want.len()));
                    prop_assert!((OUTPUT..).zip(&want).all(|(at, byte)| world.memory.get(&at) == Some(byte)));
                }
                Call::Write(index, bytes) => {
                    let model = &mut open[pick(index)];
                    world.place(INPUT, &bytes);
                    world.run::<Resized<Write>>((ComObject(model.this), Va::new(INPUT), DataLength(size(bytes.len())), Va::new(0)));
                    put(model, &bytes);
                }
                Call::Seek(index, to) => {
                    let model = &mut open[pick(index)];
                    let origin = SeekOrigin(0);
                    let answer = seek(world.view(), (ComObject(model.this), LargeInteger(u64::from(to)), origin, Va::new(OUTPUT))).expect("動かせる");
                    prop_assert_eq!((answer.value, world.word(OUTPUT)), (0, to));
                    model.at = usize::try_from(to).expect("小さい数");
                    // 他の DLL が持つときの読み方も、同じ位置を動かす。
                    let this = ComObject(model.this);
                    prop_assert!(world.streams.position_of(this).expect("記録がある") == Some(to));
                    let want = take(model, u32::MAX);
                    prop_assert_eq!(rest(world.view(), this).expect("読める"), want);
                    world.streams.move_to(this, to).expect("流れである");
                    model.at = usize::try_from(to).expect("小さい数");
                }
                Call::SetSize(index, length) => {
                    let model = &open[pick(index)];
                    world.run::<Resized<SetSize>>((ComObject(model.this), LargeInteger(u64::from(length))));
                    model.file.borrow_mut().resize(usize::try_from(length).expect("小さい数"), 0);
                }
                Call::CopyTo(from, to, count) => {
                    let (from, to) = (pick(from), pick(to));
                    // 自分自身への写しと、長さを越えた位置からの写しは扱わない。
                    if from == to || (count != 0 && open[from].at > open[from].file.borrow().len()) {
                        continue;
                    }
                    let args = (ComObject(open[from].this), Va::new(open[to].this), LargeInteger(u64::from(count)), Va::new(OUTPUT), Va::new(0));
                    world.run::<Resized<CopyTo>>(args);
                    let bytes = take(&mut open[from], count);
                    prop_assert_eq!(world.word(OUTPUT), size(bytes.len()));
                    put(&mut open[to], &bytes);
                }
                Call::Twin(index) => {
                    let model = &open[pick(index)];
                    let (file, at) = (Rc::clone(&model.file), model.at);
                    world.run::<Twin>((ComObject(model.this), WordOut::narrow(Va::new(OUTPUT))));
                    open.push(Model { this: world.word(OUTPUT), file, at });
                }
                Call::Release(index) => {
                    let model = open.remove(pick(index));
                    prop_assert_eq!(world.run::<Release>((ComObject(model.this),)).value, 0);
                    let gone = read(world.view(), (ComObject(model.this), Va::new(OUTPUT), DataLength(1), Va::new(0)));
                    prop_assert!(matches!(gone, Err(Halt::Refused(_))));
                }
                Call::Query(index) => {
                    let this = open[pick(index)].this;
                    world.streams.retain(ComObject(this)).expect("流れである");
                    prop_assert!(world.streams.let_go(ComObject(this)).expect("流れである") == Dropped::Kept(1));
                    world.place(IID, &sake_num::guid(0x0000000C_0000_0000_C000_000000000046));
                    let answer = query_interface(world.view(), (ComObject(this), Va::new(IID), WordOut::narrow(Va::new(OUTPUT)))).expect("知る IID");
                    prop_assert_eq!((answer.value, world.word(OUTPUT)), (0, this));
                    prop_assert_eq!(world.run::<Release>((ComObject(this),)).value, 1);
                }
            }
            for model in &open {
                stat(world.view(), (ComObject(model.this), StatStgAt::narrow(Va::new(OUTPUT)), Flags(0))).expect("流れ");
                prop_assert_eq!(world.word(OUTPUT.saturating_add(8)), size(model.file.borrow().len()));
            }
        }
        for model in &open {
            world.run::<Release>((ComObject(model.this),));
        }
        prop_assert!(world.blocks.is_empty());
    }
}
