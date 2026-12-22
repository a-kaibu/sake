//! PE32+ のイメージをプロセスに置き、最初のスレッドを x64 の形で始める。

use std::collections::BTreeMap;

use kome::ProcessId;
use sake_cpu::Flags;
use sake_x64::{Cpu, Reg};

use super::apis::Wide;
use super::gate::{After, Level};
use super::WideTask;
use crate::end::{End, Unsupported};
use crate::guest::{PAGE, PageLen, Va, align_up};
use crate::pe::{Image, Import, Symbol, Tls};
use crate::win::env::abi::{self, Guest};
use crate::win::handles::Object;
use crate::win::kernel32::vm::Origin;
use crate::win::flat::First;
use crate::win::{Env, GATE_FIRST, GateTarget, Windows, peb, state};

/// スレッド環境 (TEB64) の欄。
const STACK_BASE: u32 = 0x08;
const STACK_LIMIT: u32 = 0x10;
const FIBER: u32 = 0x20;
const SELF: u32 = 0x30;
const PROCESS_ID: u32 = 0x40;
const THREAD_ID: u32 = 0x48;
const TLS_POINTER: u32 = 0x58;
const PEB: u32 = 0x60;
/// 最後のエラー。32 ビットのスレッド環境の値と、関数を呼ぶ前後で写し合う。
pub(super) const LAST_ERROR: u32 = 0x68;
/// スレッド環境の長さ (0x1838 バイトの構造を置くページ)。
const TEB_LEN: u32 = PAGE.wrapping_mul(2);
/// 入口に着いたときの、スタックの上からの位置。呼び出し側が空ける 32 バイトと戻り先で、RSP は 16 の倍数より 8 小さい。
const FIRST_FRAME: u32 = 40;
/// 入口に着いたときのフラグ (guest/x64call.golden の entry.flags。kernel32 が入口を呼ぶ前の、結果が 0 の比較が残る)。
const ENTRY_FLAGS: Flags = Flags::from_bits(Flags::IF | Flags::ZF | Flags::PF);
/// x64 の C の呼び出しの初めの x87 の制御語 (精度は 53 ビット、例外は全て止めてある)。
const THREAD_CONTROL: u16 = 0x027F;

impl Windows {
    /// x64 のイメージの import の入口。
    ///
    /// # 契約
    /// - 拒む: 実行ファイルと同じ所の DLL の import か、入口が尽きれば `End`
    /// - 後: 表 ([`Wide`]) の関数の入口。表に無い関数は、呼ばれるまで止めない @test(sake::win64 what_is_not_listed_is_named)
    /// - 変える: self
    /// - 失敗: 変えうる self — 新しい入口を足した後で範囲を超えると分かる
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (結ぶだけ)
    #[flux_rs::spec(fn(&mut Self, &Import) -> Result<u32, End>)]
    fn bind64(&mut self, import: &Import) -> Result<u32, End> {
        let module = import.module.as_ref().to_owned();
        let symbol = match &import.symbol {
            Symbol::Name(name) => name.clone(),
            Symbol::Ordinal(ordinal) => format!("#{ordinal}"),
        };
        if self.beside_exe(&module) {
            return Err(End::Unsupported(Unsupported::Import { module, symbol }));
        }
        let target = match Wide::find(&module, &symbol) {
            Some(wide) => GateTarget::Wide(Box::new(wide)),
            None => GateTarget::Missing { module, symbol },
        };
        self.gate_address(target).ok_or(End::Unsupported(Unsupported::TooManyImports))
    }

    /// 動いているプロセス (核だけのもの) に x64 のイメージ `image` を置き、最初のスレッドを実行待ちにする。
    ///
    /// # 契約
    /// - 拒む: 入口の無いイメージ、TLS の知らせる関数、資源が尽きるか kome の失敗なら `End`
    /// - 後: 32 ビットと 64 ビットの両方の環境を置き、最初のスレッドを実行待ちにする。スレッドは 32 ビットの初めの仕事の後で x64 の入口から走る @test(sake::guests x64call::the_default_host_matches_windows)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 途中まで置いて止まる (後片付けは実行統括がプロセスごと行う)
    ///
    /// 篩型で絞らない: コマンド行はどの長さでも (ゲストへ写すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, Image<u64>, String, &[u16], Object) -> Result<(), End>)]
    pub(in crate::win) fn load_wide(&mut self, env: &mut Env<'_>, image: Image<u64>, exe_path: String, command: &[u16], input: Object) -> Result<(), End> {
        let entry = image.entry.ok_or(End::Unsupported(Unsupported::NoEntry))?;
        let version = image.subsystem_version;
        let (base, tls) = self.place_executable(env, image, &[], Self::bind64)?;
        let narrow = self.place_environment(env, version, base, exe_path, command, input)?;
        let environment = self.system_page(env)?.map_err(End::Limit)?;
        peb::fill(self.core.process, env, peb::WIDE, environment, base, self.kernel32.std_handles)?;

        let First { thread, id, stack, esp } = self.first_flat(env, GateTarget::WideReturn, narrow)?;
        let start = base.wrapping_add(entry);
        let task = self.task_at(env, (start, environment), (id, stack), tls)?;
        let task = WideTask { levels: vec![Level::Flat { after: After::Start, esp }], ..task };
        self.win64.tasks = Some(BTreeMap::from([(thread, task)]));
        Ok(())
    }

    /// 番号 `id` のスレッドの x64 の状態: 長さ `len` のスタックと TEB64 (と TLS) を置き、`start` に `parameter` を渡して始まる。
    ///
    /// # 契約
    /// - 拒む: 資源が尽きるか、置いたばかりの所へ書けなければ `End`
    /// - 後: 戻り先はスレッドの終わりの入口。RCX は `parameter`、GS は TEB64 @test(sake::guests x64call::the_default_host_matches_windows)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — スタックを取った後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, (Va, Va), (u32, PageLen), Option<Tls>) -> Result<WideTask, End>)]
    fn task_at(&mut self, env: &mut Env<'_>, (start, parameter): (Va, Va), (id, len): (u32, PageLen), tls: Option<Tls>) -> Result<WideTask, End> {
        let process = self.core.process;
        let bottom = self.allocate(env, len, Origin::Stack)?.map_err(End::Limit)?;
        let teb = self.system_block(env, TEB_LEN)?.map_err(End::Limit)?;
        let top = bottom.wrapping_add(len.get());
        let sp = top.wrapping_add(FIRST_FRAME.wrapping_neg());
        let table = match tls {
            Some(dir) => self.thread_tls64(env, dir)?,
            None => Va::new(0),
        };
        // 番地の上の 32 ビットは、0 で埋まったページのまま。
        let words = [
            (STACK_BASE, top.get()),
            (STACK_LIMIT, bottom.get()),
            (FIBER, crate::win::kernel32::fiber::NOT_A_FIBER),
            (SELF, teb.get()),
            (PROCESS_ID, self.core.pid),
            (THREAD_ID, id),
            (TLS_POINTER, table.get()),
            (PEB, parameter.get()),
        ];
        words
            .into_iter()
            .map(|(at, value)| (teb.wrapping_add(at), value))
            .chain([(sp, GATE_FIRST)])
            .try_for_each(|(at, value)| abi::write_u32(process, env, at, value))
            .or_fault()?
            .map_err(|_| state("新しいスレッドの領域へ書けない"))?;
        let mut cpu = Cpu::new(u64::from(start.get()));
        for (reg, value) in [(Reg::Rsp, sp), (Reg::Rcx, parameter), (Reg::Rdx, start)] {
            cpu.set_reg(reg, u64::from(value.get()));
        }
        cpu.flags = ENTRY_FLAGS;
        cpu.fpu.set_control(THREAD_CONTROL);
        cpu.gs_base = u64::from(teb.get());
        Ok(WideTask { cpu, teb, levels: Vec::new() })
    }

    /// スレッドの TLS を置き、指し先の表 (番号 0 が実行ファイル) の番地を返す。
    ///
    /// # 契約
    /// - 前: `dir` は置いた実行ファイルの TLS のディレクトリ @caller
    /// - 拒む: 知らせる関数があるか、初めの内容を読めないか、資源が尽きれば `End`
    /// - 後: 初めの内容、0 の埋め草 (Windows は SizeOfZeroFill の分を消さず、前のヒープの内容が残る)、8 バイトの境に指し先の表 @test(sake::guests x64call::the_default_host_matches_windows)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 領域を取った後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, Tls) -> Result<Va, End>)]
    fn thread_tls64(&mut self, env: &mut Env<'_>, dir: Tls) -> Result<Va, End> {
        let process: ProcessId = self.core.process;
        if dir.callbacks != 0 && abi::read_value::<u32>(process, env, Va::new(dir.callbacks)).or_fault()?.map_err(|_| state("TLS の関数の表を読めない"))? != 0 {
            return Err(End::Unsupported(Unsupported::TlsCallbacks));
        }
        let template = usize::try_from(dir.end.wrapping_sub(dir.start)).map_err(|_| state("TLS の内容の長さ"))?;
        let data = abi::read_vec(process, env, Va::new(dir.start), template).or_fault()?.map_err(|_| state("TLS の初めの内容を読めない"))?;
        let content = u32::try_from(template).ok().and_then(|len| len.checked_add(dir.zero_fill)).ok_or(state("TLS の内容の長さ"))?;
        let at = align_up(content, 8).ok_or(state("TLS の内容の長さ"))?;
        let len = at.checked_add(8).and_then(PageLen::granules).ok_or(End::Limit(kome::Resource::BackingBytes))?;
        let block = self.allocate(env, len, Origin::ThreadTls)?.map_err(End::Limit)?;
        let table = block.wrapping_add(at);
        abi::write_bytes(process, env, block, &data).and_then(|()| abi::write_u32(process, env, table, block.get())).or_fault()?.map_err(|_| state("TLS の領域へ書けない"))?;
        Ok(table)
    }
}
