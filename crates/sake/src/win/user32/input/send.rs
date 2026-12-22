//! SendInput: INPUT を機器と同じ出来事にして注入する。

use crate::end::End;
use crate::guest::Va;
use crate::host::{Button, InputEvent, Scan, Vk};
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::InputCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::run::Screen;
use crate::win::user32::Point;
use crate::win::user32::input::pointer::{absolute_pixel, unaccelerated};
use crate::win::user32::input::raw::{Origin, PAGE_GENERIC, USAGE_MOUSE};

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
    /// 画面の画素への動き (MOUSEEVENTF_ABSOLUTE)。
    MoveTo(Point),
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
///
/// # 契約
/// - 後: type で分けた KEYBDINPUT・MOUSEINPUT の欄。他の種類は `Other`
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn([u32; 7]) -> SentInput)]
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
///
/// # 契約
/// - 拒む: 時刻の指定、KEYEVENTF_SCANCODE と知らない旗、仮想キーか拡張キーを伴う KEYEVENTF_UNICODE、256 以上の仮想キー、8 ビットを超える走査コード、位置への動きかボタンかホイールか、ポインタの加速を受けない 0 でない相対の動きの一つ以外の MOUSEEVENTF、0 から 65535 でない位置、16 ビットを超えるホイールの量、INPUT_HARDWARE と知らない種類なら `End`
/// - 後: INPUT 一つの出来事 (キー、文字、ボタン、ホイール、動き)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn([u32; 7], Screen) -> Result<Sent, End>)]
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
                let (width, height) = screen.size();
                return match (absolute_pixel(dx, width), absolute_pixel(dy, height)) {
                    (Some(x), Some(y)) => Ok(Sent::MoveTo(Point { x, y })),
                    (_, _) => Err(unsupported(API, InputCase::OtherMouseEvent)),
                };
            }
            if flags == MOUSEEVENTF_MOVE && (dx, dy) != (0, 0) && (unaccelerated(dx), unaccelerated(dy)) == (dx, dy) {
                return Ok(Sent::MoveBy { dx, dy });
            }
            let mut found = MOUSE_FLAGS.iter().filter(|(flag, _)| flags & flag != 0);
            let known = MOUSE_FLAGS.iter().fold(0, |all, (flag, _)| all | flag);
            match (found.next(), found.next(), flags & !known) {
                (Some((_, Some((button, down)))), None, 0) => Ok(Sent::Event(InputEvent::Button { button: *button, down: *down })),
                (Some((_, None)), None, 0) => Ok(Sent::Event(InputEvent::Wheel { delta: i16::try_from(data.cast_signed()).map_err(|_| unsupported(API, InputCase::WheelOver16Bits))? })),
                (_, _, _) => Err(unsupported(API, InputCase::OtherMouseEvent)),
            }
        }
        SentInput::Other => Err(unsupported(API, InputCase::OtherInputType)),
    }
}

/// # 契約
/// - 拒む: 大きさが INPUT でないか 0 個なら ERROR_INVALID_PARAMETER で 0。1024 個を超えるか、`input_event` の拒むものなら `End`。読めなければ access violation
/// - 後: 全ての INPUT を出来事にしてから、順に注入し、呼んだプロセスを最後の入力を受けたもの ([`crate::win::user32::input::Desktop::sender`]) にして個数を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — INPUT を読むために借りる。注入の途中で止まれば、それまでの出来事が残る
/// - 順序: 全ての INPUT を読んで確かめ終えてから注入する
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::user32) fn send_input(ctx: &mut Ctx<'_, '_, User>, (count, inputs, size): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "SendInput";
    if size != INPUT_LEN || count == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    if count > INPUT_LIMIT {
        return Err(unsupported(API, InputCase::InputsOver1024));
    }
    let mut events = Vec::new();
    for index in 0..count {
        let addr = inputs.wrapping_add(index.wrapping_mul(INPUT_LEN));
        let words = match ctx.read_or_raise::<[u32; 7]>(Va::new(addr))? {
            Ok(words) => words,
            Err(reply) => return Ok(reply),
        };
        // dwExtraInfo は KEYBDINPUT では 5 語目、MOUSEINPUT では 7 語目にある。
        let [kind, _, _, _, key_extra, _, mouse_extra] = words;
        let extra = if kind == INPUT_KEYBOARD { key_extra } else { mouse_extra };
        events.push((input_event(words, ctx.dll().desktop.screen)?, Origin::Sent(extra)));
    }
    for (event, origin) in events {
        let (user, _, env) = ctx.parts();
        match event {
            Sent::Event(event) => super::inject_event(user, env, event, origin)?,
            // 位置への動きが届ける生の入力 (MOUSE_MOVE_ABSOLUTE) は Windows で測っていない。
            Sent::MoveTo(_) if user.raw_inputs.values().any(|devices| devices.0.contains_key(&(PAGE_GENERIC, USAGE_MOUSE))) => {
                return Err(unsupported(API, InputCase::OtherMouseEvent));
            }
            Sent::MoveTo(to) => super::move_to(user, env, to, origin)?,
            Sent::MoveBy { dx, dy } => {
                let from = user.desktop.cursor;
                super::move_to(user, env, Point { x: from.x.saturating_add(dx), y: from.y.saturating_add(dy) }, origin)?;
            }
        }
    }
    let process = ctx.core().process;
    ctx.dll_mut().desktop.sender = Some(process);
    Ok(Reply::Return(count))
}
