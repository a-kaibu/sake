//! 16 ビットのプログラムから見たシステムとタスク。

use kome::ThreadId;
use sake_cpu::Reg;
use sake_cpu::segmented::SegCpu;
use sake_cpu::segmented::exec::FarGate;
use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::{Input, LoadError, Save, Writer};
use sake_win16::api::{self, Listed};
use sake_win16::far::{self, FarPointer, Linear, LowWord, low_word, with_low_word};
use sake_win16::layout::Process;
use sake_win16::longs::{entry_index, entry_offset};
use sake_win16::message::{Popups, Submenu};
use sake_win16::module::Module;
use sake_win16::names::{Handles, Names};
use sake_win16::selector::{Selector, Selectors};

mod level;

pub use level::{AfterFlat, Caller, Entry, Level, Procedure, ProcedureKind, Settle};

use crate::blocks::Global;
use crate::resources::Loadable;

/// 番号と名前の表にある関数。保存には、モジュールと名前を書く。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row(Listed);

impl Row {
    /// 表の行 `listed`。
    #[must_use]
    pub const fn new(listed: Listed) -> Row {
        Row(listed)
    }

    /// モジュールの名前 (大文字)。
    #[must_use]
    pub const fn module(self) -> &'static str {
        self.0.module
    }

    /// 名前 (大文字)。
    #[must_use]
    pub const fn name(self) -> &'static str {
        self.0.name
    }
}

impl Save for Row {
    fn save(&self, out: &mut Writer) {
        (String::from(self.module()), String::from(self.name())).save(out);
    }

    fn load(input: Input<'_>) -> Result<Row, LoadError> {
        let (module, name) = <(String, String)>::load(input)?;
        api::named(module.as_bytes(), name.as_bytes()).map(Row).ok_or(LoadError::Malformed)
    }
}

/// 16 ビットのプログラムから見たシステム。
#[derive(Debug, Save)]
pub struct System {
    /// セレクターの表。
    pub selectors: Selectors,
    /// API の入口を並べたセグメント。
    pub gate: Selector,
    /// 入口の並び (位置は [`sake_win16::longs::ENTRY_SLOT`] ごと)。
    pub entries: Vec<Entry>,
    /// タスク。
    pub tasks: BTreeMap<ThreadId, Task>,
    /// 32 ビットのハンドルの 16 ビットの番号。
    pub handles: Handles,
    /// プログラムが置いた割り込みの番地 (far)。
    pub vectors: BTreeMap<u8, u32>,
    /// 最初のタスクの自動データのセレクター (モジュールの実体の番号)。
    pub instance: u16,
    /// 大域ヒープ。
    pub global: Global,
    /// 資源の中身の場所と、読み込んだ塊。
    pub resources: Loadable,
    /// 実行ファイルのモジュール。
    pub module: Module,
}

/// 一つのタスク (一つのスレッド)。
#[derive(Debug, Save)]
pub struct Task {
    /// 16 ビットの CPU の状態。
    pub cpu: SegCpu,
    /// 16 ビットと 32 ビットの呼び合いの段 (後の段ほど内側)。
    pub levels: Vec<Level>,
    /// 自動データのセレクター (実体の番号でもある)。
    pub data: u16,
    /// プログラムの前置き (PSP) のセレクター。
    pub psp: u16,
    /// 局所ヒープを作れる、自動データの中の範囲。
    pub heap: sake_win16::heap::Local,
    /// スタックの上と下 (自動データの中の位置)。
    pub stack: (u16, u16),
}

impl System {
    /// スレッド `thread` が 16 ビットの形で走るときの、CPU の状態と API の入口のセグメント。
    ///
    /// # 契約
    /// - 拒む: タスクが無いか、一番内側が 32 ビットの関数なら `None`
    /// - 後: CPU の状態と、API の入口のセグメント @test(only_a_sixteen_bit_level_runs_segmented)
    #[must_use]
    pub fn segmented(&self, thread: ThreadId) -> Option<(SegCpu, FarGate)> {
        let task = self.tasks.get(&thread)?;
        // 一番内側が 32 ビットの関数なら、32 ビットの形で走る。
        if let Some(Level::Flat { .. } | Level::Leaving) = task.levels.last() {
            return None;
        }
        let gate = FarGate { selector: self.gate.get(), offsets: sake_cpu::exec::Gate { first: 0, last: 0xFFFF } };
        Some((task.cpu, gate))
    }

    /// 入口のセグメントの位置 `offset` にある関数。
    ///
    /// # 契約
    /// - 拒む: 入口の頭でないか、並びの外なら `None`
    /// - 後: `offset / ENTRY_SLOT` 番目の入口 @test(entries_sit_at_every_slot)
    #[must_use]
    pub fn entry(&self, offset: u32) -> Option<&Entry> {
        let Ok(offset) = u16::try_from(offset) else { return None };
        self.entries.get(entry_index(offset)?)
    }

    /// 32 ビットの側の手続き `proc_addr` の、16 ビットの側へ渡す far の番地。
    ///
    /// # 契約
    /// - 拒む: 入口が尽きれば `None`
    /// - 後: ゲートのセグメントの中の入口 (同じ手続きには同じ入口) @test(a_received_procedure_goes_back_to_itself)
    pub fn receive(&mut self, proc_addr: u32) -> Option<u32> {
        let entry = Entry::Procedure32(proc_addr);
        let index = self.entries.iter().position(|known| *known == entry).absent(Absent::NotFound, self.entries.len());
        let offset = entry_offset(index)?;
        if index == self.entries.len() {
            self.entries.push(entry);
        }
        Some(FarPointer { selector: self.gate.get(), offset }.to_u32())
    }

    /// far の番地 `far` が [`System::receive`] の渡した入口なら、元の 32 ビットの手続き。
    ///
    /// # 契約
    /// - 拒む: 32 ビットの手続きの入口でなければ `None`
    /// - 後: 元の手続き @test(a_received_procedure_goes_back_to_itself)
    #[must_use]
    pub fn received(&self, far: u32) -> Option<u32> {
        let FarPointer { selector, offset } = FarPointer::from_u32(far);
        if selector != self.gate.get() {
            return None;
        }
        match self.entry(u32::from(offset))? {
            Entry::Procedure32(proc_addr) => Some(*proc_addr),
            Entry::Api(_) | Entry::Missing { .. } => None,
        }
    }

    /// far の番地 `far` の、プロセスの番地。
    ///
    /// # 契約
    /// - 拒む: 配っていないセレクターか、セグメントの外なら `None`
    /// - 後: 基底に位置を足した番地 @test(far_addresses_stay_inside_their_segment)
    #[must_use]
    pub fn linear(&self, far: u32) -> Option<Va> {
        let FarPointer { selector, offset } = FarPointer::from_u32(far);
        let descriptor = self.selectors.find(selector)?;
        let offset = u32::from(offset);
        (offset <= descriptor.last).then(|| Va::new(far::linear(Linear { base: descriptor.base, offset })))
    }

    /// 引数の far の番地 `far` を 32 ビットの番地にする。0 は 0 のまま。
    ///
    /// # 契約
    /// - 拒む: 指す所が無ければ `None`
    /// - 後: 0 か、[`System::linear`] の答え @test(far_addresses_stay_inside_their_segment)
    #[must_use]
    pub fn far(&self, far: u32) -> Option<u32> {
        if far == 0 { Some(0) } else { self.linear(far).map(Va::get) }
    }

    /// 資源かクラスの名前 `far` を 32 ビットの形にする。上位が 0 なら番号で、そのまま。
    ///
    /// # 契約
    /// - 拒む: 指す所が無ければ `None`
    /// - 後: 番号か、[`System::linear`] の答え @test(far_addresses_stay_inside_their_segment)
    #[must_use]
    pub fn resource_name(&self, far: u32) -> Option<u32> {
        if far >> 16 == 0 { Some(far) } else { self.far(far) }
    }

    /// 引数の語 `value` の 16 ビットの番号のハンドルを、32 ビットにする。
    #[must_use]
    pub fn wide_handle(&self, value: u32) -> u32 {
        let [low, high, _, _] = value.to_le_bytes();
        self.handles.wide(u16::from_le_bytes([low, high]))
    }
}

/// 構造体の幅を変える間、番号と番地の対応を引くもの。
#[derive(Debug)]
pub struct Seen<'a> {
    /// システム。
    pub system: &'a mut System,
    /// 32 ビットの関数に渡すモジュールの実体。
    pub image_base: u32,
}

impl Names for Seen<'_> {
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<u16>)]
    fn narrow(&mut self, value: u32) -> Option<u16> {
        self.system.handles.narrow(value)
    }

    fn wide(&self, value: u16) -> u32 {
        self.system.handles.wide(value)
    }
}

impl Popups for Seen<'_> {
    fn popup(&self, at: Submenu) -> Option<u32> {
        self.system.handles.popup(at)
    }

    fn position(&self, popup: u32) -> Option<u16> {
        self.system.handles.position(popup)
    }
}

impl Process for Seen<'_> {
    fn instance(&self) -> (u16, u32) {
        (self.system.instance, self.image_base)
    }

    fn name(&self, far: u32) -> Option<u32> {
        self.system.resource_name(far)
    }
}

impl Task {
    /// レジスタの下位の語を `values` にする。上位は変えない。
    ///
    /// # 契約
    /// - 後: 挙げたレジスタの下位の語だけが変わる @test(only_the_low_words_change)
    #[flux_rs::spec(fn(&mut Self, &[(Reg, u16)]))]
    pub fn set_registers(&mut self, values: &[(Reg, u16)]) {
        let cpu = &mut self.cpu.cpu;
        for (reg, value) in values {
            let value = with_low_word(LowWord { register: cpu.reg(*reg), word: *value });
            cpu.set_reg(*reg, value);
        }
    }

    /// 値 `value` を関数の答えとして DX:AX に置く。
    ///
    /// # 契約
    /// - 後: AX が下位、DX が上位 @test(only_the_low_words_change)
    #[flux_rs::spec(fn(&mut Self, u32))]
    pub fn answer(&mut self, value: u32) {
        let FarPointer { selector: high, offset: low } = FarPointer::from_u32(value);
        self.set_registers(&[(Reg::Eax, low), (Reg::Edx, high)]);
    }

    /// 自動データのスタックの、今の先頭の位置。
    #[must_use]
    pub fn top(&self) -> u32 {
        low_word(self.cpu.cpu.reg(Reg::Esp))
    }

    /// スタックのセグメントの位置 `offset` の番地。
    #[must_use]
    pub const fn stacked(&self, offset: u32) -> Va {
        Va::new(far::linear(Linear { base: self.cpu.segments.ss.base, offset }))
    }
}

#[cfg(test)]
pub(crate) mod tests;
