//! ゲストの呼び出しの連なりの標本 (プロファイラーのゲストの関数の枠)。
//!
//! ゲストの実行ファイルは記号を持たないことが多く、フレームポインタも当てにならない。そこで、
//! スタックの語のうち「置いたイメージの中を指し、その直前のバイトが `call` 命令として解読できる」
//! ものを戻り先と見なす。直接の `call rel32` と、絶対番地の間接の `call [addr]` (import の表を
//! 通す呼び出し) は呼び先が分かる。呼び先が置いたイメージの中なら、その入口が一つ内側の位置
//! (最初は実行中のアドレス) より前の近くにあるときだけ受け入れる (古い戻り先を捨てる)。呼び先が
//! 境界の入口 (実装している API) なら、内側に手続きからの戻り先 (呼び返しの境界の入口) を見た
//! ときだけ、その API がゲストを呼び返している (窓の手続きなど) として API の枠にする。レジスタを通す間接の `call` は呼び先が分からないので、戻り先そのものを枠にする。
//!
//! 読むのはスタックの先頭から [`SCAN_BYTES`] バイトまでで、読めない所で止まる。ゲストの状態は
//! 変えない (読むだけで、実行の結果に関わらない。crates/sake/tests/profile.rs が確かめる)。

use sake_kernel32_core::memory::regions::{At, Region, page_of};
use sake_num::Clamped;
use sake_cpu::decode::decode;
use sake_cpu::exec::Bus;
use sake_cpu::inst::{AddrSize, MemRef, Op, Place, Seg, Target};
use sake_cpu::{Cpu, Reg};
use sake_meter::{Frame, Gate, Guest};

/// スタックを読む長さ (バイト)。
pub const SCAN_BYTES: u32 = 4096;
/// 連なりの段の上限。
pub const MAX_FRAMES: usize = 48;
/// 直接の呼び先から、一つ内側の位置までの距離の上限 (これより大きな関数は無いと見なす)。
pub const MAX_FUNCTION: u32 = 1 << 20;
/// `call` 命令の長さの上限 (前置きの無い `FF /2` と SIB と 32 ビットの変位で 7 バイト)。
const MAX_CALL: usize = 7;

/// 戻り先 `ret` の直前の命令が `call` なら、その長さと、呼び先が分かればその呼び先 (直接の呼び出し
/// の行き先、絶対番地の間接の呼び出しならその番地の今の値)。
///
/// # 契約
/// - 拒む: 直前のバイトが読めない、どの長さでも戻り先で終わる `call` に解読できなければ `None`
/// - 後: 戻り先 `ret` で終わる `call` の長さと、直接の呼び出しなら行き先、絶対番地の間接の呼び出しで番地が読めればその値 @test(a_call_before_a_return_address_is_recognised)
#[flux_rs::spec(fn<B>(&mut B, u32) -> Option<(u32, Option<u32>)>)]
pub fn call_before<B: Bus>(bus: &mut B, ret: u32) -> Option<(u32, Option<u32>)> {
    let mut bytes = [0u8; MAX_CALL];
    let start = ret.checked_sub(7)?;
    // Flux は Result の `.ok()?` で内部エラーになる (docs/flux.md)。match で読む。
    match bus.fetch(start, &mut bytes) {
        Ok(()) => {}
        Err(_) => return None,
    }
    // 短い順に見る (長い方の途中のバイトが短い call に見えることはあるが、どれも戻り先で終わる call)。
    let mut len = 2;
    let found = loop {
        if len > MAX_CALL {
            break None;
        }
        if let Some(found) = call_of(&bytes, ret, len) {
            break Some(found);
        }
        len = len.saturating_add(1);
    };
    let (width, target) = found?;
    Some((width, entry_of(bus, target)))
}

/// 戻り先 `ret` の直前の `bytes` (末尾が戻り先の直前) の、最後の `len` バイトが `call` なら、その長さと行き先。
///
/// # 契約
/// - 拒む: 最後の `len` バイトが、ちょうどその長さの `call` に解読できなければ `None`
/// - 後: その `call` の長さ (バイト) と行き先 @test(a_call_before_a_return_address_is_recognised)
fn call_of(bytes: &[u8], ret: u32, len: usize) -> Option<(u32, Target)> {
    let code = bytes.get(bytes.len().saturating_sub(len)..)?;
    let Ok(width) = u32::try_from(len) else { return None };
    let Ok(inst) = decode(code, At { base: ret, offset: width }.back()) else { return None };
    let Op::Call { target } = inst.op else { return None };
    (usize::from(inst.len) == len).then_some((width, target))
}

/// `call` の行き先 `target` の番地: 直接ならその番地、絶対番地の間接ならその番地の今の値。
///
/// # 契約
/// - 拒む: レジスタか、絶対番地でない間接の呼び出し、番地が読めなければ `None`
/// - 後: 直接の呼び出しの行き先か、絶対番地の間接の呼び出しの番地の値 @test(a_call_before_a_return_address_is_recognised)
#[flux_rs::spec(fn<B>(&mut B, Target) -> Option<u32>)]
fn entry_of<B: Bus>(bus: &mut B, target: Target) -> Option<u32> {
    match target {
        Target::Direct(entry) => Some(entry),
        // 16 ビットの番地でも、基底と指標の無い変位 (0 から 0xFFFF) がそのまま番地になる。
        Target::Indirect(Place::Mem(MemRef { seg: Seg::Flat, base: None, index: None, disp, addr: AddrSize::A32 | AddrSize::A16 })) => {
            let mut word = [0u8; 4];
            match bus.load(disp, &mut word) {
                Ok(()) => Some(u32::from_le_bytes(word)),
                Err(_) => None,
            }
        }
        Target::Indirect(Place::Mem(_) | Place::Reg(_)) => None,
    }
}

/// `addr` が置いたイメージ (`images` の基底と大きさ) のどれかの中か。
///
/// # 契約
/// - 後: `addr` を含む範囲が `images` にあるか @test(a_call_before_a_return_address_is_recognised)
#[must_use]
pub fn in_images(images: &[(u32, u32)], addr: u32) -> bool {
    images.iter().any(|&(base, len)| Region { base, len }.contains(addr))
}

/// ゲストの呼び出しの連なり (外側から内側の順)。見つからなければ、実行中の頁だけ。`gate` は境界の
/// アドレスを、その入口の枠にする ([`crate::win::Windows::gate_frame`])。
///
/// # 契約
/// - 後: スタックの先頭から SCAN_BYTES バイトを、読める所かスレッドの開始関数からの戻り先 (境界の入口) まで読み、置いたイメージの中を指して直前が call の語を戻り先として、内側から順に受け入れた関数の枠を外側から並べる。呼び先がイメージの中なら一つ内側の位置より前の MAX_FUNCTION 以内のときだけ受け入れてその関数、境界の API なら内側に呼び返しの戻り先を見たときだけその API の枠、呼び先が分からなければ戻り先の枠。開始関数からの戻り先に届けば、開始関数 `start` を一つ内側の位置より前の MAX_FUNCTION 以内のときだけ一番外の枠にする。一つも無ければ実行中の頁 @test(a_call_before_a_return_address_is_recognised) @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
#[flux_rs::spec(fn<B, F>(&Cpu, &mut B, &[(u32, u32)], Option<u32>, F) -> Vec<Frame>)]
pub fn stack<B: Bus, F: Fn(u32) -> Frame>(cpu: &Cpu, bus: &mut B, images: &[(u32, u32)], start: Option<u32>, gate: F) -> Vec<Frame> {
    let mut frames = Vec::new();
    let mut inner = cpu.eip;
    // 内側に呼び返しの戻り先 (手続きから戻る境界の入口) を見た。
    let mut called_back = false;
    let esp = cpu.reg(Reg::Esp);
    let mut offset = 0u32;
    while offset < SCAN_BYTES && frames.len() < MAX_FRAMES {
        let Some(ret) = word_at(bus, At { base: esp, offset }.address()) else { break };
        offset = offset.saturating_add(4);
        if !in_images(images, ret) {
            let entry = gate(ret);
            called_back = called_back || matches!(entry, Frame::Gate(Gate::CallbackReturn));
            // スタックの底: 開始関数から戻る所。
            if matches!(entry, Frame::Gate(Gate::ThreadReturn)) {
                if let Some(frame) = start_frame(start, inner) {
                    frames.push(frame);
                }
                break;
            }
            continue;
        }
        if let Some((len, frame)) = accepted(bus, images, &gate, ret, inner, called_back) {
            // 呼び返しの戻り先は、その外の API 一つにだけ使う。
            called_back = called_back && !matches!(frame, Frame::Api { .. });
            frames.push(frame);
            inner = At { base: ret, offset: len }.back();
        }
    }
    if frames.is_empty() {
        frames.push(Frame::Guest(Guest::Page(u32::clamped(page_of(u64::from(cpu.eip))))));
    }
    frames.reverse();
    frames
}

/// 止まった所の呼び出しの連なり (外側から内側の順)。境界の入口 (イメージの外) で止まったなら、
/// スタックの先頭の戻り先から呼び出し元の連なりを読み、一番内側にその入口の枠を足す。
///
/// # 契約
/// - 後: EIP がイメージの外でスタックの先頭の語がイメージの中を指すなら、EIP をその語に、ESP を 4 つ先にした状態の [`stack`] に `gate(EIP)` を足したもの。他は [`stack`] @test(an_unsupported_stop_names_its_caller_stack)
#[flux_rs::spec(fn<B, F>(&Cpu, &mut B, &[(u32, u32)], Option<u32>, F) -> Vec<Frame>)]
pub fn stop_stack<B: Bus, F: Fn(u32) -> Frame>(cpu: &Cpu, bus: &mut B, images: &[(u32, u32)], start: Option<u32>, gate: F) -> Vec<Frame> {
    let esp = cpu.reg(Reg::Esp);
    match word_at(bus, esp).filter(|ret| !in_images(images, cpu.eip) && in_images(images, *ret)) {
        Some(ret) => {
            let mut caller = *cpu;
            caller.eip = ret;
            caller.set_reg(Reg::Esp, esp.wrapping_add(4));
            let mut frames = stack(&caller, bus, images, start, &gate);
            frames.push(gate(cpu.eip));
            frames
        }
        None => stack(cpu, bus, images, start, gate),
    }
}

/// 番地 `addr` の 4 バイトの語。
///
/// # 契約
/// - 拒む: 読めなければ `None`
/// - 後: `addr` から読んだ 4 バイトの小さい方から並べた語 @test(a_call_before_a_return_address_is_recognised)
#[flux_rs::spec(fn<B>(&mut B, u32) -> Option<u32>)]
fn word_at<B: Bus>(bus: &mut B, addr: u32) -> Option<u32> {
    let mut word = [0u8; 4];
    match bus.load(addr, &mut word) {
        Ok(()) => Some(u32::from_le_bytes(word)),
        Err(_) => None,
    }
}

/// スタックの底で、開始関数 `start` を一番外の関数の枠にするか。
///
/// # 契約
/// - 拒む: 開始関数が分からないか、一つ内側の位置 `inner` より後か MAX_FUNCTION 以上前なら `None`
/// - 後: 開始関数の枠 @test(a_call_before_a_return_address_is_recognised)
fn start_frame(start: Option<u32>, inner: u32) -> Option<Frame> {
    let start = start?;
    (start <= inner && Region { base: start, len: MAX_FUNCTION }.contains(inner)).then_some(Frame::Guest(Guest::Entry(start)))
}

/// イメージの中の戻り先 `ret` を受け入れるなら、その `call` の長さと枠。
///
/// # 契約
/// - 拒む: 直前が call でない、イメージの中の呼び先が一つ内側の位置 `inner` より後か MAX_FUNCTION 以上前、呼び先が境界の API でも内側に呼び返しの戻り先を見ていない (`called_back` でない)、境界の他の入口なら `None`
/// - 後: 呼び先がイメージの中ならその関数、境界の API ならその API、呼び先が分からなければ戻り先の枠と、call の長さ @test(a_call_before_a_return_address_is_recognised)
#[flux_rs::spec(fn<B, F>(&mut B, &[(u32, u32)], &F, u32, u32, bool) -> Option<(u32, Frame)>)]
fn accepted<B: Bus, F: Fn(u32) -> Frame>(bus: &mut B, images: &[(u32, u32)], gate: &F, ret: u32, inner: u32, called_back: bool) -> Option<(u32, Frame)> {
    let (len, entry) = call_before(bus, ret)?;
    let Some(entry) = entry else { return Some((len, Frame::Guest(Guest::Called(ret)))) };
    if in_images(images, entry) {
        let near = entry <= inner && Region { base: entry, len: MAX_FUNCTION }.contains(inner);
        return near.then_some((len, Frame::Guest(Guest::Entry(entry))));
    }
    let frame = gate(entry);
    (called_back && matches!(frame, Frame::Api { .. })).then_some((len, frame))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use sake_cpu::exec::{MemFault, Access, Cause};

    /// 0 から始まる平らなメモリ。
    struct Flat(Vec<u8>);

    impl Bus for Flat {
        fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
            let start = usize::try_from(addr).unwrap();
            let src = self.0.get(start..start.saturating_add(out.len())).ok_or(MemFault { addr, access: Access::Read, cause: Cause::NotPresent })?;
            out.copy_from_slice(src);
            Ok(())
        }
        fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
            self.load(addr, out)
        }
        fn store(&mut self, addr: u32, _data: &[u8]) -> Result<(), MemFault> {
            Err(MemFault { addr, access: Access::Write, cause: Cause::NotPresent })
        }
    }

    fn put(memory: &mut Flat, at: usize, bytes: &[u8]) {
        memory.0[at..at.saturating_add(bytes.len())].copy_from_slice(bytes);
    }

    /// `at` から続けて語 `words` を書く。
    fn put_words(memory: &mut Flat, at: usize, words: &[u32]) {
        put(memory, at, &sake_mem::guest::le_bytes(words));
    }

    #[test]
    fn a_call_before_a_return_address_is_recognised() {
        let mut memory = Flat(vec![0x90; 0x3000]);
        // 0x1000: main が 0x1100 (f) を直接呼ぶ。戻り先 0x1005。
        put(&mut memory, 0x1000, &[0xE8, 0xFB, 0x00, 0x00, 0x00]);
        // 0x1100: f が eax の指す関数を間接に呼ぶ。戻り先 0x1102。
        put(&mut memory, 0x1100, &[0xFF, 0xD0]);
        // 0x1200: [ebx+8] の間接の呼び出し (3 バイト)。戻り先 0x1203。
        put(&mut memory, 0x1200, &[0xFF, 0x53, 0x08]);
        // 0x1300: call [0x00002000] (6 バイト、import の表)。表の値は 0x1400。戻り先 0x1306。
        put(&mut memory, 0x1300, &[0xFF, 0x15, 0x00, 0x20, 0x00, 0x00]);
        put(&mut memory, 0x2000, &0x1400u32.to_le_bytes());
        // 0x1310: call [0x00002004] (表の値は境界の API 0x7FF00010)。戻り先 0x1316。
        put(&mut memory, 0x1310, &[0xFF, 0x15, 0x04, 0x20, 0x00, 0x00]);
        put(&mut memory, 0x2004, &0x7FF0_0010u32.to_le_bytes());
        for (back, found) in [
            (0x1005, Some((5, Some(0x1100)))),
            (0x1102, Some((2, None))),
            (0x1203, Some((3, None))),
            (0x1306, Some((6, Some(0x1400)))),
            (0x1316, Some((6, Some(0x7FF0_0010)))),
            (0x1004, None),
            (3, None),
        ] {
            assert_eq!(call_before(&mut memory, back), found, "{back:#x}");
        }
        let images = [(0x1000, 0x1000)];
        assert!(in_images(&images, 0x1fff) && !in_images(&images, 0x2000) && !in_images(&images, 0xfff));
        let api = Frame::Api { module: "user32", name: "DispatchMessageA" };
        let gate = |addr: u32| match addr {
            0x7FF0_0010 => api,
            0x7FF0_0020 => Frame::Gate(Gate::CallbackReturn),
            _ => Frame::Gate(Gate::Unknown),
        };
        // スタック (0x2800 から): 間接の戻り先 0x1102、関係のない値、main への戻り先 0x1005。実行中は 0x1500。
        let mut cpu = Cpu::new(0x1500);
        cpu.set_reg(Reg::Esp, 0x2800);
        put_words(&mut memory, 0x2800, &[0x1102, 0x1234_5678, 0x1005]);
        // 0x1005 の呼び先 0x1100 は、一つ内側の位置 (0x1100 の call) より前: 受け入れる。
        assert_eq!(stack(&cpu, &mut memory, &images, None, gate), vec![Frame::Guest(Guest::Entry(0x1100)), Frame::Guest(Guest::Called(0x1102))]);
        // 呼び先が実行中のアドレスより後なら古い戻り先として捨てる。
        cpu.set_reg(Reg::Esp, 0x2808);
        cpu.eip = 0x1050;
        assert_eq!(stack(&cpu, &mut memory, &images, None, gate), vec![Frame::Guest(Guest::Page(0x1000))]);
        cpu.eip = 0x1150;
        assert_eq!(stack(&cpu, &mut memory, &images, None, gate), vec![Frame::Guest(Guest::Entry(0x1100))]);
        // import の表を通した呼び出し: イメージの中の呼び先はその関数。境界の API は、内側に呼び返しの
        // 戻り先が無ければ (古い戻り先) 捨てる。
        put_words(&mut memory, 0x2900, &[0x1306, 0x1316]);
        cpu.set_reg(Reg::Esp, 0x2900);
        cpu.eip = 0x1420;
        assert_eq!(stack(&cpu, &mut memory, &images, None, gate), vec![Frame::Guest(Guest::Entry(0x1400))]);
        // 呼び返しの戻り先の外側なら、API がゲストを呼び返している。
        put_words(&mut memory, 0x2904, &[0x7FF0_0020, 0x1316]);
        assert_eq!(stack(&cpu, &mut memory, &images, None, gate), vec![api, Frame::Guest(Guest::Entry(0x1400))]);
        // API でない入口の呼び先は捨てる。
        assert_eq!(stack(&cpu, &mut memory, &images, None, |addr| if addr == 0x7FF0_0020 { Frame::Gate(Gate::CallbackReturn) } else { Frame::Gate(Gate::Missing) }), vec![Frame::Guest(Guest::Entry(0x1400))]);
        // スタックの底 (開始関数からの戻り先) に届けば、開始関数を一番外にしてそこで止める。
        put_words(&mut memory, 0x2a00, &[0x7FF0_0000, 0x1005]);
        let bottom = |addr: u32| if addr == 0x7FF0_0000 { Frame::Gate(Gate::ThreadReturn) } else { gate(addr) };
        cpu.set_reg(Reg::Esp, 0x2a00);
        cpu.eip = 0x1010;
        assert_eq!(stack(&cpu, &mut memory, &images, Some(0x1000), bottom), vec![Frame::Guest(Guest::Entry(0x1000))]);
        // 開始関数が実行中のアドレスより後なら (古い値) 付けない。
        assert_eq!(stack(&cpu, &mut memory, &images, Some(0x1800), bottom), vec![Frame::Guest(Guest::Page(0x1000))]);
        // イメージの外の値は見ない。
        assert_eq!(stack(&cpu, &mut memory, &[], None, gate), vec![Frame::Guest(Guest::Page(0x1000))]);
        // スタックが読めなければ実行中の頁。
        cpu.set_reg(Reg::Esp, 0xFFFF_0000);
        assert_eq!(stack(&cpu, &mut memory, &images, None, gate), vec![Frame::Guest(Guest::Page(0x1000))]);
    }

    /// 順に並べた関数 `at` の入口。
    fn function(at: u32) -> u32 {
        at.saturating_mul(0x100).saturating_add(0x1000)
    }

    proptest! {
        /// 直接の呼び出しの連なりは、間にどんなイメージの外の語があっても、外側から順の関数になる。境界の入口で止まれば、
        /// その枠が一番内側に付く。
        #[test]
        fn a_chain_of_direct_calls_is_read_from_the_stack(depth in 0u32..12, noise in prop::collection::vec(prop::collection::vec(0x8000_0000u32.., 0..4), 12)) {
            let mut memory = Flat(vec![0x90; 0x4000]);
            let images = [(0x1000, 0x1000)];
            // 関数 at は入口の 0x10 後で次の関数を呼ぶ (E8 と、戻り先からの隔たり)。
            let back = |at: u32| function(at).saturating_add(0x15);
            for at in 0..=depth {
                let start = usize::try_from(back(at).saturating_sub(5)).unwrap();
                put(&mut memory, start, &[0xE8]);
                put_words(&mut memory, start.saturating_add(1), &[function(at.saturating_add(1)).wrapping_sub(back(at))]);
                prop_assert_eq!(call_before(&mut memory, back(at)), Some((5, Some(function(at.saturating_add(1))))));
            }
            let mut words = Vec::new();
            for (at, noise) in (0..depth).rev().zip(&noise) {
                words.extend_from_slice(noise);
                words.push(back(at));
            }
            put_words(&mut memory, 0x3004, &words);
            put_words(&mut memory, 0x3000, &[back(depth)]);
            let gate = |addr: u32| if addr == 0x7FF0_0010 { Frame::Gate(Gate::Missing) } else { Frame::Gate(Gate::Unknown) };
            let mut frames: Vec<Frame> = (1..=depth).map(|at| Frame::Guest(Guest::Entry(function(at)))).collect();
            if frames.is_empty() {
                frames.push(Frame::Guest(Guest::Page(0x1000)));
            }
            let mut cpu = Cpu::new(back(depth));
            cpu.set_reg(Reg::Esp, 0x3004);
            prop_assert_eq!(&stack(&cpu, &mut memory, &images, None, gate), &frames);
            prop_assert_eq!(&stop_stack(&cpu, &mut memory, &images, None, gate), &frames);
            cpu.eip = 0x7FF0_0010;
            cpu.set_reg(Reg::Esp, 0x3000);
            frames.push(Frame::Gate(Gate::Missing));
            prop_assert_eq!(stop_stack(&cpu, &mut memory, &images, None, gate), frames);
        }

        /// イメージの中かどうかは、基底からの隔たりが大きさより小さいかどうか。
        #[test]
        fn an_image_holds_its_own_addresses(base in 0u32..0xF000_0000, size in 0u32..0x100_0000, inside in any::<u32>(), addr in any::<u32>()) {
            let images = [(base, size)];
            let end = u64::from(base).saturating_add(u64::from(size));
            prop_assert_eq!(in_images(&images, addr), (u64::from(base)..end).contains(&u64::from(addr)));
            if let Some(offset) = inside.checked_rem(size) {
                prop_assert!(in_images(&images, base.saturating_add(offset)));
            }
            prop_assert!(!in_images(&[], addr));
        }
    }
}
