//! SendInput: INPUT を機器と同じ出来事にして注入する。

use sake_user32_core::shapes::nudged;
use sake::end::End;
use sake::guest::Va;
use sake::host::{Button, InputEvent, Scan, Vk};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::DataLength;
use crate::input::cases::InputCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use sake::run::Screen;
use crate::Point;
use sake_user32_core::pointer::{ScreenLength, absolute_pixel, unaccelerated};
use crate::input::raw::{Origin, PAGE_GENERIC, USAGE_MOUSE};

/// INPUT の大きさ。
const INPUT_LEN: u32 = 28;
/// 一度の SendInput の INPUT の数の上限。
const INPUT_LIMIT: u32 = 1024;
/// INPUT_MOUSE・INPUT_KEYBOARD。
const INPUT_MOUSE: u32 = 0;
const INPUT_KEYBOARD: u32 = 1;
/// KEYEVENTF_*。
const KEYEVENTF_EXTENDEDKEY: u32 = 0x0001;
const KEYEVENTF_KEYUP: u32 = 0x0002;
const KEYEVENTF_UNICODE: u32 = 0x0004;
/// 相対の動き (MOUSEEVENTF_MOVE)。
const MOUSEEVENTF_MOVE: u32 = 0x0001;
/// MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_MOVE (画面を 65536 に分けた位置への動き)。
const MOUSEEVENTF_MOVE_TO: u32 = 0x8001;
/// 扱う MOUSEEVENTF_* (ボタンとホイール) と、その出来事。
const MOUSE_FLAGS: [(u32, Option<(Button, bool)>); 7] = [
    (0x0002, Some((Button::Left, true))),
    (0x0004, Some((Button::Left, false))),
    (0x0008, Some((Button::Right, true))),
    (0x0010, Some((Button::Right, false))),
    (0x0020, Some((Button::Middle, true))),
    (0x0040, Some((Button::Middle, false))),
    (0x0800, None),
];

/// KEYBDINPUT (INPUT の 4 バイト目から)。
struct KeybdInput {
    vk: u16,
    scan: u16,
    flags: u32,
    time: u32,
}

/// MOUSEINPUT (INPUT の 4 バイト目から)。dx・dy は MOUSEEVENTF_MOVE の無いときには使わない。
struct MouseInput {
    dx: i32,
    dy: i32,
    data: u32,
    flags: u32,
    time: u32,
}

/// INPUT の種類と中身。
enum SentInput {
    Keyboard(KeybdInput),
    Mouse(MouseInput),
    Other,
}

/// SendInput の出来事一つ。
enum Sent {
    /// 機器と同じ出来事。
    Event(InputEvent),
    /// 画面の画素への動き (MOUSEEVENTF_ABSOLUTE) と、呼んだ側の 0 から 65535 の位置。
    MoveTo {
        /// 画素の点。
        to: Point,
        /// 位置。
        at: [i32; 2],
    },
    /// 注入するときのカーソルからの動き (MOUSEEVENTF_MOVE)。
    MoveBy {
        /// 横。
        dx: i32,
        /// 縦。
        dy: i32,
    },
}

/// INPUT の 7 語 (type と、28 バイトの共用体の大きい方 MOUSEINPUT の 6 語) を名前のある欄へ分ける。
/// KEYBDINPUT は wVk・wScan・dwFlags・time・dwExtraInfo、MOUSEINPUT は dx・dy・mouseData・
/// dwFlags・time・dwExtraInfo。
const fn sent_input(words: [u32; 7]) -> SentInput {
    let [kind, first, second, third, fourth, fifth, _extra] = words;
    match kind {
        INPUT_KEYBOARD => {
            let [vk0, vk1, scan0, scan1] = first.to_le_bytes();
            SentInput::Keyboard(KeybdInput { vk: u16::from_le_bytes([vk0, vk1]), scan: u16::from_le_bytes([scan0, scan1]), flags: second, time: third })
        }
        INPUT_MOUSE => SentInput::Mouse(MouseInput { dx: first.cast_signed(), dy: second.cast_signed(), data: third, flags: fourth, time: fifth }),
        _ => SentInput::Other,
    }
}

/// 画面 `screen` の、INPUT 一つを出来事にする。
fn input_event(words: [u32; 7], screen: Screen) -> Result<Sent, End> {
    const API: &str = "SendInput";
    match sent_input(words) {
        SentInput::Keyboard(KeybdInput { vk, scan, flags, time }) => {
            if time != 0 {
                return Err(unsupported(API, InputCase::TimedInput));
            }
            if flags & !(KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP | KEYEVENTF_UNICODE) != 0 {
                return Err(unsupported(API, InputCase::OtherKeyEventFlags));
            }
            let down = flags & KEYEVENTF_KEYUP == 0;
            if flags & KEYEVENTF_UNICODE != 0 {
                if vk != 0 || flags & KEYEVENTF_EXTENDEDKEY != 0 {
                    return Err(unsupported(API, InputCase::UnicodeWithVirtualKey));
                }
                return Ok(Sent::Event(InputEvent::Text { unit: scan, down }));
            }
            let vk = u8::try_from(vk).map_err(|_| unsupported(API, InputCase::VirtualKeyAbove255))?;
            let code = u8::try_from(scan).map_err(|_| unsupported(API, InputCase::ScanCodeOver8Bits))?;
            Ok(Sent::Event(InputEvent::Key { vk: Vk(vk), scan: Scan { code, extended: flags & KEYEVENTF_EXTENDEDKEY != 0 }, down }))
        }
        SentInput::Mouse(MouseInput { dx, dy, data, flags, time }) => {
            if time != 0 {
                return Err(unsupported(API, InputCase::TimedInput));
            }
            if flags == MOUSEEVENTF_MOVE_TO {
                let sake_geom::Size { width, height } = screen.size();
                return match (absolute_pixel(dx, ScreenLength(width)), absolute_pixel(dy, ScreenLength(height))) {
                    (Some(x), Some(y)) => Ok(Sent::MoveTo { to: Point { x, y }, at: [dx, dy] }),
                    (_, _) => Err(unsupported(API, InputCase::OtherMouseEvent)),
                };
            }
            if flags == MOUSEEVENTF_MOVE && (dx, dy) != (0, 0) && (unaccelerated(dx), unaccelerated(dy)) == (dx, dy) {
                return Ok(Sent::MoveBy { dx, dy });
            }
            let mut found = MOUSE_FLAGS.iter().filter(|(flag, _)| flags & flag != 0);
            let known = MOUSE_FLAGS.iter().fold(0, |all, (flag, _)| all | flag);
            match (found.next(), found.next(), sake_user32_core::masks::Mask(known).cleared(flags)) {
                (Some((_, Some((button, down)))), None, 0) => Ok(Sent::Event(InputEvent::Button { button: *button, down: *down })),
                (Some((_, None)), None, 0) => Ok(Sent::Event(InputEvent::Wheel { delta: i16::try_from(data.cast_signed()).map_err(|_| unsupported(API, InputCase::WheelOver16Bits))? })),
                (_, _, _) => Err(unsupported(API, InputCase::OtherMouseEvent)),
            }
        }
        SentInput::Other => Err(unsupported(API, InputCase::OtherInputType)),
    }
}

/// 全ての INPUT を出来事にしてから、順に注入し、呼んだプロセスを最後の入力を受けたもの ([`crate::input::Desktop::sender`]) にして
/// 個数を返す。
#[flux_rs::spec(fn(&mut Ctx<User>, (DataLength, Va, DataLength)) -> Result<Reply, End>)]
pub(crate) fn send_input(ctx: &mut Ctx<'_, '_, User>, (count, inputs, size): (DataLength, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "SendInput";
    if size.0 != INPUT_LEN || count.0 == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    if count.0 > INPUT_LIMIT {
        return Err(unsupported(API, InputCase::InputsOver1024));
    }
    let mut events = Vec::new();
    for index in 0..count.0 {
        let addr = Va::new(sake_user32_core::masks::Items { base: inputs.get(), size: INPUT_LEN }.at(index));
        let words = match ctx.read_or_raise::<[u32; 7]>(addr)? {
            Ok(words) => words,
            Err(reply) => return Ok(reply),
        };
        // dwExtraInfo は KEYBDINPUT では 5 語目、MOUSEINPUT では 7 語目にある。
        let [kind, _, _, _, key_extra, _, mouse_extra] = words;
        let extra = if kind == INPUT_KEYBOARD { key_extra } else { mouse_extra };
        events.push((input_event(words, ctx.dll().desktop.screen())?, Origin::Sent(extra)));
    }
    for (event, origin) in events {
        let (user, _, env) = ctx.parts();
        match event {
            Sent::Event(event) => super::inject_event(user, env, event, origin)?,
            // 位置への動きが届ける生の入力 (MOUSE_MOVE_ABSOLUTE) は Windows で測っていない。
            Sent::MoveTo { .. } if user.raw_inputs.values().any(|devices| devices.0.contains_key(&(PAGE_GENERIC, USAGE_MOUSE))) => {
                return Err(unsupported(API, InputCase::OtherMouseEvent));
            }
            Sent::MoveTo { to, at } => super::move_sent(user, env, super::Motion::Absolute { to, at }, origin)?,
            Sent::MoveBy { dx, dy } => {
                let from = user.desktop.cursor;
                super::move_sent(user, env, super::Motion::Relative(nudged(from, sake_geom::Size { width: dx, height: dy })), origin)?;
            }
        }
    }
    let process = ctx.core().process;
    ctx.dll_mut().desktop.sender = Some(process);
    Ok(Reply::Return(count.0))
}
