//! 16 ビットのプログラムから見たシステムとタスク。

use kome::ThreadId;
use sake_cpu::Reg;
use sake_cpu::segmented::SegCpu;
use sake_cpu::segmented::exec::FarGate;
use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::shape::{Shape, Shapes};
use sake_save::{Input, LoadError, Save, Writer};
use sake_win16::api::{self, Listed};
use sake_win16::far::{self, FarPointer, Linear, LowWord, low_word, with_low_word};
use sake_win16::layout::Process;
use sake_win16::longs::{entry_index, entry_offset};
use sake_win16::module::Module;
use sake_win16::names::{Handles, Names};
use sake_win16::selector::{Selector, Selectors};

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
        api::named(module.as_bytes(), name.as_bytes()).map(Row).ok_or(LoadError::Newer)
    }

    fn shape(shapes: &Shapes) -> Shape {
        <(String, String)>::shape(shapes)
    }
}

/// 16 ビットのプログラムから見たシステム。
#[derive(Debug, Save)]
pub struct System {
    /// セレクターの表。
    #[save(1)]
    pub selectors: Selectors,
    /// API の入口を並べたセグメント。
    #[save(2)]
    pub gate: Selector,
    /// 入口の並び (位置は [`sake_win16::longs::ENTRY_SLOT`] ごと)。
    #[save(3)]
    pub entries: Vec<Entry>,
    /// タスク。
    #[save(4)]
    pub tasks: BTreeMap<ThreadId, Task>,
    /// 32 ビットのハンドルの 16 ビットの番号。
    #[save(5)]
    pub handles: Handles,
    /// プログラムが置いた割り込みの番地 (far)。
    #[save(6)]
    pub vectors: BTreeMap<u8, u32>,
    /// 最初のタスクの自動データのセレクター (モジュールの実体の番号)。
    #[save(7)]
    pub instance: u16,
    /// 大域ヒープ。
    #[save(8)]
    pub global: Global,
    /// 資源の中身の場所と、読み込んだ塊。
    #[save(9, absent = Loadable::default())]
    pub resources: Loadable,
    /// 実行ファイルのモジュール。
    #[save(10, absent = Module::default())]
    pub module: Module,
}

/// 一つのタスク (一つのスレッド)。
#[derive(Debug, Save)]
pub struct Task {
    /// 16 ビットの CPU の状態。
    #[save(1)]
    pub cpu: SegCpu,
    /// 16 ビットと 32 ビットの呼び合いの段 (後の段ほど内側)。
    #[save(2)]
    pub levels: Vec<Level>,
    /// 自動データのセレクター (実体の番号でもある)。
    #[save(3)]
    pub data: u16,
    /// プログラムの前置き (PSP) のセレクター。
    #[save(4)]
    pub psp: u16,
    /// 局所ヒープを作れる、自動データの中の範囲。
    #[save(5)]
    pub heap: sake_win16::heap::Local,
    /// スタックの上と下 (自動データの中の位置)。
    #[save(6)]
    pub stack: (u16, u16),
}

/// 32 ビットの関数が戻った後の、値の受け取り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum AfterFlat {
    /// 値をそのまま返す。
    #[save(1)]
    Plain,
    /// 表の関数の引数と答えの種類の通り。
    #[save(2)]
    Thunk(#[save(1)] Row),
    /// ウィンドウのハンドルを 16 ビットの番号にする (CreateWindow)。
    #[save(3)]
    Window,
    /// 既定の手続きが書いた構造体を写す (DefWindowProc)。
    #[save(4)]
    Defaulted,
    /// 取り出したメッセージを写す (GetMessage・PeekMessage)。
    #[save(5)]
    Message,
    /// 描画の道具の中身を写す (GetObject)。
    #[save(6)]
    Object,
    /// 文字列の大きさを DX:AX に詰める (GetTextExtent)。
    #[save(7)]
    Extent,
    /// 書体の寸法を写す (GetTextMetrics)。
    #[save(8)]
    Metrics,
    /// DC を返すウィンドウのクラスの形を受け取り、表の関数を呼ぶ (ReleaseDC・EndPaint)。
    #[save(9)]
    ClassStyle(#[save(1)] Row),
    /// 手続きの番地を far の番地にする (GetWindowLong・SetWindowLong)。
    #[save(10)]
    Procedure,
    /// モジュールの実体を 16 ビットの実体にする (GetWindowWord)。
    #[save(11)]
    Instance,
}

/// 16 ビットの手続きが戻った後の、32 ビットの呼び出し元への値の返し方 (DX:AX と 16 ビットのスタックの写しの番地)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Settle {
    /// DX:AX をそのまま返す。
    #[save(1)]
    Unchanged,
    /// 16 ビットの番号のハンドルを 32 ビットにする。
    #[save(2)]
    Handle,
    /// 手続きが写しで変えた欄を、元の構造体へ写す。
    #[save(3)]
    Written,
    /// 手続きが写しに書いた文字列を写す。
    #[save(4)]
    Filled,
}

/// 手続きを呼んだ 32 ビットの関数の、呼び出しの枠。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Caller {
    /// 戻り先。
    #[save(1)]
    pub ret: u32,
    /// 引数を捨てた後の ESP。
    #[save(2)]
    pub esp: u32,
}

/// 形の切り替わりの一段。
#[derive(Debug, Save)]
pub enum Level {
    /// 16 ビットから 32 ビットの関数を呼んでいる。
    #[save(1)]
    Flat {
        /// 値の受け取り方。
        #[save(1)]
        back: AfterFlat,
        /// 受け取るときに要る、16 ビットの引数。
        #[save(2)]
        keep: Vec<u32>,
        /// 32 ビットのスタックに置いた写しの番地。
        #[save(3)]
        scratch: Vec<Va>,
        /// 呼ぶ前の ESP。
        #[save(4)]
        esp: u32,
    },
    /// 32 ビットから 16 ビットの手続きを呼んでいる。
    #[save(2)]
    Procedure {
        /// 値の返し方。
        #[save(1)]
        answer: Settle,
        /// 返すときに要る、32 ビットの引数。
        #[save(2)]
        keep: Vec<u32>,
        /// 16 ビットのスタックに置いた写しの番地。
        #[save(3)]
        scratch: Vec<Va>,
        /// 呼び出し元の枠。
        #[save(4)]
        frame: Caller,
        /// 呼ぶ前の CPU の状態。
        #[save(5)]
        cpu: Box<SegCpu>,
        /// 手続きの形。
        #[save(6, absent = ProcedureKind::Window)]
        kind: ProcedureKind,
    },
    /// タスクは終わるか、例外を配っている。
    #[save(3)]
    Leaving,
}

/// API の入口の一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Entry {
    /// 実装している関数。
    #[save(1)]
    Api(#[save(1)] Row),
    /// 実装していない関数。呼ばれたら、名前を挙げて止める。
    #[save(2)]
    Missing {
        /// モジュール。
        #[save(1)]
        module: String,
        /// 名前か序数。
        #[save(2)]
        symbol: String,
    },
    /// 32 ビットの側の手続き。16 ビットの側が SetWindowLong などで受け取った番地。
    #[save(3)]
    Procedure32(#[save(1)] u32),
}

/// 32 ビットの側から呼べる 16 ビットの手続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Procedure {
    /// 手続きの形。
    #[save(1)]
    pub kind: ProcedureKind,
    /// far の番地。
    #[save(2)]
    pub far: u32,
}

/// 手続きの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum ProcedureKind {
    /// ウィンドウの手続き。
    #[save(1)]
    Window,
    /// ダイアログの手続き (答えは AX の BOOL)。
    #[save(2)]
    Dialog,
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
