//! プロセスとスレッドの CPU の割り当て (kernel32 の `OpenProcess`・`GetProcessAffinityMask`・`SetProcessAffinityMask`・
//! `SetThreadAffinityMask`・`SetThreadIdealProcessor`)。
//!
//! 吉里吉里2 は起動の初めに自分のプロセスを PROCESS_QUERY_INFORMATION で開いて割り当てを問い、止めて作った
//! スレッドを最初の CPU に固めてから動かす。sake が見せる CPU は、Windows 実機 (CI の windows-2025) と同じ 4 つ
//! (guest/affinity.golden の `ask.pseudo`)。スレッドの進め方は割り当てで変わらないので、マスクと望みの CPU
//! ([`Placement`]) は覚えて返すだけ。
//! 開けるプロセスは自分だけ。

use crate::win::portable::WordOut;
use sake_save::Save;
use crate::win::args::{AccessMask, Bool32, Number, ProcessNumber};
use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, CURRENT_THREAD, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object, ThreadRef};
use crate::win::kernel32::settings::{Held, granted};
use crate::win::kernel32::priority::{Aimed, QUERY_ANY, SET_ANY, aimed};
use crate::win::kernel32::whom::{Right, target_of};
use crate::win::{Reply, state};
use crate::end::End;
use kome::Resource;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// CPU の割り当ての関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "OpenProcess", portable open_process),
    api!(Kernel32, "GetProcessAffinityMask", portable get_process_affinity_mask),
    api!(Kernel32, "SetProcessAffinityMask", set_process_affinity_mask),
    api!(Kernel32, "SetThreadAffinityMask", set_thread_affinity_mask),
    api!(Kernel32, "SetThreadIdealProcessor", set_thread_ideal_processor),
];

/// プロセスとシステムの CPU のマスク (Windows 実機の 4 つの CPU。guest/affinity.golden の `ask.pseudo` の process と system)。
pub const PROCESSORS: u32 = 0xF;

/// 望みの CPU の番号として受け入れる最大 (MAXIMUM_PROCESSORS。変えずに問うだけの番号)。
const MAXIMUM_PROCESSORS: u32 = 64;

/// 走らせてよい CPU の、0 でないマスク ([`Mask::of`] と [`Mask::shared`] だけが作る)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent, valid = |mask: &Mask| Mask::of(mask.value()).is_some())]
pub(in crate::win) struct Mask(u8);

impl Mask {
    /// 見せる CPU の全て。
    const ALL: Mask = Mask(0xF);

    /// ゲストの値 `value` のマスク。
    ///
    /// # 契約
    /// - 拒む: 0 か [`PROCESSORS`] の外のビットを含めば `None`
    /// - 後: `value` のビットのマスク @kani(affinity_placement)
    ///
    /// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
    const fn of(value: u32) -> Option<Mask> {
        if value == 0 || value & !PROCESSORS != 0 {
            return None;
        }
        let [narrowed, _, _, _] = value.to_le_bytes();
        Some(Mask(narrowed))
    }

    /// `other` と共に持つ CPU のマスク。
    ///
    /// # 契約
    /// - 拒む: 共に持つ CPU が無ければ `None`
    /// - 後: 両方に立つビットだけのマスク @kani(affinity_placement)
    ///
    /// 篩型で絞らない: どのマスクでも (重ねるだけ)
    const fn shared(self, other: Mask) -> Option<Mask> {
        if self.0 & other.0 == 0 { None } else { Some(Mask(self.0 & other.0)) }
    }

    /// ゲストに見せる値。
    ///
    /// # 契約
    /// - 後: マスクのビットの値 @kani(affinity_placement)
    ///
    /// 篩型で絞らない: どのマスクでも (広げるだけ)
    const fn value(self) -> u32 {
        u32::from_le_bytes([self.0, 0, 0, 0])
    }
}

const _: () = assert!(Mask::ALL.value() == PROCESSORS);

/// スレッドを走らせる CPU: 割り当てのマスクと、その中の望みの CPU。
///
/// 望みの CPU はいつもマスクの中にある。欄は private で、[`Placement::confine`] と [`Placement::prefer`] だけが変える。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::win) struct Placement {
    /// 走らせてよい CPU。
    #[save(1)]
    mask: Mask,
    /// 望みの CPU の番号。
    #[save(2)]
    ideal: u8,
}

impl Placement {
    /// 作ったばかりのスレッド: どの CPU でもよく、望みは最初の CPU (Windows は順に割り当て、実行ごとに変わる)。
    pub(in crate::win) const START: Placement = Placement { mask: Mask::ALL, ideal: 0 };

    /// マスクを `mask` にして、前のマスクを返す。
    ///
    /// # 契約
    /// - 後: 前のマスクを返して `mask` を覚える。望みの CPU は、マスクの中にあれば変えず、外れれば [`Placement::nearest`] に移す (guest/idealmove.golden) @kani(affinity_placement)
    /// - 変える: self
    pub(in crate::win) const fn confine(&mut self, mask: Mask) -> Mask {
        let previous = self.mask;
        self.mask = mask;
        self.ideal = self.nearest();
        previous
    }

    /// 走らせてよい CPU。
    ///
    /// # 契約
    /// - 後: 最後に [`Placement::confine`] で置いたマスク @kani(affinity_placement)
    pub(in crate::win) const fn mask(self) -> Mask {
        self.mask
    }

    /// 望みの CPU を `processor` にして、前の望みの CPU を返す。
    ///
    /// # 契約
    /// - 拒む: [`MAXIMUM_PROCESSORS`] を超える番号は `None` (何も変えない)
    /// - 後: 前の望みの CPU を返す。`processor` がマスクの中の CPU ならそれを望みの CPU にし、他は変えない (guest/idealproc.golden) @kani(affinity_placement)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<u32>)]
    const fn prefer(&mut self, processor: u32) -> Option<u32> {
        if processor > MAXIMUM_PROCESSORS {
            return None;
        }
        let previous = self.ideal;
        let [asked, _, _, _] = processor.to_le_bytes();
        if self.allows(asked) {
            self.ideal = asked;
        }
        Some(u32::from_le_bytes([previous, 0, 0, 0]))
    }

    /// マスクの中で望みの CPU に最も近い CPU。
    ///
    /// # 契約
    /// - 後: 望みの CPU がマスクの中にあればそれ、外れれば、0 は 2・1・3、1 は 3・0・2、2 は 1・3・0、3 は 0・2・1 の順で初めにマスクに入る CPU (guest/idealmove.golden) @kani(affinity_placement)
    ///
    /// 篩型で絞らない: どの割り当てでも
    const fn nearest(self) -> u8 {
        let [first, second, third] = match self.ideal {
            0 => [2, 1, 3],
            1 => [3, 0, 2],
            2 => [1, 3, 0],
            _ => [0, 2, 1],
        };
        if self.allows(self.ideal) {
            self.ideal
        } else if self.allows(first) {
            first
        } else if self.allows(second) {
            second
        } else {
            third
        }
    }

    /// マスクが `processor` を含むか。
    ///
    /// # 契約
    /// - 後: `processor` 番目のビットがマスクに立っていれば真 (マスクの幅の外の番号は偽) @kani(affinity_placement)
    ///
    /// 篩型で絞らない: 番号はどの値でも (幅の外は偽)
    const fn allows(self, processor: u8) -> bool {
        processor < 8 && (self.mask.0 >> (processor & 7)) & 1 == 1
    }
}

/// プロセスの権利のすべて (PROCESS_ALL_ACCESS)。
pub const ALL_ACCESS: u32 = 0x001F_FFFF;

/// # 契約
/// - 拒む: PROCESS_ALL_ACCESS の外の権利と、スレッドの ID を渡されたら `Unsupported`。ハンドルが尽きれば `Limit`
/// - 後: 自分のプロセスの ID (下位 2 ビットは見ない) なら (継承の指定に関わらず) 権利を覚えたハンドルを返し、最後のエラーを変えない。権利が 0 なら ERROR_ACCESS_DENIED、他の ID (0 を含む) は ERROR_INVALID_PARAMETER で NULL (guest/affinity.golden、guest/othermem.golden の handle) @test(the_affinity_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (AccessMask, Bool32, ProcessNumber)) -> Result<Reply, End>)]
fn open_process(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, id): (AccessMask, Bool32, ProcessNumber)) -> Result<Reply, End> {
    const API: &str = "OpenProcess";
    if access.0 & !ALL_ACCESS != 0 {
        return Err(unsupported(API, Kernel32Case::RightsBeyondAllAccess));
    }
    if access.0 == 0 {
        return ctx.fail(WinError::ACCESS_DENIED, 0);
    }
    let id = super::identity::numbered(id.0);
    if ctx.core().threads.values().any(|thread| thread.id == id) {
        return Err(unsupported(API, Kernel32Case::ThreadId));
    }
    if id != ctx.core().pid {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let handle = ctx.parts().1.handles.insert(Object::Process(access.0)).ok_or(End::Limit(Resource::HostMemory))?;
    ctx.parts().1.handles.set_inherited(handle, inherit.0 != 0);
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 拒む: PROCESS_QUERY_INFORMATION の無いプロセスのハンドル、レジストリのキーのハンドル、書けない出力先なら `Unsupported`
/// - 後: 現在のプロセスの疑似ハンドル・開いたプロセス・子のプロセス (終わったものも) のハンドルなら、プロセスのマスクとシステムのマスク ([`PROCESSORS`]) を書いて TRUE で最後のエラーを変えない。他のハンドル (スレッドの疑似ハンドル・閉じたハンドルを含む) は ERROR_INVALID_HANDLE で FALSE、出力先は書かない (guest/affinity.golden) @test(the_affinity_scenario_translated_matches_windows) @test(sake::guests termproc::the_default_host_matches_windows) @test(sake::guests kernmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 一つ目のマスクを書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, WordOut, WordOut)) -> Result<Reply, End>)]
fn get_process_affinity_mask(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, process_out, system_out): (Handle, WordOut, WordOut)) -> Result<Reply, End> {
    const API: &str = "GetProcessAffinityMask";
    let process = match target_of(ctx, API, handle.0, Right::Query)? {
        Ok(target) => target.process(ctx),
        Err(error) => return ctx.fail(error, FALSE),
    };
    let mask = ctx.process_affinity(process)?.value();
    abi::write_bytes(ctx.process(), ctx.env(), process_out.at(), &process_out.encoded(mask))
        .and_then(|()| abi::write_bytes(ctx.process(), ctx.env(), system_out.at(), &system_out.encoded(PROCESSORS)))
        .or_unsupported(API, Kernel32Case::UnwritableOut)?;
    Ok(Reply::Return(TRUE))
}

/// THREAD_SET_INFORMATION。
const SET_INFORMATION_THREAD: u32 = 0x20;

/// # 契約
/// - 拒む: レジストリのキーのハンドルなら `Unsupported`、状態の無いプロセスなら内部の不変条件の違反
/// - 後: 0 のマスクは ERROR_INVALID_PARAMETER、プロセスでないハンドルは ERROR_INVALID_HANDLE、PROCESS_SET_INFORMATION の無いハンドルは ERROR_ACCESS_DENIED、[`PROCESSORS`] の外のビットを含むマスクは ERROR_INVALID_PARAMETER、終わった子は ERROR_ACCESS_DENIED の順に調べて FALSE で何も変えない。他はプロセスと全てのスレッドのマスクを `mask` にして TRUE で、最後のエラーを変えない @test(sake::guests termproc::the_default_host_matches_windows) @test(sake::guests kernmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Number)) -> Result<Reply, End>)]
fn set_process_affinity_mask(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, mask): (Handle, Number)) -> Result<Reply, End> {
    if mask.0 == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let process = match target_of(ctx, "SetProcessAffinityMask", handle.0, Right::Set)? {
        Ok(target) => target.process(ctx),
        Err(error) => return ctx.fail(error, FALSE),
    };
    let Some(mask) = Mask::of(mask.0) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    if process != ctx.process() && ctx.process_exit_code(process)?.is_some() {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    ctx.confine_process(process, mask)?;
    Ok(Reply::Return(TRUE))
}

/// ハンドル `handle` がスレッドに持つ権利。
///
/// # 契約
/// - 後: スレッドのハンドルならそれを開いた権利、他 (疑似ハンドルを含む) は全ての権利 (スレッドでないハンドルは [`aimed`] が分ける) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn access_of(ctx: &Ctx<'_, '_, Kernel32>, handle: u32) -> u32 {
    match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Thread(thread)) => thread.access,
        _ => ThreadRef::ALL_ACCESS,
    }
}

/// # 契約
/// - 拒む: 終わったスレッド、現在のプロセスの疑似ハンドル、レジストリのキーのハンドルなら `Unsupported`。スレッドの状態が無ければ内部の不変条件の違反
/// - 後: 動いているスレッド (止まっているもの・自分の疑似ハンドルを含む) に [`PROCESSORS`] の中でプロセスのマスクと重なるマスクなら、前のマスク (始めはプロセスのマスク) を返して重なる部分を覚え、最後のエラーを変えない。0・外のビットを含むマスク・プロセスのマスクと重ならないマスクは ERROR_INVALID_PARAMETER で 0 (マスクは変えない)。スレッドでないハンドルは、マスクに関わらず ERROR_INVALID_HANDLE で 0。前のマスクを問う権利 (THREAD_QUERY_INFORMATION か THREAD_QUERY_LIMITED_INFORMATION) が無ければマスクより先に、置く権利 (THREAD_SET_INFORMATION か THREAD_SET_LIMITED_INFORMATION) が無ければマスクの後に ERROR_ACCESS_DENIED で 0 (guest/affinity.golden、guest/procthr.golden の rights) @test(the_affinity_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Number)) -> Result<Reply, End>)]
fn set_thread_affinity_mask(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, mask): (Handle, Number)) -> Result<Reply, End> {
    const API: &str = "SetThreadAffinityMask";
    let access = access_of(ctx, handle.0);
    match aimed(ctx, API, handle, 0)? {
        Aimed::Live(thread) => {
            // 前のマスクを問う権利、マスク、置く権利の順に調べる。
            if let Err(error) = granted(Held(access), QUERY_ANY) {
                return ctx.fail(error, 0);
            }
            let id = ctx.core().threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.id;
            let whole = ctx.core().records.fresh().mask();
            let Some(mask) = Mask::of(mask.0).and_then(|mask| mask.shared(whole)) else { return ctx.fail(WinError::INVALID_PARAMETER, 0) };
            if let Err(error) = granted(Held(access), SET_ANY) {
                return ctx.fail(error, 0);
            }
            let placement = ctx.parts().1.records.placement(id).ok_or(state("動いているスレッドに記録が無い"))?;
            Ok(Reply::Return(placement.confine(mask).value()))
        }
        Aimed::Exited => Err(unsupported(API, Kernel32Case::EndedThread)),
        Aimed::Forbidden => ctx.fail(WinError::ACCESS_DENIED, 0),
        Aimed::NotThread => ctx.fail(WinError::INVALID_HANDLE, 0),
    }
}

/// # 契約
/// - 拒む: レジストリのキーか子のプロセスのスレッドのハンドルなら `Unsupported`。スレッドの記録が無ければ内部の不変条件の違反
/// - 後: スレッド (止まっているもの・終わったもの・自分の疑似ハンドルを含む) なら、前の望みの CPU を返して最後のエラーを変えない。割り当てのマスクの中の番号なら覚え、他の 64 までの番号は問うだけ。64 を超える番号は、ハンドルに関わらず ERROR_INVALID_PARAMETER で 0xFFFFFFFF。スレッドでないハンドル (現在のプロセスの疑似ハンドルを含む) は ERROR_INVALID_HANDLE、THREAD_SET_INFORMATION の無いハンドルは ERROR_ACCESS_DENIED で 0xFFFFFFFF (guest/idealproc.golden、guest/procthr.golden の rights) @test(sake::guests idealproc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Number)) -> Result<Reply, End>)]
fn set_thread_ideal_processor(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, processor): (Handle, Number)) -> Result<Reply, End> {
    const API: &str = "SetThreadIdealProcessor";
    if processor.0 > MAXIMUM_PROCESSORS {
        return ctx.fail(WinError::INVALID_PARAMETER, u32::MAX);
    }
    let id = if handle.0 == CURRENT_THREAD {
        let thread = ctx.thread();
        ctx.core().threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.id
    } else {
        match ctx.core().handles.get(handle) {
            Some(Object::Thread(thread)) => match granted(Held(thread.access), SET_INFORMATION_THREAD) {
                Ok(()) => thread.id,
                Err(error) => return ctx.fail(error, u32::MAX),
            },
            Some(Object::Key(..) | Object::Desktop | Object::Station) => return Err(unsupported(API, Kernel32Case::RegistryKeyHandle)),
            Some(Object::ChildThread(_)) => return Err(unsupported(API, Kernel32Case::ChildThreadHandle)),
            Some(Object::Event(_) | Object::File(_) | Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::Token(..) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Directory(_) | Object::Change(_) | Object::Port(_)) | None => {
                return ctx.fail(WinError::INVALID_HANDLE, u32::MAX);
            }
        }
    };
    let placement = ctx.parts().1.records.placement(id).ok_or(state("スレッドのハンドルに記録が無い"))?;
    match placement.prefer(processor.0) {
        Some(previous) => Ok(Reply::Return(previous)),
        None => ctx.fail(WinError::INVALID_PARAMETER, u32::MAX),
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::PROCESSORS;

    /// 見せる CPU のマスクは、Windows 実機で問うたマスクと同じ。
    #[test]
    fn processors_are_the_measured_mask() {
        let golden = include_str!("../../../../../guest/affinity.golden");
        let line = golden.lines().find(|line| line.starts_with("ask.pseudo=")).unwrap_or_default();
        let expected = format!("process={PROCESSORS:#010x} system={PROCESSORS:#010x}");
        assert!(line.contains(&expected), "{line}");
    }
}
