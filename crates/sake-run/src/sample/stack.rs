//! 積み場をたどって、呼び出しの列を求める。

use super::*;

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
