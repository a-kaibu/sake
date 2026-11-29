//! プロファイラー (sake-meter) へ渡す互換層の情報: 境界の入口の枠、置いたイメージの範囲と名前。

use sake_meter::{Frame, Gate, Meter};

use super::modules::Module;
use super::{GATE_FIRST, GATE_SLOT, GateTarget, Windows, api, com};
use crate::pe::{Export, Exports};

impl Windows {
    /// 境界のアドレス `addr` の入口の枠: 実装している関数と COM の方法はその名前、他は入口の種類。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: `addr` の入口が実装している関数か COM の方法ならその名前の枠、他の入口はその種類、どの入口でもなければ Gate::Unknown @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    pub(crate) fn gate_frame(&self, addr: u32) -> Frame {
        let offset = addr.wrapping_sub(GATE_FIRST);
        let target = if offset.is_multiple_of(GATE_SLOT) { usize::try_from(offset / GATE_SLOT).ok().and_then(|index| self.gates.get(index)) } else { None };
        let spec = match target {
            None => return Frame::Gate(Gate::Unknown),
            Some(GateTarget::ThreadReturn) => return Frame::Gate(Gate::ThreadReturn),
            Some(GateTarget::CallbackReturn) => return Frame::Gate(Gate::CallbackReturn),
            Some(GateTarget::WaveService) => return Frame::Gate(Gate::WaveService),
            Some(GateTarget::TimerService) => return Frame::Gate(Gate::TimerService),
            Some(GateTarget::Attach) => return Frame::Gate(Gate::Attach),
            Some(GateTarget::Missing { .. }) => return Frame::Gate(Gate::Missing),
            Some(GateTarget::ExceptionReturn | GateTarget::NestedException | GateTarget::NestedUnwind | GateTarget::BottomHandler) => return Frame::Gate(Gate::Exception),
            Some(GateTarget::Api(table, index)) => api::get(*table, *index),
            Some(GateTarget::Method(interface, slot)) => com::method(*interface, *slot),
        };
        spec.map_or(Frame::Gate(Gate::Unknown), |spec| Frame::Api { module: spec.module, name: spec.name })
    }

    /// スレッド `thread` の開始関数。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: スレッドが無ければ `None`
    /// - 後: スレッドを作ったときの開始関数のアドレス @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    pub(crate) fn thread_start(&self, thread: kome::ThreadId) -> Option<u32> {
        self.threads.get(&thread).map(|state| state.start)
    }

    /// 置いたイメージ (実行ファイルと DLL) の数。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 置いた DLL の数に実行ファイルの一つを足した数 @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    pub(crate) fn image_count(&self) -> usize {
        self.modules.len().saturating_add(1)
    }

    /// 置いたイメージ (実行ファイルと DLL) の基底と大きさ。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 実行ファイルと、置いた DLL の、基底と大きさ (バイト) @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    pub(crate) fn image_ranges(&self) -> Vec<(u32, u32)> {
        let mut ranges = vec![(self.image_base, self.image_size)];
        ranges.extend(self.modules.iter().map(|module| (module.base, module.size)));
        ranges
    }

    /// 置いたイメージの名前と範囲、export の関数の名前を計測器へ伝える。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 実行ファイルと置いた DLL の名前・基底・大きさと、その export の関数 (イメージの中を指すもの) の名前とアドレスを計測器へ伝える @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    /// - 変える: meter
    pub(crate) fn name_images(&self, meter: &mut dyn Meter) {
        meter.module(self.exe_file_name(), self.image_base, self.image_size);
        name_exports(meter, self.image_base, &self.image_exports);
        for module in &self.modules {
            let Module { name, base, size, .. } = module;
            meter.module(name, *base, *size);
            name_exports(meter, *base, module.exports());
        }
    }
}

/// 基底 `base` のイメージの export の関数の名前を計測器へ伝える (転送は除く)。
///
/// # 契約
/// - 前: なし
/// - 後: 名前のある export のうち、イメージの中の位置を指すものの名前とアドレス (基底 + 位置) を計測器へ伝える
/// - 変える: meter
fn name_exports(meter: &mut dyn Meter, base: u32, exports: &Exports) {
    for (name, index) in &exports.names {
        let entry = usize::try_from(*index).ok().and_then(|index| exports.entries.get(index));
        match entry {
            Some(Some(Export::Code(rva))) => meter.symbol(base.wrapping_add(*rva), name),
            Some(Some(Export::Forward(_)) | None) | None => {}
        }
    }
}
