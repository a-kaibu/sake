//! プロファイラー (sake-meter) へ渡す互換層の情報: 境界の入口の枠、置いたイメージの範囲と名前、
//! API の引数の数、実装していない import、音の出力装置が止まった回数、スレッドの最後のエラー。

use sake_meter::{Frame, Gate, Meter};

use crate::win::modules::Module;
use crate::win::{GATE_FIRST, GATE_SLOT, GateTarget, Windows};
use crate::win::ole32::com;
use crate::pe::{Export, Exports};

impl Windows {
    /// 境界のアドレス `addr` の入口の枠: 実装している関数と COM の方法はその名前、他は入口の種類。
    ///
    /// # 契約
    /// - 後: `addr` の入口が実装している関数か COM の方法ならその名前の枠、他の入口はその種類、どの入口でもなければ Gate::Unknown @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, u32) -> Frame)]
    pub(crate) fn gate_frame(&self, addr: u32) -> Frame {
        let offset = addr.wrapping_sub(GATE_FIRST);
        let target = if offset.is_multiple_of(GATE_SLOT) { usize::try_from(offset / GATE_SLOT).ok().and_then(|index| self.core.gates.get(index)) } else { None };
        let spec = match target {
            None => return Frame::Gate(Gate::Unknown),
            Some(GateTarget::ThreadReturn) => return Frame::Gate(Gate::ThreadReturn),
            Some(GateTarget::CallbackReturn) => return Frame::Gate(Gate::CallbackReturn),
            Some(GateTarget::WaveService) => return Frame::Gate(Gate::WaveService),
            Some(GateTarget::TimerService) => return Frame::Gate(Gate::TimerService),
            Some(GateTarget::Attach) => return Frame::Gate(Gate::Attach),
            Some(GateTarget::Segmented | GateTarget::Procedure(_)) => return Frame::Gate(Gate::Segmented),
            Some(GateTarget::Missing { .. }) => return Frame::Gate(Gate::Missing),
            Some(GateTarget::ExceptionReturn | GateTarget::NestedException | GateTarget::NestedUnwind | GateTarget::BottomHandler) => return Frame::Gate(Gate::Exception),
            Some(GateTarget::Api(spec)) => Some(*spec),
            Some(GateTarget::Method(interface, slot)) => com::method(*interface, *slot),
        };
        spec.map_or(Frame::Gate(Gate::Unknown), |spec| Frame::Api { module: spec.module.name(), name: spec.name })
    }

    /// 境界のアドレス `addr` が実装している関数か COM の方法なら、そのモジュールと名前と引数の数。
    ///
    /// # 契約
    /// - 拒む: 関数か COM の方法の入口でなければ `None`
    /// - 後: その関数のモジュール・名前・引数の数 (stdcall で捨てる 4 バイトの数) @test(captured_calls_carry_arguments_and_results)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, u32) -> Option<(&str, &str, u8)>)]
    pub(crate) fn call_spec(&self, addr: u32) -> Option<(&'static str, &'static str, u8)> {
        let offset = addr.wrapping_sub(GATE_FIRST);
        if !offset.is_multiple_of(GATE_SLOT) {
            return None;
        }
        let spec = match usize::try_from(offset / GATE_SLOT).ok().and_then(|index| self.core.gates.get(index))? {
            GateTarget::Api(spec) => Some(*spec),
            GateTarget::Method(interface, slot) => com::method(*interface, *slot),
            GateTarget::ThreadReturn
            | GateTarget::CallbackReturn
            | GateTarget::WaveService
            | GateTarget::TimerService
            | GateTarget::Attach
            | GateTarget::Missing { .. }
            | GateTarget::ExceptionReturn
            | GateTarget::NestedException
            | GateTarget::NestedUnwind
            | GateTarget::BottomHandler
            | GateTarget::Segmented
            | GateTarget::Procedure(_) => None,
        }?;
        Some((spec.module.name(), spec.name, spec.args))
    }

    /// 入口を作った、実装していない import (実行ファイルと DLL の import と、`GetProcAddress` が返した入口)。
    ///
    /// # 契約
    /// - 後: 実装していない関数の入口のモジュールと名前を、入口を作った順に重複なく @test(missing_imports_are_listed_before_the_first_one_is_called)
    pub(crate) fn missing_imports(&self) -> Vec<(String, String)> {
        let mut found: Vec<(String, String)> = Vec::new();
        for target in &self.core.gates {
            if let GateTarget::Missing { module, symbol } = target
                && !found.iter().any(|(m, s)| m == module && s == symbol)
            {
                found.push((module.clone(), symbol.clone()));
            }
        }
        found
    }

    /// 開いている音の出力装置ごとの、止まった回数 (装置のハンドル、回数)。
    ///
    /// # 契約
    /// - 後: 開いている装置のハンドルと、その装置が鳴らすものを失って止まった回数 @test(the_device_counts_each_time_it_runs_dry)
    ///
    /// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<(u32, u64)>)]
    pub(crate) fn sound_starved(&self) -> Vec<(u32, u64)> {
        self.winmm.waves.iter().map(|(handle, wave)| (*handle, wave.device.starved())).collect()
    }

    /// スレッド `thread` の最後のエラーコード。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無いか、スレッド環境を読めなければ `End`
    /// - 後: スレッドの最後のエラーコード @test(captured_calls_carry_arguments_and_results)
    /// - 変える: env
    /// - 失敗: 変えうる env — 読むために借りるだけで、ゲストの状態は変えない
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す語はどの値でも (欄を返すだけ)
    #[flux_rs::spec(fn(&Self, &mut crate::win::Env, kome::ThreadId) -> Result<u32, crate::end::End>)]
    pub(crate) fn last_error_of(&self, env: &mut crate::win::Env<'_>, thread: kome::ThreadId) -> Result<u32, crate::end::End> {
        self.last_error(env, thread)
    }

    /// スレッド `thread` の開始関数。
    ///
    /// # 契約
    /// - 拒む: スレッドが無ければ `None`
    /// - 後: スレッドを作ったときの開始関数のアドレス @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, kome::ThreadId) -> Option<u32>)]
    pub(crate) fn thread_start(&self, thread: kome::ThreadId) -> Option<u32> {
        self.core.threads.get(&thread).map(|state| state.start)
    }

    /// 置いたイメージ (実行ファイルと DLL) の数。
    ///
    /// # 契約
    /// - 後: 置いた DLL の数に実行ファイルの一つを足した数 @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    #[flux_rs::spec(fn(&Self) -> usize)]
    pub(crate) const fn image_count(&self) -> usize {
        self.core.modules.len().saturating_add(1)
    }

    /// 置いたイメージ (実行ファイルと DLL) の基底と大きさ。
    ///
    /// # 契約
    /// - 後: 実行ファイルと、置いた DLL の、基底と大きさ (バイト) @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    ///
    /// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<(u32, u32)>)]
    pub(crate) fn image_ranges(&self) -> Vec<(u32, u32)> {
        let mut ranges = vec![(self.core.image_base, self.core.image_size)];
        ranges.extend(self.core.modules.iter().map(|module| (module.base, module.size)));
        ranges
    }

    /// 置いたイメージの名前と範囲、export の関数の名前を計測器へ伝える。
    ///
    /// # 契約
    /// - 後: 実行ファイルと置いた DLL の名前・基底・大きさと、その export の関数 (イメージの中を指すもの) の名前とアドレスを計測器へ伝える @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    /// - 変える: meter
    pub(crate) fn name_images(&self, meter: &mut dyn Meter) {
        meter.module(self.exe_file_name(), self.core.image_base, self.core.image_size);
        name_exports(meter, self.core.image_base, &self.core.image_exports);
        for module in &self.core.modules {
            let Module { name, base, size, .. } = module;
            meter.module(name, *base, *size);
            name_exports(meter, *base, module.exports());
        }
    }
}

/// 基底 `base` のイメージの export の関数の名前を計測器へ伝える (転送は除く)。
///
/// # 契約
/// - 後: 名前のある export のうち、イメージの中の位置を指すものの名前とアドレス (基底 + 位置) を計測器へ伝える
/// - 変える: meter
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn<M>(&mut M, u32, &Exports))]
fn name_exports<M: Meter + ?Sized>(meter: &mut M, base: u32, exports: &Exports) {
    let mut at = 0usize;
    while let Some((name, index)) = exports.names.get(at) {
        at = at.saturating_add(1);
        let entry = usize::try_from(index).ok().and_then(|index| exports.entries.get(index));
        match entry {
            Some(Some(Export::Code(rva))) => Meter::symbol(meter, base.wrapping_add(*rva), name),
            Some(Some(Export::Forward(_)) | None) | None => {}
        }
    }
}
