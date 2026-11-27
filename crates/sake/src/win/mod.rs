//! Windows Personality: Windows の呼び出しと ABI を、kome・サービス・ホストの操作へ対応づける。
//!
//! ここが持つのは、ゲストに見せる番号 (ハンドル、スレッド ID)、スレッドごとの領域の ABI、
//! 呼び出し規約、エラーコード、例外の扱いである。資源の寿命と待機は kome が、ファイルの
//! 内容はサービスとホストが持つ。

pub mod api;
pub mod error;
pub mod handles;
pub mod path;
pub mod vm;

use std::collections::{BTreeMap, BTreeSet};

use kome::{
    AddrWidth, BackingOffset, ExitCode, IoId, IoOutcome, Kernel, MapSource, ObjectId, PageSize, ProcessId,
    ProcessPhase, Prot, Resource, SignalMode, SignalSpec, Start, ThreadId, WaitOutcome,
};
use sake_cpu::exec::MemFault;
use sake_cpu::{Cpu, Reg};

use crate::end::{Broken, End, Exception, Unsupported, or_limit};
use crate::guest::{GRANULE, PAGE, Va, align_up};
use crate::host::{Storage, StorageError, Stream, Transfer};
use crate::load;
use crate::mem::{Backings, Memory};
use crate::pe::{Image, Import, Symbol};
use crate::svc::files::{FileKey, Files};
use error::{
    STATUS_ACCESS_VIOLATION, WAIT_OBJECT_0, WAIT_TIMEOUT, WinError,
};
use handles::{Handle, Handles, Object};

/// 利用者の領域の最初のアドレス (それより下は、無効なポインタを捕まえるために空けておく)。
pub const USER_FIRST: u32 = 0x0001_0000;
/// 利用者が確保できる領域の最後のアドレス。
pub const USER_LAST: u32 = 0x7FEF_FFFF;
/// 実行器から互換層へ出る境界の最初のアドレス。
pub const GATE_FIRST: u32 = 0x7FF0_0000;
/// 境界の最後のアドレス。
pub const GATE_LAST: u32 = 0x7FF0_FFFF;
/// 境界の一つの入口の幅。
const GATE_SLOT: u32 = 16;
/// プロセスとスレッドの環境の領域を置く範囲。
const SYSTEM_FIRST: u32 = 0x7FFA_0000;
const SYSTEM_LAST: u32 = 0x7FFD_FFFF;
/// カーネルと共有する領域。
const SHARED_FIRST: u32 = 0x7FFE_0000;
const SHARED_LAST: u32 = 0x7FFE_0FFF;
/// 実行ファイルがスタックの大きさを指定しないときの大きさ。
const DEFAULT_STACK: u32 = 0x10_0000;
/// 例外ハンドラの列の終わり。
const NO_HANDLER: u32 = 0xFFFF_FFFF;
/// スレッド環境の中の位置。
const TEB_EXCEPTION_LIST: u32 = 0x00;
const TEB_STACK_BASE: u32 = 0x04;
const TEB_STACK_LIMIT: u32 = 0x08;
const TEB_SELF: u32 = 0x18;
const TEB_PROCESS_ID: u32 = 0x20;
const TEB_THREAD_ID: u32 = 0x24;
const TEB_PEB: u32 = 0x30;
const TEB_LAST_ERROR: u32 = 0x34;
/// プロセス環境の中の位置。
const PEB_IMAGE_BASE: u32 = 0x08;
/// ゲストに見せるプロセス ID。
const PROCESS_ID: u32 = 0x1000;

/// ホストへ出す要求の中身。kome の I/O 要求の ID に対応づけて、実行統括が持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outgoing {
    /// 記憶域への要求。
    Storage(Transfer),
    /// コンソールへの出力。
    Console {
        /// 出力先。
        stream: Stream,
        /// 内容。
        data: Vec<u8>,
    },
}

/// 互換層が一度の処理で使う、ランタイムの他の部分。
pub struct Env<'a> {
    /// 共通カーネル。
    pub kernel: &'a mut Kernel,
    /// メモリの内容。
    pub backings: &'a mut Backings,
    /// 記憶域。
    pub storage: &'a mut dyn Storage,
    /// まだホストへ出していない要求の中身。
    pub outgoing: &'a mut BTreeMap<IoId, Outgoing>,
}

impl Env<'_> {
    /// `process` のメモリへアクセスする。経路そのものの障害は実行を止める。
    pub fn mem<R>(&mut self, process: ProcessId, access: impl FnOnce(&mut Memory<'_>) -> R) -> Result<R, End> {
        let mut memory = Memory::new(self.kernel, process, self.backings);
        let result = access(&mut memory);
        match memory.broken() {
            Some(broken) => Err(End::Broken(Broken::Memory(broken))),
            None => Ok(result),
        }
    }

    /// 空いている範囲へ、0 で埋めた内容を持つマッピングを置く。
    pub fn commit(&mut self, process: ProcessId, base: Va, len: u32, prot: Prot) -> Result<Result<(), Resource>, End> {
        let range = base.range(u64::from(len)).ok_or(End::Broken(Broken::State("長さ 0 の確保")))?;
        let backing = match or_limit(self.kernel.create_backing(process, u64::from(len)))? {
            Ok(backing) => backing,
            Err(resource) => return Ok(Err(resource)),
        };
        if self.backings.insert(backing, u64::from(len)).is_err() {
            self.kernel.release_backing(process, backing)?;
            return Ok(Err(Resource::HostMemory));
        }
        let source = MapSource::Backing { backing, offset: BackingOffset::new(0) };
        let mapped = or_limit(self.kernel.map(process, range, source, prot))?;
        // 以後はマッピングだけが実体を生かす。外したときに kome が解放を知らせる。
        self.kernel.release_backing(process, backing)?;
        Ok(mapped.map(|_| ()))
    }

    /// 空いている範囲を、内容の無い予約にする。
    pub fn reserve(&mut self, process: ProcessId, base: Va, len: u64) -> Result<Result<(), Resource>, End> {
        let range = base.range(len).ok_or(End::Broken(Broken::State("長さ 0 の予約")))?;
        Ok(or_limit(self.kernel.map(process, range, MapSource::Reserved, Prot::NONE))?.map(|_| ()))
    }
}

/// 境界の一つの入口が表すもの。
#[derive(Clone, Debug, PartialEq, Eq)]
enum GateTarget {
    /// スレッドの開始関数からの復帰。
    ThreadReturn,
    /// 実装している関数 ([`api::APIS`] の添字)。
    Api(usize),
    /// 実装していない関数。
    Missing { module: String, symbol: String },
}

/// 関数から戻るときに使う、呼び出しの枠。
#[derive(Clone, Copy, Debug)]
struct Frame {
    /// 戻り先。
    ret: u32,
    /// 引数を捨てた後の ESP。
    esp: u32,
}

/// 進行中の転送の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// ゲストへ読み込む。
    Read {
        /// 読み込む先。
        buffer: Va,
    },
    /// ゲストの内容を書き出す。
    Write,
}

/// スレッドが止まっている理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pending {
    /// `WaitForSingleObject` の待機。
    Wait,
    /// 同期の読み書き。
    Transfer {
        /// kome の要求。
        io: IoId,
        /// 向き。
        direction: Direction,
        /// 対象がファイルなら、そのファイル。
        file: Option<FileKey>,
        /// 転送したバイト数を書く場所。
        count: Va,
        /// 終端したときに決まった、ゲストへ返すエラー。
        error: Option<WinError>,
        /// 終端したときに決まった、ゲストの中で起こす例外。
        fault: Option<Exception>,
        /// 終端したか。
        settled: bool,
    },
}

/// 生きているスレッドの状態。
#[derive(Debug)]
struct ThreadState {
    cpu: Cpu,
    id: u32,
    teb: Va,
    stack: Va,
    stack_len: u32,
    /// 同期の読み書きの終端を知らせる資源。
    io_done: ObjectId,
    pending: Option<(Pending, Frame)>,
}

/// スレッドの記録。スレッドが終わっても、ハンドルが残る間は終了コードを答える。
#[derive(Debug)]
struct ThreadRecord {
    thread: Option<ThreadId>,
    /// 終了時に数が 1 になる資源。
    exit: ObjectId,
    code: Option<u32>,
    handles: u32,
}

/// 関数の処理の結果。
#[derive(Debug)]
pub enum Reply {
    /// 値を返して呼び出し元へ戻る。
    Return(u32),
    /// スレッドは待機に入った。結果は後で決まる。
    Block(Pending),
    /// スレッドまたはプロセスが終了した。
    Ended,
    /// ゲストの中で例外を起こす。
    Raise(Exception),
}

/// 一つの Windows プロセス。
#[derive(Debug)]
pub struct Windows {
    process: ProcessId,
    gates: Vec<GateTarget>,
    handles: Handles,
    files: Files,
    /// `VirtualAlloc` で確保した領域: 先頭から大きさへ。
    regions: BTreeMap<u32, u32>,
    threads: BTreeMap<ThreadId, ThreadState>,
    records: BTreeMap<u32, ThreadRecord>,
    /// 進行中の同期の読み書き: 要求から、待っているスレッドへ。
    transfers: BTreeMap<IoId, ThreadId>,
    /// 作る途中で取りやめたスレッド。終了の知らせを受けたら忘れる。
    discarded: BTreeSet<ThreadId>,
    next_thread_id: u32,
    peb: Va,
    default_stack: u32,
    std_handles: [Handle; 3],
    exit: Option<u32>,
    exception: Option<Exception>,
}

fn state(what: &'static str) -> End {
    End::Broken(Broken::State(what))
}

/// 待機の結果を、`WaitForSingleObject` の返す値にする。
fn wait_value(outcome: WaitOutcome) -> Result<u32, End> {
    match outcome {
        WaitOutcome::Signaled { index } => WAIT_OBJECT_0.checked_add(index).ok_or(state("待機の対象の位置")),
        WaitOutcome::AllSignaled => Ok(WAIT_OBJECT_0),
        WaitOutcome::TimedOut => Ok(WAIT_TIMEOUT),
        WaitOutcome::Interrupted => Err(state("中断を受け付けない待機が中断された")),
    }
}

/// ゲストのポインタへの読み書きが失敗したときの例外。
fn access_violation(eip: u32, fault: MemFault) -> Exception {
    Exception { code: STATUS_ACCESS_VIOLATION, eip, address: Some(fault.addr) }
}

impl Windows {
    /// プロセスを作り、イメージを配置し、最初のスレッドを実行待ちにする。
    pub fn start(env: &mut Env<'_>, image: &Image) -> Result<Windows, End> {
        let page = PageSize::new(u64::from(PAGE)).ok_or(state("ページの大きさ"))?;
        let (process, _) = env.kernel.create_process(AddrWidth::Bits32, page)?;
        // 利用者が使えない範囲を、内容の無い予約で塞ぐ。
        let blocked = [
            (0, u64::from(USER_FIRST)),
            (GATE_FIRST, u64::from(GATE_LAST - GATE_FIRST) + 1),
            (SHARED_FIRST, u64::from(SHARED_FIRST.wrapping_neg())),
        ];
        for (first, len) in blocked {
            env.reserve(process, Va::new(first), len)?.map_err(End::Limit)?;
        }

        let mut win = Windows {
            process,
            gates: vec![GateTarget::ThreadReturn],
            handles: Handles::default(),
            files: Files::default(),
            regions: BTreeMap::new(),
            threads: BTreeMap::new(),
            records: BTreeMap::new(),
            transfers: BTreeMap::new(),
            discarded: BTreeSet::new(),
            next_thread_id: PROCESS_ID.wrapping_add(4),
            peb: Va::new(0),
            default_stack: if image.stack_reserve == 0 { DEFAULT_STACK } else { image.stack_reserve },
            std_handles: [Handle(0); 3],
            exit: None,
            exception: None,
        };
        let entry = image.entry.ok_or(End::Unsupported(Unsupported::NoEntry))?;
        let base = load::place(env, process, image, |import| win.bind(import))?;

        let peb = win.system_page(env)?.map_err(End::Limit)?;
        env.mem(process, |mem| mem.write_u32(peb.wrapping_add(PEB_IMAGE_BASE), base.get()))?
            .map_err(|_| state("プロセス環境へ書けない"))?;
        win.peb = peb;

        let streams = [Object::ConsoleInput, Object::ConsoleOutput(Stream::Out), Object::ConsoleOutput(Stream::Err)];
        for (slot, object) in win.std_handles.iter_mut().zip(streams) {
            *slot = win.handles.insert(object).ok_or(state("ハンドルの数値"))?;
        }

        let start = base.wrapping_add(entry);
        win.spawn(env, start, peb.get(), win.default_stack)?.map_err(End::Limit)?;
        Ok(win)
    }

    /// このプロセス。
    #[must_use]
    pub const fn process(&self) -> ProcessId {
        self.process
    }

    /// プロセスの終了コード。終了していなければ `None`。
    #[must_use]
    pub const fn exit_code(&self) -> Option<u32> {
        self.exit
    }

    /// プロセスを終わらせた、処理されなかった例外。
    #[must_use]
    pub const fn exception(&self) -> Option<Exception> {
        self.exception
    }

    /// 開いているハンドルの数。
    #[must_use]
    pub fn open_handles(&self) -> usize {
        self.handles.len()
    }

    /// `io` の終端を待っているスレッドがあるか。
    #[must_use]
    pub fn waiting_on(&self, io: IoId) -> bool {
        self.transfers.contains_key(&io)
    }

    /// スレッドの CPU の状態。
    #[must_use]
    pub fn cpu(&self, thread: ThreadId) -> Option<Cpu> {
        self.threads.get(&thread).map(|state| state.cpu)
    }

    /// 実行した後の CPU の状態を保存する。
    pub fn set_cpu(&mut self, thread: ThreadId, cpu: Cpu) -> Result<(), End> {
        self.threads.get_mut(&thread).ok_or(state("実行したスレッドの状態が無い"))?.cpu = cpu;
        Ok(())
    }

    /// import を境界の入口へ結びつけ、そのアドレスを返す。
    fn bind(&mut self, import: &Import) -> Option<u32> {
        let module = import.module.to_ascii_lowercase();
        let module = module.strip_suffix(".dll").unwrap_or(&module);
        let known = match &import.symbol {
            Symbol::Name(name) => api::APIS.iter().position(|spec| spec.module == module && spec.name == name),
            Symbol::Ordinal(_) => None,
        };
        let target = match known {
            Some(index) => GateTarget::Api(index),
            None => GateTarget::Missing {
                module: import.module.clone(),
                symbol: match &import.symbol {
                    Symbol::Name(name) => name.clone(),
                    Symbol::Ordinal(ordinal) => format!("#{ordinal}"),
                },
            },
        };
        let index = match self.gates.iter().position(|gate| *gate == target) {
            Some(index) => index,
            None => {
                self.gates.push(target);
                self.gates.len().checked_sub(1)?
            }
        };
        let offset = u32::try_from(index).ok()?.checked_mul(GATE_SLOT)?;
        GATE_FIRST.checked_add(offset).filter(|addr| *addr <= GATE_LAST)
    }

    /// プロセスとスレッドの環境のための一ページを確保する。
    fn system_page(&mut self, env: &mut Env<'_>) -> Result<Result<Va, Resource>, End> {
        let within = Va::new(SYSTEM_FIRST).range(u64::from(SYSTEM_LAST - SYSTEM_FIRST) + 1).ok_or(state("環境の範囲"))?;
        let page = PageSize::new(u64::from(PAGE)).ok_or(state("ページの大きさ"))?;
        let Some(addr) = env.kernel.find_free(self.process, u64::from(PAGE), page, within)? else {
            return Ok(Err(Resource::Mappings));
        };
        let addr = Va::from_kome(addr).ok_or(state("32 ビットに収まらないアドレス"))?;
        Ok(env.commit(self.process, addr, PAGE, Prot::READ_WRITE)?.map(|()| addr))
    }

    /// 利用者の領域のうち、`len` バイトが入る最も低い空きを探す。
    fn find_user(&self, env: &Env<'_>, len: u32) -> Result<Option<Va>, End> {
        let within = Va::new(USER_FIRST).range(u64::from(USER_LAST - USER_FIRST) + 1).ok_or(state("利用者の範囲"))?;
        let granule = PageSize::new(u64::from(GRANULE)).ok_or(state("確保の粒度"))?;
        let found = env.kernel.find_free(self.process, u64::from(len), granule, within)?;
        found.map(|addr| Va::from_kome(addr).ok_or(state("32 ビットに収まらないアドレス"))).transpose()
    }

    /// マッピングを外す。プロセスが終了処理に入っていれば、kome が既に外している。
    fn unmap(&self, env: &mut Env<'_>, base: Va, len: u32) -> Result<(), End> {
        if env.kernel.process_phase(self.process) == Ok(ProcessPhase::Alive)
            && let Some(range) = base.range(u64::from(len))
        {
            env.kernel.unmap(self.process, range)?;
        }
        Ok(())
    }

    /// スレッドを作り、`start(parameter)` から実行できる状態にする。スレッド ID を返す。
    fn spawn(&mut self, env: &mut Env<'_>, start: Va, parameter: u32, stack: u32) -> Result<Result<u32, Resource>, End> {
        let Some(stack_len) = align_up(stack.max(PAGE), GRANULE) else { return Ok(Err(Resource::BackingBytes)) };
        let Some(stack_base) = self.find_user(env, stack_len)? else { return Ok(Err(Resource::Mappings)) };
        if let Err(resource) = env.commit(self.process, stack_base, stack_len, Prot::READ_WRITE)? {
            return Ok(Err(resource));
        }
        let teb = match self.system_page(env)? {
            Ok(teb) => teb,
            Err(resource) => {
                self.unmap(env, stack_base, stack_len)?;
                return Ok(Err(resource));
            }
        };
        let undo = |win: &Windows, env: &mut Env<'_>| -> Result<(), End> {
            win.unmap(env, stack_base, stack_len)?;
            win.unmap(env, teb, PAGE)
        };
        let spec = SignalSpec::new(SignalMode::Consume, 0, 1);
        let io_done = match or_limit(env.kernel.create_object(self.process, spec))? {
            Ok(object) => object,
            Err(resource) => {
                undo(self, env)?;
                return Ok(Err(resource));
            }
        };
        let (thread, exit) = match or_limit(env.kernel.create_thread(self.process, Start::Ready))? {
            Ok(created) => created,
            Err(resource) => {
                env.kernel.release_object(self.process, io_done)?;
                undo(self, env)?;
                return Ok(Err(resource));
            }
        };
        // 終了通知の資源は、スレッドのハンドルが残る間も答えられるように保持する。
        if let Err(resource) = or_limit(env.kernel.retain_object(self.process, exit))? {
            // まだ一命令も実行していないスレッドを終わらせる。終了の知らせは捨てる。
            env.kernel.terminate_thread(thread, ExitCode::new(0))?;
            self.discarded.insert(thread);
            env.kernel.release_object(self.process, io_done)?;
            undo(self, env)?;
            return Ok(Err(resource));
        }

        let id = self.next_thread_id;
        self.next_thread_id = id.wrapping_add(4);
        let top = stack_base.wrapping_add(stack_len);
        // 開始関数から見て、復帰先 (境界の入口 0) と引数が積んである。
        let esp = top.wrapping_add(16u32.wrapping_neg());
        let fields = [
            (TEB_EXCEPTION_LIST, NO_HANDLER),
            (TEB_STACK_BASE, top.get()),
            (TEB_STACK_LIMIT, stack_base.get()),
            (TEB_SELF, teb.get()),
            (TEB_PROCESS_ID, PROCESS_ID),
            (TEB_THREAD_ID, id),
            (TEB_PEB, self.peb.get()),
            (TEB_LAST_ERROR, 0),
        ];
        env.mem(self.process, |mem| {
            for (offset, value) in fields {
                mem.write_u32(teb.wrapping_add(offset), value)?;
            }
            mem.write_u32(esp, GATE_FIRST)?;
            mem.write_u32(esp.wrapping_add(4), parameter)
        })?
        .map_err(|_| state("新しいスレッドの領域へ書けない"))?;

        let mut cpu = Cpu::new(start.get());
        cpu.set_reg(Reg::Esp, esp.get());
        cpu.fs_base = teb.get();
        self.threads.insert(thread, ThreadState { cpu, id, teb, stack: stack_base, stack_len, io_done, pending: None });
        self.records.insert(id, ThreadRecord { thread: Some(thread), exit, code: None, handles: 0 });
        Ok(Ok(id))
    }

    /// スレッドの最後のエラーコードを書く。
    fn set_last_error(&self, env: &mut Env<'_>, thread: ThreadId, error: WinError) -> Result<(), End> {
        let teb = self.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
        env.mem(self.process, |mem| mem.write_u32(teb.wrapping_add(TEB_LAST_ERROR), error.0))?
            .map_err(|_| state("スレッド環境へ書けない"))
    }

    /// スレッドの最後のエラーコードを読む。
    fn last_error(&self, env: &mut Env<'_>, thread: ThreadId) -> Result<u32, End> {
        let teb = self.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
        env.mem(self.process, |mem| mem.read_u32(teb.wrapping_add(TEB_LAST_ERROR)))?
            .map_err(|_| state("スレッド環境を読めない"))
    }

    /// 失敗として `value` を返す。最後のエラーコードを `error` にする。
    fn fail(&self, env: &mut Env<'_>, thread: ThreadId, error: WinError, value: u32) -> Result<Reply, End> {
        self.set_last_error(env, thread, error)?;
        Ok(Reply::Return(value))
    }

    /// 実行器が境界の `addr` で止まった。関数を処理するか、スレッドを終わらせる。
    pub fn gate(&mut self, env: &mut Env<'_>, thread: ThreadId, addr: u32) -> Result<(), End> {
        let offset = addr.wrapping_sub(GATE_FIRST);
        let target = if offset.is_multiple_of(GATE_SLOT) {
            usize::try_from(offset / GATE_SLOT).ok().and_then(|index| self.gates.get(index)).cloned()
        } else {
            None
        };
        let cpu = self.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        let Some(target) = target else {
            // どの入口でもないアドレスへ飛んだ。そこに命令は無い。
            return self.raise(env, thread, Exception { code: STATUS_ACCESS_VIOLATION, eip: addr, address: Some(addr) });
        };
        let index = match target {
            GateTarget::ThreadReturn => {
                env.kernel.terminate_thread(thread, ExitCode::new(u64::from(cpu.reg(Reg::Eax))))?;
                return Ok(());
            }
            GateTarget::Missing { module, symbol } => {
                return Err(End::Unsupported(Unsupported::Import { module, symbol }));
            }
            GateTarget::Api(index) => index,
        };
        let spec = api::APIS.get(index).ok_or(state("関数の表に無い入口"))?;
        let esp = Va::new(cpu.reg(Reg::Esp));
        let mut args = [0u32; api::MAX_ARGS];
        let count = usize::from(spec.args).min(api::MAX_ARGS);
        let read = env.mem(self.process, |mem| {
            let ret = mem.read_u32(esp)?;
            let mut at = esp;
            for arg in args.iter_mut().take(count) {
                at = at.wrapping_add(4);
                *arg = mem.read_u32(at)?;
            }
            Ok(ret)
        })?;
        let ret = match read {
            Ok(ret) => ret,
            Err(fault) => return self.raise(env, thread, access_violation(addr, fault)),
        };
        let frame = Frame { ret, esp: esp.wrapping_add(u32::from(spec.args).wrapping_mul(4).wrapping_add(4)).get() };
        let call = api::Call { thread, eip: addr, args: args.get(..count).ok_or(state("引数の数"))? };
        match (spec.call)(self, env, &call)? {
            Reply::Return(value) => self.resume(env, thread, frame, value),
            Reply::Block(pending) => {
                self.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.pending = Some((pending, frame));
                Ok(())
            }
            Reply::Ended => Ok(()),
            Reply::Raise(exception) => self.raise(env, thread, exception),
        }
    }

    /// 関数から `value` を返して、スレッドを実行待ちへ戻す。
    fn resume(&mut self, env: &mut Env<'_>, thread: ThreadId, frame: Frame, value: u32) -> Result<(), End> {
        let cpu = &mut self.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        cpu.set_reg(Reg::Eax, value);
        cpu.set_reg(Reg::Esp, frame.esp);
        cpu.eip = frame.ret;
        env.kernel.continue_thread(thread)?;
        Ok(())
    }

    /// ゲストの中で例外が起きた。
    ///
    /// 例外ハンドラが一つも登録されていなければ、Windows と同じく、プロセスを例外の番号で
    /// 終了させる。登録されていれば、ハンドラの呼び出しは対応範囲に無いので実行を止める。
    pub fn raise(&mut self, env: &mut Env<'_>, thread: ThreadId, exception: Exception) -> Result<(), End> {
        if exception.address.is_some_and(|addr| (SHARED_FIRST..=SHARED_LAST).contains(&addr)) {
            return Err(End::Unsupported(Unsupported::SharedUserData(exception)));
        }
        let teb = self.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
        let handlers = env
            .mem(self.process, |mem| mem.read_u32(teb.wrapping_add(TEB_EXCEPTION_LIST)))?
            .map_err(|_| state("スレッド環境を読めない"))?;
        if handlers != NO_HANDLER {
            return Err(End::Unsupported(Unsupported::ExceptionHandler(exception)));
        }
        self.exception = Some(exception);
        env.kernel.exit_process(self.process, ExitCode::new(u64::from(exception.code)))?;
        Ok(())
    }

    /// 登録してあった待機の結果が確定した。
    pub fn wait_done(&mut self, env: &mut Env<'_>, thread: ThreadId, outcome: WaitOutcome) -> Result<(), End> {
        let waiting = self.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.pending.take();
        let (pending, frame) = waiting.ok_or(state("待機していないスレッドへの待機の結果"))?;
        match pending {
            Pending::Wait => self.resume(env, thread, frame, wait_value(outcome)?),
            Pending::Transfer { io, error, fault, settled, file: _, direction: _, count: _ } => {
                if !settled || !matches!(outcome, WaitOutcome::Signaled { .. }) {
                    return Err(state("終端していない読み書きの待機が解けた"));
                }
                env.kernel.release_io(io)?;
                self.transfers.remove(&io);
                if let Some(exception) = fault {
                    return self.raise(env, thread, exception);
                }
                match error {
                    Some(error) => {
                        self.set_last_error(env, thread, error)?;
                        self.resume(env, thread, frame, 0)
                    }
                    None => self.resume(env, thread, frame, 1),
                }
            }
        }
    }

    /// 読み書きの終端結果が確定した。ゲストから見える出力を全て書く。この後で実行統括が
    /// 結果を公開し、待機が解ける。
    pub fn io_settled(&mut self, env: &mut Env<'_>, io: IoId, outcome: IoOutcome, data: &[u8]) -> Result<(), End> {
        let thread = *self.transfers.get(&io).ok_or(state("待つスレッドの無い読み書きが終端した"))?;
        let process = self.process;
        let entry = self.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
        let eip = entry.cpu.eip;
        let Some((Pending::Transfer { direction, file, count, error, fault, settled, io: _ }, _)) = &mut entry.pending else {
            return Err(state("読み書きを待っていないスレッドの要求が終端した"));
        };
        let (transferred, failure) = match outcome {
            IoOutcome::Done { transferred } => (transferred, None),
            IoOutcome::Cancelled { transferred } => (transferred, Some(WinError::OPERATION_ABORTED)),
            IoOutcome::Failed { error: code, transferred } => match StorageError::from_code(code) {
                Some(StorageError::AccessDenied) => (transferred, Some(WinError::ACCESS_DENIED)),
                Some(
                    other @ (StorageError::NotFound
                    | StorageError::PathNotFound
                    | StorageError::IsDirectory
                    | StorageError::AlreadyExists
                    | StorageError::Failed),
                ) => return Err(End::Host(other)),
                None => return Err(state("記憶域が出していない失敗の番号")),
            },
        };
        let mut done = u32::try_from(transferred).map_err(|_| state("32 ビットに収まらない転送量"))?;
        *error = failure;
        if let Direction::Read { buffer } = *direction
            && failure.is_none()
        {
            let bytes = data.get(..crate::guest::host_len(done)).ok_or(state("転送量より短い内容"))?;
            let buffer_written = {
                let mut memory = Memory::new(env.kernel, process, env.backings);
                let written = memory.write(buffer, bytes);
                if let Some(broken) = memory.broken() {
                    return Err(End::Broken(Broken::Memory(broken)));
                }
                written
            };
            if buffer_written.is_err() {
                *error = Some(WinError::NOACCESS);
                done = 0;
            }
        }
        if error.is_some() {
            done = 0;
        }
        let count_written = {
            let mut memory = Memory::new(env.kernel, process, env.backings);
            let written = memory.write_u32(*count, done);
            if let Some(broken) = memory.broken() {
                return Err(End::Broken(Broken::Memory(broken)));
            }
            written
        };
        if let Err(memory_fault) = count_written {
            *fault = Some(access_violation(eip, memory_fault));
        }
        *settled = true;
        if let Some(key) = *file {
            self.files.end(key, u64::from(done), env.storage);
        }
        Ok(())
    }

    /// スレッドが終了した。ゲストに見せていた領域と、スレッドごとの資源を手放す。
    pub fn thread_exited(&mut self, env: &mut Env<'_>, thread: ThreadId, code: ExitCode) -> Result<(), End> {
        if self.discarded.remove(&thread) {
            return Ok(());
        }
        let Some(entry) = self.threads.remove(&thread) else { return Err(state("知らないスレッドが終了した")) };
        if let Some((Pending::Transfer { io, file, settled, .. }, _)) = entry.pending {
            // 読み書きを待ったまま終わった。要求は kome が取消を求め、終端したら回収する。
            self.transfers.remove(&io);
            if let Some(key) = file
                && !settled
            {
                self.files.end(key, 0, env.storage);
            }
        }
        let alive = env.kernel.process_phase(self.process) == Ok(ProcessPhase::Alive);
        if alive {
            self.unmap(env, entry.stack, entry.stack_len)?;
            self.unmap(env, entry.teb, PAGE)?;
            env.kernel.release_object(self.process, entry.io_done)?;
        }
        let record = self.records.get_mut(&entry.id).ok_or(state("スレッドの記録が無い"))?;
        record.thread = None;
        record.code = Some(u32::try_from(code.get() & 0xFFFF_FFFF).map_err(|_| state("終了コード"))?);
        self.sweep_record(env, entry.id)
    }

    /// 終了していてハンドルも無いスレッドの記録を消す。
    fn sweep_record(&mut self, env: &mut Env<'_>, id: u32) -> Result<(), End> {
        let finished = self.records.get(&id).is_some_and(|record| record.thread.is_none() && record.handles == 0);
        if finished
            && let Some(record) = self.records.remove(&id)
            && env.kernel.process_phase(self.process) == Ok(ProcessPhase::Alive)
        {
            env.kernel.release_object(self.process, record.exit)?;
        }
        Ok(())
    }

    /// プロセスが終了した。ハンドルを全て閉じる。
    pub fn process_exited(&mut self, env: &mut Env<'_>, code: ExitCode) -> Result<(), End> {
        self.exit = Some(u32::try_from(code.get() & 0xFFFF_FFFF).map_err(|_| state("終了コード"))?);
        self.handles.clear();
        self.files.close_all(env.storage);
        self.records.clear();
        self.regions.clear();
        self.transfers.clear();
        if self.threads.is_empty() { Ok(()) } else { Err(state("スレッドを残してプロセスが終了した")) }
    }
}
