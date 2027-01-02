//! NE のイメージをプロセスに置き、タスクを作る。並べ方は [`sake_win16_core::program`] が決める。

use core::num::NonZeroU32;

use sake_ordered::BTreeMap;
use sake_win16::menu::Widen;
use sake_win16::module::Module;
use sake_win16::selector::{Block, Selector, Selectors, Usage};
use sake_win16_core::blocks::Global;
use sake_win16_core::program::{self, Program, Unlinked, Unplaced};
use sake_win16_core::resources::{self, Loadable};
use sake_win16_core::system::System;

use super::cases::Win16Case;
use crate::end::{End, Unsupported};
use crate::guest::{PageLen, Va};
use crate::run::CodePage;
use crate::win::env::abi::{self, Guest};
use crate::win::handles::Object;
use crate::win::kernel32::codepage;
use crate::win::kernel32::vm::{Origin, PageProtect};
use crate::win::api::unsupported;
use crate::win::flat::First;
use crate::win::userland::USERLAND;
use crate::win::{Env, GATE_FIRST, GateTarget, Windows, state};

/// 16 ビットのプログラムを動かす Windows の版。
const HOST_VERSION: crate::pe::SubsystemVersion = crate::pe::SubsystemVersion { major: 10, minor: 0 };

/// プロセスのコードページで ANSI の文字列を UTF-16 にする。
struct Ansi(CodePage);

impl Widen for Ansi {
    fn widen(&self, text: &[u8]) -> Option<Vec<u16>> {
        codepage::wide(text, self.0)
    }
}

impl Windows {
    /// 取った領域へ `contents` を書く。
    #[flux_rs::spec(fn(&Self, &mut Env, Va, &[u8]) -> Result<(), End>)]
    fn fill16(&self, env: &mut Env<'_>, base: Va, contents: &[u8]) -> Result<(), End> {
        abi::write_bytes(self.core.process, env, base, contents).or_fault()?.map_err(|_| state("取ったばかりの領域へ書けない"))
    }

    /// `contents` を置いた新しいセグメントのセレクター。
    ///
    /// # 契約
    /// - 拒む: 空の中身、資源が尽きるか kome の失敗なら `End`
    /// - 後: `contents` を置いた領域と、それを指すセレクター @test(sake::win16 a_task_starts_with_its_registers)
    #[flux_rs::spec(fn(&mut Self, &mut Env, &mut Selectors, &[u8], Usage) -> Result<(Selector, Va), End>)]
    fn segment16(&mut self, env: &mut Env<'_>, selectors: &mut Selectors, contents: &[u8], usage: Usage) -> Result<(Selector, Va), End> {
        let length = u32::try_from(contents.len()).ok().and_then(NonZeroU32::new).ok_or(state("16 ビットのセグメントの長さ"))?;
        let len = PageLen::granules(length.get()).ok_or(state("16 ビットのセグメントの長さ"))?;
        let base = self.allocate_as(env, len, Origin::Image, PageProtect::ExecuteReadWrite)?.map_err(End::Limit)?;
        self.fill16(env, base, contents)?;
        let block = Block::new(base.get(), length, usage).ok_or(state("16 ビットのセグメントの範囲"))?;
        let selector = selectors.place(block).map_err(|_| End::Limit(kome::Resource::HostMemory))?;
        Ok((selector, base))
    }

    /// 動いているプロセス (核だけのもの) に 16 ビットのイメージ `program` を置き、最初のタスクを実行待ちにする。
    ///
    /// # 契約
    /// - 拒む: 入口か自動データの無いイメージ、扱わない再配置、資源が尽きるか kome の失敗なら `End`
    /// - 後: セグメント・PSP・環境・資源を置き、最初のスレッドを実行待ちにする。DLL の知らせの後で 16 ビットの入口から走る、ウィンドウの枠と寸法は [`HOST_VERSION`] で決まる @test(sake::win16 a_task_starts_with_its_registers) @test(sake::win16gui a_window_procedure_sees_narrow_messages)
    #[flux_rs::spec(fn(&mut Self, &mut Env, Program, String, &[u16], Object) -> Result<(), End>)]
    pub(in crate::win) fn load_task(&mut self, env: &mut Env<'_>, program: Program, exe_path: String, command: &[u16], input: Object) -> Result<(), End> {
        let offers = self.steps16()?.offers;
        let mut placing = program.arrange().map_err(|refused| match refused {
            Unplaced::NoEntry => End::Unsupported(Unsupported::NoEntry),
            Unplaced::TooLarge => state("自動データの大きさ"),
        })?;
        let mut selectors = Selectors::default();
        let gates = Block::new(GATE_FIRST, NonZeroU32::new(0x1_0000).ok_or(state("入口の長さ"))?, Usage::Code).ok_or(state("入口の範囲"))?;
        let gate = selectors.place(gates).map_err(|_| state("最初のセレクター"))?;

        let mut placed = Vec::new();
        for (contents, usage) in placing.segments() {
            placed.push(self.segment16(env, &mut selectors, &contents, usage)?);
        }
        let numbers: Vec<Selector> = placed.iter().map(|(selector, _)| *selector).collect();
        let entries = placing.link(gate, &numbers, offers).map_err(|refused| match refused {
            Unlinked::TooManyImports => End::Unsupported(Unsupported::TooManyImports),
            Unlinked::Broken => state("16 ビットのイメージの結び付け"),
        })?;
        for ((contents, _), (_, base)) in placing.segments().zip(&placed) {
            self.fill16(env, *base, &contents)?;
        }

        let encoded = |units: &[u16]| codepage::ansi(units, self.core.code_page).ok_or_else(|| unsupported("InitTask", Win16Case::NotAnsi));
        let tail = program::arguments(&encoded(command)?);
        let path = encoded(&exe_path.encode_utf16().collect::<Vec<u16>>())?;
        let variables = self.own.kernel32.environment.block(self.core.code_page).map_err(crate::win::state)?;
        let (variables, _) = self.segment16(env, &mut selectors, &program::environment(&variables, &path), Usage::Data)?;
        let (psp, _) = self.segment16(env, &mut selectors, &program::prefix(&tail, variables).ok_or(state("引数の長さ"))?, Usage::Data)?;
        // モジュールのハンドルは、NE の頭を置いたセグメントのセレクター。
        let (database, _) = self.segment16(env, &mut selectors, &placing.header, Usage::Data)?;
        let module = Module { handle: database.get(), name: placing.name().to_vec(), path };

        self.load_library(env, USERLAND, &mut Vec::new())?;
        self.core.modules.number_from(vec![USERLAND.to_owned()]).map_err(|halt| crate::win::step::ended("LoadLibraryA", halt))?;
        // 資源だけのイメージを置き、その基底を 32 ビットの関数に渡すモジュールの実体にする。
        let (bytes, table, stored) = resources::image(&placing.resources, &Ansi(self.core.code_page)).ok_or(state("16 ビットの資源の形"))?;
        let len = u32::try_from(bytes.len()).ok().and_then(PageLen::granules).ok_or(state("16 ビットの資源の長さ"))?;
        let base = self.allocate(env, len, Origin::Image)?.map_err(End::Limit)?;
        self.fill16(env, base, &bytes)?;
        self.core.image_resources = crate::win::resources::ModuleResources::hold_resources(Some(table));
        self.core.image_base = base.get();
        let environment = self.place_environment(env, HOST_VERSION, base, exe_path, command, crate::win::launch::Streams::Fresh(input))?;
        // DLL の知らせを 32 ビットの形で受けてから、16 ビットへ戻る入口を通ってプログラムの頭へ移る。
        let First { thread, esp, .. } = self.first_flat(env, GateTarget::Segmented, environment)?;

        let task = placing.task(&selectors, &numbers, psp, esp).ok_or(state("最初のタスク"))?;
        let instance = task.data;
        self.win16.system = Some(System { selectors, gate, entries, tasks: BTreeMap::from([(thread, task)]), handles: sake_win16::names::Handles::default(), instance, vectors: BTreeMap::new(), global: Global::default(), resources: Loadable::new(stored), module });
        Ok(())
    }
}
