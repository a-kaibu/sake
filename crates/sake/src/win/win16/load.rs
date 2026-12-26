//! NE のイメージをプロセスに置き、タスクを作る。

use core::num::NonZeroU32;
use sake_ordered::BTreeMap;

use sake_cpu::Reg;
use sake_cpu::segmented::{SegCpu, SegReg, Segments};
use sake_win16::fixup::Address;
use sake_win16::link::{LinkError, Symbol, link};
use sake_win16::ne::{AutoData, Image, Kind, Name, Stack};
use sake_win16::selector::{Block, Selector, Selectors, Usage};

use super::cases::Win16Case;
use super::gate::{AfterFlat, Entry, Level};
use super::world::loaded;
use super::{ENTRY_SLOT, Task, System, kernel};
use crate::end::{End, Unsupported};
use crate::guest::{PageLen, Va};
use crate::win::env::abi::{self, Guest};
use crate::win::handles::Object;
use crate::win::kernel32::vm::{Origin, PageProtect};
use crate::win::api::unsupported;
use crate::win::flat::First;
use crate::win::{Env, GATE_FIRST, GateTarget, Windows, state};

/// 一つのセグメントの大きさの上限。
const SEGMENT: usize = 0x1_0000;
/// 16 ビットのプログラムを動かすプロセスの実行ファイル (ntvdm.exe) の求める Windows の版。
///
/// 枠と寸法はプロセスの実行ファイルの版で決まり (guest/framever400.golden)、16 ビットのプログラムのプロセスの実行ファイルは ntvdm.exe なので、
/// NE の頭の版ではなくこの版を使う。32 ビットの Windows 10 の ntvdm.exe の版は OS と同じ 10.0 とする (実機未確認)。
const HOST_VERSION: crate::pe::SubsystemVersion = crate::pe::SubsystemVersion { major: 10, minor: 0 };

/// import の解決: 名前の表と、入口の並び。
///
/// # 契約
/// - 拒む: 入口の数が 0x4000 を超えれば `End`
/// - 後: 値の入口は値、関数は入口の並びの位置。実装していない関数は呼ばれるまで止めない @test(sake::win16 what_is_not_listed_is_named)
/// - 変える: entries
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Vec<Entry>, Selector, &Name, Symbol) -> Result<Address, End>)]
fn import(entries: &mut Vec<Entry>, gate: Selector, module: &Name, symbol: Symbol<'_>) -> Result<Address, End> {
    let text = String::from_utf8_lossy(module.bytes()).to_ascii_uppercase();
    let listed = match symbol {
        Symbol::Ordinal(ordinal) => sake_win16::api::numbered(text.as_bytes(), ordinal),
        Symbol::Named(name) => sake_win16::api::named(text.as_bytes(), name.bytes()),
    };
    if let Some(listed) = listed
        && let Some(value) = kernel::constant(&text, listed.name)
    {
        return Ok(Address { selector: 0, offset: value });
    }
    let entry = match listed.and_then(|listed| kernel::find(&text, listed.name)) {
        Some(api) => Entry::Api(api),
        None => Entry::Missing {
            module: text,
            symbol: match (listed, symbol) {
                (Some(listed), _) => listed.name.to_string(),
                (None, Symbol::Ordinal(ordinal)) => format!("#{ordinal}"),
                (None, Symbol::Named(name)) => String::from_utf8_lossy(name.bytes()).into_owned(),
            },
        },
    };
    let offset = u16::try_from(entries.len()).ok().and_then(|index| index.checked_mul(ENTRY_SLOT)).ok_or(End::Unsupported(Unsupported::TooManyImports))?;
    entries.push(entry);
    Ok(Address { selector: gate.get(), offset })
}

/// 読んだ 16 ビットの実行ファイル。
#[derive(Debug)]
pub struct Program {
    /// NE の頭の 64 バイト。
    header: Vec<u8>,
    image: Image,
    resources: Vec<super::resources::Resource>,
}

impl Program {
    /// 実行ファイル `exe` を読む。
    ///
    /// # 契約
    /// - 拒む: 16 ビットの実行ファイルでなければ `None`
    /// - 後: 読んだイメージと資源の中身 @test(sake::win16 a_task_starts_with_its_registers)
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[must_use]
    pub fn read(exe: &[u8]) -> Option<Program> {
        let image = sake_win16::ne::parse(exe).ok()?;
        let resources = super::resources::extract(&image, exe);
        let at = usize::try_from(u32::from_le_bytes(*exe.get(0x3C..)?.first_chunk()?)).ok()?;
        let header = exe.get(at..)?.first_chunk::<0x40>()?.to_vec();
        Some(Program { header, image, resources })
    }
}

impl Windows {
    /// `contents` を置いた新しいセグメントのセレクター。
    ///
    /// # 契約
    /// - 拒む: 空の中身、資源が尽きるか kome の失敗なら `End`
    /// - 後: `contents` を置いた領域と、それを指すセレクター @test(sake::win16 a_task_starts_with_its_registers)
    /// - 変える: self, env, selectors
    /// - 失敗: 変えうる self, env, selectors — 領域を取った後で止まる
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, &mut Selectors, &[u8], Usage) -> Result<(Selector, Va), End>)]
    pub(super) fn segment16(&mut self, env: &mut Env<'_>, selectors: &mut Selectors, contents: &[u8], usage: Usage) -> Result<(Selector, Va), End> {
        let length = u32::try_from(contents.len()).ok().and_then(NonZeroU32::new).ok_or(state("16 ビットのセグメントの長さ"))?;
        let len = PageLen::granules(length.get()).ok_or(state("16 ビットのセグメントの長さ"))?;
        let base = self.allocate_as(env, len, Origin::Image, PageProtect::ExecuteReadWrite)?.map_err(End::Limit)?;
        abi::write_bytes(self.core.process, env, base, contents).or_fault()?.map_err(|_| state("取ったばかりの領域へ書けない"))?;
        let block = Block::new(base.get(), length, usage).ok_or(state("16 ビットのセグメントの範囲"))?;
        let selector = selectors.place(block).map_err(|_| End::Limit(kome::Resource::HostMemory))?;
        Ok((selector, base))
    }

    /// 動いているプロセス (核だけのもの) に 16 ビットのイメージ `image` を置き、最初のタスクを実行待ちにする。
    ///
    /// # 契約
    /// - 拒む: 入口か自動データの無いイメージ、扱わない再配置、資源が尽きるか kome の失敗なら `End`
    /// - 後: セグメント・PSP・環境・資源を置き、最初のスレッドを実行待ちにする。DLL の知らせの後で 16 ビットの入口から走る、ウィンドウの枠と寸法は [`HOST_VERSION`] で決まる @test(sake::win16 a_task_starts_with_its_registers) @test(sake::win16gui a_window_procedure_sees_narrow_messages)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 途中まで置いて止まる (後片付けは実行統括がプロセスごと行う)
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, Program, String, &[u16], Object) -> Result<(), End>)]
    pub(in crate::win) fn load_task(&mut self, env: &mut Env<'_>, program: Program, exe_path: String, command: &[u16], input: Object) -> Result<(), End> {
        let Program { header, mut image, resources } = program;
        let process = self.core.process;
        let start = image.start.ok_or(End::Unsupported(Unsupported::NoEntry))?;
        let (AutoData::Multiple(data) | AutoData::Single(data)) = image.auto_data else { return Err(End::Unsupported(Unsupported::NoEntry)) };
        let mut selectors = Selectors::default();
        let gates = Block::new(GATE_FIRST, NonZeroU32::new(0x1_0000).ok_or(state("入口の長さ"))?, Usage::Code).ok_or(state("入口の範囲"))?;
        let gate = selectors.place(gates).map_err(|_| state("最初のセレクター"))?;

        // 自動データの後ろに、スタック、局所ヒープの順に置く。
        let segment = image.segments.get_mut(data.index()).ok_or(state("自動データのセグメント"))?;
        let bottom = segment.contents.len().next_multiple_of(2);
        let (sp, bottom) = match image.stack {
            Stack::AfterData | Stack::None => (bottom.saturating_add(usize::from(image.stack_size)).next_multiple_of(2), bottom),
            Stack::At(at) => (usize::from(at.offset), bottom),
        };
        let heap = sp.max(bottom);
        segment.contents.resize(SEGMENT, 0);

        let mut placed = Vec::new();
        for segment in &image.segments {
            let usage = if matches!(segment.kind, Kind::Code { .. }) { Usage::Code } else { Usage::Data };
            let mut contents = segment.contents.clone();
            contents.resize(contents.len().max(1), 0);
            placed.push(self.segment16(env, &mut selectors, &contents, usage)?);
        }
        let numbers: Vec<Selector> = placed.iter().map(|(selector, _)| *selector).collect();
        let mut entries = Vec::new();
        link(&mut image, &numbers, |module, symbol| import(&mut entries, gate, module, symbol)).map_err(|error| match error {
            LinkError::Import(end) => end,
            LinkError::Selectors | LinkError::Missing | LinkError::Site => state("16 ビットのイメージの結び付け"),
        })?;
        for (segment, (_, base)) in image.segments.iter().zip(&placed) {
            abi::write_bytes(process, env, *base, &segment.contents).or_fault()?.map_err(|_| state("取ったばかりの領域へ書けない"))?;
        }
        let word = |value: usize| u16::try_from(value).map_err(|_| state("自動データの大きさ"));
        let (data_selector, _) = placed.get(data.index()).copied().ok_or(state("自動データのセレクター"))?;

        // プログラムの前置き (PSP): 0x80 に引数の長さ、0x81 から引数。
        let mut psp = vec![0u8; 0x100];
        psp.get_mut(..2).ok_or(state("PSP"))?.copy_from_slice(&[0xCD, 0x20]);
        let encoded = |units: &[u16]| crate::win::kernel32::codepage::ansi(units, self.core.code_page).ok_or_else(|| unsupported("InitTask", Win16Case::NotAnsi));
        let tail: Vec<u8> = kernel::arguments(&encoded(command)?);
        psp.get_mut(0x80..).ok_or(state("PSP"))?.iter_mut().zip(core::iter::once(u8::try_from(tail.len()).map_err(|_| state("引数の長さ"))?).chain(tail).chain([0x0D])).for_each(|(to, from)| *to = from);
        // 環境: 変数の並びの後ろに、個数 1 と実行ファイルのパス。PSP の 0x2C にそのセレクター。
        let path = encoded(&exe_path.encode_utf16().collect::<Vec<u16>>())?;
        let mut environment = self.own.kernel32.environment.block(self.core.code_page)?;
        environment.extend([1, 0]);
        environment.extend_from_slice(&path);
        environment.push(0);
        let (variables, _) = self.segment16(env, &mut selectors, &environment, Usage::Data)?;
        psp.get_mut(0x2C..0x2E).ok_or(state("PSP"))?.copy_from_slice(&variables.get().to_le_bytes());
        let (psp, _) = self.segment16(env, &mut selectors, &psp, Usage::Data)?;
        // モジュールのハンドルは、NE の頭を置いたセグメントのセレクター。
        let (database, _) = self.segment16(env, &mut selectors, &header, Usage::Data)?;
        let module = sake_win16::module::Module { handle: database.get(), name: image.module.bytes().to_vec(), path };

        self.load_library(env, crate::win::userland::USERLAND, &mut Vec::new())?;
        self.number_placed(core::iter::once(crate::win::userland::USERLAND))?;
        // 資源だけのイメージを置き、その基底を 32 ビットの関数に渡すモジュールの実体にする。
        let (bytes, table, stored) = super::resources::image(&resources, self.core.code_page).ok_or(state("16 ビットの資源の形"))?;
        let len = u32::try_from(bytes.len()).ok().and_then(PageLen::granules).ok_or(state("16 ビットの資源の長さ"))?;
        let base = self.allocate(env, len, Origin::Image)?.map_err(End::Limit)?;
        abi::write_bytes(process, env, base, &bytes).or_fault()?.map_err(|_| state("取ったばかりの領域へ書けない"))?;
        self.core.image_resources = crate::win::resources::ModuleResources::hold_resources(Some(table));
        self.core.image_base = base.get();
        let environment = self.place_environment(env, HOST_VERSION, base, exe_path, command, crate::win::launch::Streams::Fresh(input))?;
        // DLL の知らせを 32 ビットの形で受けてから、16 ビットへ戻る入口を通ってプログラムの頭へ移る。
        let First { thread, esp, .. } = self.first_flat(env, GateTarget::Segmented, environment)?;

        let load = |reg, selector: u16| loaded(reg, selector, selectors.find(selector)).map_err(|_| state("最初のセグメント"));
        let code = numbers.get(start.segment.index()).ok_or(state("最初の場所のセレクター"))?.get();
        let own = data_selector.get();
        let segments = Segments { es: load(SegReg::Es, psp.get())?, cs: load(SegReg::Cs, code)?, ss: load(SegReg::Ss, own)?, ds: load(SegReg::Ds, own)?, fs: load(SegReg::Fs, 0)?, gs: load(SegReg::Gs, 0)? };
        let mut cpu = SegCpu { cpu: sake_cpu::Cpu::new(u32::from(start.offset)), segments, holds_interrupts: false };
        for (reg, value) in [(Reg::Ebx, u32::from(image.stack_size)), (Reg::Ecx, u32::from(image.heap)), (Reg::Edi, u32::from(own)), (Reg::Esp, u32::from(word(sp)?))] {
            cpu.cpu.set_reg(reg, value);
        }
        let task = Task { cpu, levels: vec![Level::Flat { back: AfterFlat::Plain, keep: Vec::new(), scratch: Vec::new(), esp }], data: own, psp: psp.get(), heap: sake_win16::heap::Local::new(word(heap)?..0xFFFE), stack: (word(sp)?, word(bottom)?) };
        self.win16.system = Some(System { selectors, gate, entries, tasks: BTreeMap::from([(thread, task)]), handles: sake_win16::names::Handles::default(), instance: own, vectors: BTreeMap::new(), global: super::heap::Global::default(), resources: super::resload::Loadable::new(stored), module });
        Ok(())
    }
}
