//! 32 ビットの関数の途中で x64 の手続きを呼び、戻ったら続ける所。
//!
//! 続き ([`crate::win::callback::Then`]) は 32 ビットの手続きと同じものを使う。手続きは、止まっている x64 のコードのスタックの下で動く。

use sake_kernel32_core::memory::regions::Region;
use kome::ThreadId;
use sake_cpu::exec::MemFault;
use sake_save::Save;
use sake_win64::call::{Entry, Observing, copy_below, entry_frame, observed};
use sake_win64::message;
use sake_win64::types::Kind;
use sake_x64::{Cpu, Reg, XmmReg};

use super::gate::{Level, copy_word, near};
use super::threads::TEB64_LAST_ERROR;
use crate::end::End;
use crate::guest::Va;
use crate::win::callback::Arg;
use crate::win::env::abi::{self, Guest};
use crate::win::{Env, GateTarget, TEB_LAST_ERROR, Windows, state};

/// ウィンドウの手続きの引数 `args` の LPARAM が指す、長さ `len` の中身の形。文字列はどちらの幅でも同じ。
fn block_shape(args: &[Arg], len: usize) -> Result<Kind, End> {
    let value = |index: usize| match args.get(index) {
        Some(Arg::Value(value) | Arg::Signed(value)) => Ok(*value),
        Some(Arg::Exact(value)) => sake_win64::message::narrow(*value).map_err(|_| state("x64 の手続きへ渡すメッセージの番号と WPARAM")),
        Some(Arg::Pointer(_) | Arg::Double(_) | Arg::Block(_) | Arg::Record(_) | Arg::Linked { .. } | Arg::Frame(_) | Arg::Cleared { .. } | Arg::Shaped { .. }) | None => Err(state("x64 の手続きへ渡す中身の形")),
    };
    match message::lparam(message::Sent { message: value(1)?, wparam: value(2)? }) {
        message::Lparam::Pointed(shape) => Ok(shape),
        message::Lparam::Plain => Ok(Kind::Same(len)),
        message::Lparam::Unknown => Err(state("x64 の手続きへ渡すメッセージの中身の形")),
    }
}

/// x64 の手続きのスタックに置いた中身 (引数の順)。
pub(in crate::win) struct Placed {
    /// 場所と長さ (x64 の形)。
    pub(in crate::win) blocks: Vec<(Va, usize)>,
    /// 形。
    pub(in crate::win) shapes: Vec<Kind>,
}

/// 中身を置いた後の、x64 の手続きへ移すのに要るもの。
#[derive(Clone, Debug, Save)]
pub(in crate::win) struct WideFrame {
    /// 中身の下のスタックの先頭。
    pub(in crate::win) top: u64,
    /// 引数 (左から)。
    pub(in crate::win) values: Vec<u64>,
    /// XMM にも置く倍精度の引数 (引数の番号とビット列)。
    doubles: Vec<(u8, u64)>,
    /// 手続きの答えが 32 ビットに収まるか確かめるか。
    signed: bool,
}

impl Windows {
    /// `target` が x64 の手続きか: x64 のプログラムの中で、32 ビットの DLL の中でも、32 ビットの関数の入口でもない番地。
    ///
    /// # 契約
    /// - 後: 32 ビットのプロセスなら偽 @test(sake::guests x64fls::the_default_host_matches_windows) @test(sake::guests fls::the_default_host_matches_windows)
    pub(in crate::win) fn wide_code(&self, target: u32) -> bool {
        if !self.is_wide() {
            return false;
        }
        match self.target_at(target) {
            Some(gate) => matches!(gate, GateTarget::PortableImport(_)),
            None => !self.core.modules.iter().any(|module| !module.word.is_wide() && Region { base: module.base, len: module.image.size }.contains(target)),
        }
    }

    /// 32 ビットの関数の中のスレッドを、x64 の手続き `target` の初めへ移す。スレッドは続けない。
    ///
    /// # 契約
    /// - 前: `target` は [`Windows::wide_code`] の番地 @caller
    /// - 拒む: ウィンドウの手続きの LPARAM でないか形の分からない中身の引数か、x64 の形のスレッドでなければ `End`。スタックへ書けなければ `Ok(Err(fault))` で、何も移さない
    /// - 後: 引数は RCX・RDX・R8・R9 とスタック、戻り先は手続きの戻り先の入口。中身は x64 の形にしてスタックに置き、置いた場所と長さと形を返す。[`Arg::Signed`] は符号を広げる。最後のエラーは 32 ビットの側の値 @test(sake::guests x64fls::the_default_host_matches_windows) @test(sake::guests x64window::the_default_host_matches_windows) @test(sake::guests x64gui::the_default_host_matches_windows)
    /// - 失敗: 変えうる env — スタックへ書いた後で止まる
    pub(in crate::win) fn enter_wide(&mut self, env: &mut Env<'_>, thread: ThreadId, target: u32, args: &[Arg]) -> Result<Result<Placed, MemFault>, End> {
        let (frame, placed) = match self.lay_wide(env, thread, args)? {
            Ok(laid) => laid,
            Err(fault) => return Ok(Err(fault)),
        };
        Ok(self.jump_wide(env, thread, target, &frame)?.map(|()| placed))
    }

    /// 引数 `args` の中身を x64 のスタックの下に置く。
    ///
    /// # 契約
    /// - 拒む: [`Windows::enter_wide`] と同じ
    /// - 後: 中身は x64 の形で置き、引数の値を並べる @test(sake::guests x64window::the_default_host_matches_windows)
    /// - 失敗: 変えうる env — スタックへ書いた後で止まる
    pub(in crate::win) fn lay_wide(&mut self, env: &mut Env<'_>, thread: ThreadId, args: &[Arg]) -> Result<Result<(WideFrame, Placed), MemFault>, End> {
        let process = self.core.process;
        let task = self.task_wide(thread)?;
        let (rip, mut top) = (task.cpu.rip, task.cpu.reg(Reg::Rsp));
        let mut values = Vec::new();
        let (mut blocks, mut shapes) = (Vec::new(), Vec::new());
        let mut doubles = Vec::new();
        let mut number = 0_u8;
        for arg in args {
            match arg {
                Arg::Value(value) => values.push(u64::from(*value)),
                Arg::Signed(value) => values.push(i64::from(value.cast_signed()).cast_unsigned()),
                Arg::Pointer(value) | Arg::Exact(value) => values.push(*value),
                Arg::Double(bits) => {
                    if number < 4 {
                        doubles.push((number, *bits));
                    }
                    values.push(*bits);
                }
                Arg::Shaped { wide, .. } => values.push(*wide),
                Arg::Frame(_) | Arg::Cleared { .. } => continue,
                Arg::Block(bytes) | Arg::Record(bytes) | Arg::Linked { bytes, .. } => {
                    // 長さの違う中身を繋いで持つのは、wParam が 0 でない WM_NCCALCSIZE の NCCALCSIZE_PARAMS と WINDOWPOS。
                    let content = if matches!(arg, Arg::Linked { .. }) {
                        message::Content::CalcSize(bytes)
                    } else if matches!(arg, Arg::Record(_)) {
                        message::Content::Shaped(bytes, Kind::Same(bytes.len()))
                    } else {
                        message::Content::Shaped(bytes, block_shape(args, bytes.len())?)
                    };
                    let laid = message::lay(content, top).map_err(|_| state("x64 の手続きへ渡す中身の形"))?;
                    top = laid.at;
                    let at = Va::new(near(rip, top)?);
                    if let Err(fault) = abi::write_bytes(process, env, at, &laid.bytes).or_fault()? {
                        return Ok(Err(fault));
                    }
                    values.push(top);
                    blocks.push((at, laid.back));
                    shapes.push(laid.shape);
                }
            }
            number = number.saturating_add(1);
        }
        let signed = args.iter().any(|arg| matches!(arg, Arg::Signed(_) | Arg::Exact(_) | Arg::Shaped { .. }));
        Ok(Ok((WideFrame { top, values, doubles, signed }, Placed { blocks, shapes })))
    }

    /// [`Windows::lay_wide`] の後の見張りの引数の構造体 (引数を後ろから並べたもの) を置き、見張りを呼ぶ枠を返す。
    ///
    /// # 契約
    /// - 後: 構造体は `frame` の中身の下で、値は `(0, 0, 番地)` @test(sake::guests x64callsend::the_default_host_matches_windows)
    /// - 失敗: 変えうる env — スタックへ書いた後で止まる
    pub(in crate::win) fn lay_observed(&mut self, env: &mut Env<'_>, thread: ThreadId, frame: &WideFrame, blocks: &[(Va, usize)]) -> Result<Result<WideFrame, MemFault>, End> {
        let process = self.core.process;
        let rip = self.task_wide(thread)?.cpu.rip;
        let [hwnd, message, wparam, mut lparam] = frame.values[..] else { return Err(state("見張りは引数が四つの手続きに掛ける")) };
        let mut top = frame.top;
        // 引数の中身を指す LPARAM には、見張り用の写しを渡す ([`Windows::call_guest`] の 32 ビットと同じ)。
        let pointed = Va::new(near(rip, lparam)?);
        if let Some((_, length)) = blocks.iter().find(|(at, _)| *at == pointed) {
            let mut bytes = vec![0; *length];
            if let Err(fault) = abi::read_into(process, env, pointed, &mut bytes).or_fault()? {
                return Ok(Err(fault));
            }
            top = copy_below(top, bytes.len()).ok_or(state("引数の中身の写しを置くスタック"))?;
            if let Err(fault) = abi::write_bytes(process, env, Va::new(near(rip, top)?), &bytes).or_fault()? {
                return Ok(Err(fault));
            }
            lparam = top;
        }
        let (top, words) = observed(Observing { top, arguments: [hwnd, message, wparam, lparam] }).ok_or(state("見張りの構造体を置くスタック"))?;
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        if let Err(fault) = abi::write_bytes(process, env, Va::new(near(rip, top)?), &bytes).or_fault()? {
            return Ok(Err(fault));
        }
        Ok(Ok(WideFrame { top, values: vec![0, 0, top], doubles: Vec::new(), signed: false }))
    }

    /// 置き終えた枠 `frame` で x64 の手続き `target` の初めへ移す。
    ///
    /// # 契約
    /// - 後: [`Windows::enter_wide`] と同じ @test(sake::guests x64window::the_default_host_matches_windows)
    /// - 失敗: 変えうる env — スタックへ書いた後で止まる
    pub(in crate::win) fn jump_wide(&mut self, env: &mut Env<'_>, thread: ThreadId, target: u32, frame: &WideFrame) -> Result<Result<(), MemFault>, End> {
        let process = self.core.process;
        let back = self.gate_address(GateTarget::CallbackReturn).ok_or(state("手続きの戻り先の入口"))?;
        let narrow_teb = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.teb;
        let task = self.task_wide(thread)?;
        let (rip, rsp, teb) = (task.cpu.rip, task.cpu.reg(Reg::Rsp), task.teb);
        let (entry, words) = entry_frame(Entry { rsp: frame.top, back: u64::from(back) }, &frame.values);
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        if let Err(fault) = abi::write_bytes(process, env, Va::new(near(rip, entry)?), &bytes).or_fault()? {
            return Ok(Err(fault));
        }
        copy_word(process, env, narrow_teb.wrapping_add(TEB_LAST_ERROR), teb.wrapping_add(TEB64_LAST_ERROR))?;
        let task = self.task_wide(thread)?;
        for (reg, value) in [Reg::Rcx, Reg::Rdx, Reg::R8, Reg::R9].into_iter().zip(&frame.values) {
            task.cpu.set_reg(reg, *value);
        }
        for (number, bits) in &frame.doubles {
            task.cpu.set_xmm(XmmReg::from_bits(*number), u128::from(*bits));
        }
        task.cpu.set_reg(Reg::Rsp, entry);
        task.cpu.rip = u64::from(target);
        task.levels.push(Level::Called { rip, rsp, signed: frame.signed });
        Ok(Ok(()))
    }

    /// x64 のコードが手続きの戻り先の入口に来た。呼んだ手続きの中なら、その外側の止まった所へ戻す。
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無いか、最後のエラーを写せなければ `End`
    /// - 後: 呼んだ手続きの中でなければ偽で、何も変えない。中なら真で、RIP と RSP は呼ぶ前の値、32 ビットの側の EAX は RAX の下の 32 ビット、最後のエラーは手続きの残した値。他のレジスタと浮動小数点の設定は手続きの残したまま @test(sake::guests x64fls::the_default_host_matches_windows)
    /// - 失敗: 変えうる env — 理由を覚える
    pub(super) fn left_callback(&mut self, env: &mut Env<'_>, thread: ThreadId, cpu: &Cpu) -> Result<bool, End> {
        let task = self.task_wide(thread)?;
        let Some(Level::Called { rip, rsp, signed }) = task.levels.last() else { return Ok(false) };
        let (rip, rsp, signed, teb) = (*rip, *rsp, *signed, task.teb);
        task.levels.pop();
        task.cpu.rip = rip;
        task.cpu.set_reg(Reg::Rsp, rsp);
        let (result, high) = crate::win::ticks::return_words_64(cpu.reg(Reg::Rax));
        // ウィンドウの手続きの答え (LRESULT) は番地の幅の値。32 ビットの値を符号で広げたものでなければ、呼んだ側へそのまま渡す。
        if signed && high != 0 && i64::from(result.cast_signed()).cast_unsigned() != cpu.reg(Reg::Rax) {
            self.task_wide(thread)?.from_guest = Some(cpu.reg(Reg::Rax));
        }
        let narrow = self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
        narrow.cpu.set_reg(sake_cpu::Reg::Eax, result);
        let narrow_teb = narrow.teb;
        copy_word(self.core.process, env, teb.wrapping_add(TEB64_LAST_ERROR), narrow_teb.wrapping_add(TEB_LAST_ERROR))?;
        Ok(true)
    }
}
