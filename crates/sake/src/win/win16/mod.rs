//! 16 ビットの Windows (3.x) のプログラム。
//!
//! 一つのタスクは kome のスレッド一つで、16 ビットの CPU の状態 ([`Task`]) と、32 ビットのスレッドとしての状態
//! ([`super::ThreadState`]) の両方を持つ。プログラムは 16 ビットの形で走り、API の入口で止まると、互換層は引数を広げて
//! 32 ビットの関数を呼ぶ。32 ビットの関数の待ち・呼び戻し・例外は、32 ビットのスレッドと同じ仕組みで動く。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`load`] | NE のイメージをプロセスに置き、タスクを作る |
//! | [`world`] | セレクターをセグメントのレジスタへ読み込む |
//! | [`gate`] | 16 ビットの入口・割り込み・例外で止まった後の処理 |
//! | [`kernel`] | KERNEL の関数 |

use sake_save::Save;
use sake_ordered::BTreeMap;

use kome::ThreadId;
use sake_cpu::segmented::SegCpu;
use sake_cpu::segmented::exec::FarGate;
use sake_win16::names::{Handles, Names};
use sake_win16::selector::{Descriptor, Selector, Selectors};

pub mod cases;
mod gate;
mod gdi;
mod heap;
mod kernel;
mod layout;
mod load;
mod message;
mod resources;
mod resload;
mod thunk;
mod user;
mod win87em;
mod window;
mod world;

pub use self::load::Program;
pub(crate) use self::world::World16;
pub(in crate::win) use self::gate::Procedure;
use self::gate::Entry;
use self::cases::Win16Case;
use super::Windows;
use super::api::unsupported;
use crate::end::End;
use crate::guest::Va;

/// API の入口の一つの幅。
const ENTRY_SLOT: u16 = sake_win16::longs::ENTRY_SLOT;

/// 16 ビットのプログラムの状態 (32 ビットのプロセスなら空)。
#[derive(Debug, Default, Save)]
pub(in crate::win) struct Win16 {
    #[save(1)]
    system: Option<System>,
}

/// 16 ビットのプログラムから見たシステム。
#[derive(Debug, Save)]
struct System {
    /// セレクターの表。
    #[save(1)]
    selectors: Selectors,
    /// API の入口を並べたセグメント。
    #[save(2)]
    gate: Selector,
    /// 入口の並び (位置は [`ENTRY_SLOT`] ごと)。
    #[save(3)]
    entries: Vec<Entry>,
    /// タスク。
    #[save(4)]
    tasks: BTreeMap<ThreadId, Task>,
    /// 32 ビットのハンドルの 16 ビットの番号。
    #[save(5)]
    handles: Handles,
    /// プログラムが置いた割り込みの番地 (far)。
    #[save(6)]
    vectors: BTreeMap<u8, u32>,
    /// 最初のタスクの自動データのセレクター (モジュールの実体の番号)。
    #[save(7)]
    instance: u16,
    /// 大域ヒープ。
    #[save(8)]
    global: heap::Global,
    /// 資源の中身の場所と、読み込んだ塊。
    #[save(9, absent = resload::Loadable::default())]
    resources: resload::Loadable,
    /// 実行ファイルのモジュール。
    #[save(10, absent = sake_win16::module::Module::default())]
    module: sake_win16::module::Module,
}

impl Win16 {
    /// 動いている 16 ビットのシステム。
    ///
    /// # 契約
    /// - 拒む: 32 ビットのプロセスなら `End`
    /// - 後: 動いているシステム @test(sake::win16 a_task_starts_with_its_registers)
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    fn running(&self) -> Result<&System, End> {
        self.system.as_ref().ok_or(super::state("16 ビットの状態が無い"))
    }

    /// 動いている 16 ビットのシステムを借りる。
    #[flux_rs::spec(fn(&mut Self) -> Result<&mut System, End>)]
    fn running_mut(&mut self) -> Result<&mut System, End> {
        self.system.as_mut().ok_or(super::state("16 ビットの状態が無い"))
    }
}

/// 一つのタスク (一つのスレッド)。
#[derive(Debug, Save)]
struct Task {
    /// 16 ビットの CPU の状態。
    #[save(1)]
    cpu: SegCpu,
    /// 16 ビットと 32 ビットの呼び合いの段 (後の段ほど内側)。
    #[save(2)]
    levels: Vec<gate::Level>,
    /// 自動データのセレクター (実体の番号でもある)。
    #[save(3)]
    data: u16,
    /// プログラムの前置き (PSP) のセレクター。
    #[save(4)]
    psp: u16,
    /// 局所ヒープを作れる、自動データの中の範囲。
    #[save(5)]
    heap: sake_win16::heap::Local,
    /// スタックの上と下 (自動データの中の位置)。
    #[save(6)]
    stack: (u16, u16),
}

impl Windows {
    /// プロセスが 16 ビットのプログラムか。16 ビットのプログラムには最後のエラーを読む口が無い。
    ///
    /// # 契約
    /// - 後: 16 ビットのプログラムなら真 @test(sake::win16gui a_timer_sends_its_message_until_killed)
    ///
    /// 篩型で絞らない: 状態はどれでも
    #[must_use]
    pub const fn sixteen_bit(&self) -> bool {
        self.win16.system.is_some()
    }

    /// スレッドが 16 ビットの形で走るなら、その状態と、止まる入口。
    ///
    /// # 契約
    /// - 拒む: 32 ビットのプロセスか、一番内側が 32 ビットの関数なら `None`
    /// - 後: CPU の状態と、API の入口のセグメント @test(sake::win16 a_task_starts_with_its_registers)
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    pub(crate) fn segmented(&self, thread: ThreadId) -> Option<(SegCpu, FarGate)> {
        let system = self.win16.system.as_ref()?;
        let task = system.tasks.get(&thread)?;
        // 一番内側が 32 ビットの関数なら、32 ビットの形で走る。
        if matches!(task.levels.last(), Some(gate::Level::Flat { .. } | gate::Level::Leaving)) {
            return None;
        }
        let gate = FarGate { selector: system.gate.get(), offsets: sake_cpu::exec::Gate { first: 0, last: 0xFFFF } };
        Some((task.cpu, gate))
    }

    /// セレクターの表。
    ///
    /// # 契約
    /// - 拒む: 配っていないセレクターなら `None`
    /// - 後: その記述子 @test(sake::win16 the_global_heap_hands_out_selectors)
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    pub(crate) fn descriptor(&self, selector: u16) -> Option<Descriptor> {
        self.win16.system.as_ref()?.selectors.find(selector)
    }
}

/// ゲストの指す所が無いときの、止まる理由。
///
/// # 契約
/// - 後: [`Win16Case::PointerOutside`] @test(sake::win16 what_is_not_listed_is_named)
fn outside() -> End {
    unsupported("LPSTR", Win16Case::PointerOutside)
}

impl Windows {
    /// far ポインターの番地 (0 は 0)。
    ///
    /// # 契約
    /// - 拒む: 指す所が無ければ `End`
    /// - 後: 番地。0 は 0 @test(sake::win16 what_is_not_listed_is_named)
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    fn far(&self, far: u32) -> Result<u32, End> {
        if far == 0 { Ok(0) } else { self.linear(far).map(Va::get).ok_or_else(outside) }
    }

    /// 資源の名前の far ポインターか番号。
    ///
    /// # 契約
    /// - 拒む: 指す所が無ければ `End`
    /// - 後: 番号はそのまま、名前は番地 @test(sake::win16gui resources_are_found_by_name)
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    fn resource_name(&self, far: u32) -> Result<u32, End> {
        if far >> 16 == 0 { Ok(far) } else { self.far(far) }
    }

    /// 32 ビットに広げて積まれた 16 ビットのハンドルの、32 ビットの値 (上位 16 ビットは使わない)。
    ///
    /// # 契約
    /// - 後: 下位 16 ビットの番号のハンドル @test(sake::win16gui a_window_procedure_sees_narrow_messages)
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    fn wide_handle(&self, value: u32) -> u32 {
        let [low, high, _, _] = value.to_le_bytes();
        self.wide(u16::from_le_bytes([low, high]))
    }

    /// 32 ビットのハンドルの 16 ビットの番号。
    ///
    /// # 契約
    /// - 拒む: 番号が尽きれば `End`
    /// - 後: [`Names::narrow`] の番号 @test(sake::win16gui a_window_procedure_sees_narrow_messages)
    /// - 変える: self
    /// - 失敗: 変えうる self — 32 ビットのプロセスでは起きず、番号が尽きたときは表のまま
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u16, End>)]
    fn narrow_handle(&mut self, value: u32) -> Result<u16, End> {
        self.narrow(value).ok_or(End::Limit(kome::Resource::HostMemory))
    }

    /// 無くなった DC の番号を、他に空きが無くなれば付けられる番号にする ([`Handles::retire`])。
    ///
    /// # 契約
    /// - 拒む: 16 ビットに収まらなければ `End`
    /// - 後: 番号は [`Handles::retire`] の通り @test(sake::win16gui released_dc_numbers_are_reused)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), End>)]
    fn retire_handle(&mut self, value: u32) -> Result<(), End> {
        let value = u16::try_from(value).map_err(|_| super::state("16 ビットのハンドル"))?;
        if let Some(system) = self.win16.system.as_mut() {
            system.handles.retire(value);
        }
        Ok(())
    }

    /// 無くなったハンドルの番号を空ける。
    ///
    /// # 契約
    /// - 拒む: 16 ビットに収まらなければ `End`
    /// - 後: 番号は何も指さない @test(sake::win16gui drawing_objects_are_described)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), End>)]
    fn forget_handle(&mut self, value: u32) -> Result<(), End> {
        let value = u16::try_from(value).map_err(|_| super::state("16 ビットのハンドル"))?;
        if let Some(system) = self.win16.system.as_mut() {
            system.handles.forget(value);
        }
        Ok(())
    }
}
