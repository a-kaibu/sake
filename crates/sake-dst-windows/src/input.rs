//! 利用者の操作。種から、本物のホストが届けうる入力の列を作る。
//!
//! 本物で起こることだけを入れる:
//!
//! - 届く時刻はどの命令の間にもなる。出来事の間はナノ秒から秒まで開き、同じ時刻にまとめて届くこともある (受け取りが遅れた後)。
//! - 移動は間引かれる (ホストがまとめるので、押した位置までの移動が無いことがある)。
//! - 押したままのキーとボタンは、押しの出来事を繰り返す (キーの自動反復)。
//! - フォーカスを失っている間に離したキーとボタンは、離しが届かない。離していないのに次の押しが届く。
//!
//! 押していないものの離しだけが届くこともある (フォーカスを得る前に押した)。

use kome::{Duration, Instant};
use sake::host::{Button, Ime, InputEvent, Scan, Vk};
use sake_dst::{Rng, chance, scaled};
use sake_num::Clamped;

use crate::plan::pick;

/// 押すキー (仮想キー、走査コード、拡張キー)。
const KEYS: [(u8, u8, bool); 12] = [
    (b'A', 0x1E, false),
    (b'S', 0x1F, false),
    (b'Z', 0x2C, false),
    (0x0D, 0x1C, false), // Enter
    (0x1B, 0x01, false), // Esc
    (0x20, 0x39, false), // Space
    (0x09, 0x0F, false), // Tab
    (0x10, 0x2A, false), // Shift
    (0x11, 0x1D, false), // Ctrl
    (0x12, 0x38, false), // Alt
    (0x25, 0x4B, true),  // ←
    (0x28, 0x50, true),  // ↓
];

/// 一つの列の出来事の数の上限。
const EVENTS: u64 = 48;

/// ゲストの小さな窓が居ることの多い所と、画面全体。
fn point(rng: &mut Rng) -> (i32, i32) {
    let (left, width, top, height) = if chance(rng, 70) { (0, 420, 0, 360) } else { (-8, 1040, -8, 784) };
    let at = |rng: &mut Rng, start: i32, len: u64| start.saturating_add(i32::clamped(rng.below(len)));
    (at(rng, left, width), at(rng, top, height))
}

/// 押しているもの。
#[derive(Default)]
struct Held {
    keys: Vec<(u8, u8, bool)>,
    buttons: Vec<Button>,
}

const fn key((vk, code, extended): (u8, u8, bool), down: bool) -> InputEvent {
    InputEvent::Key { vk: Vk(vk), scan: Scan { code, extended }, down }
}

/// `events` に、利用者の一つの動きを足す。
fn act(rng: &mut Rng, held: &mut Held, events: &mut Vec<InputEvent>) {
    match rng.below(16) {
        0..=2 => {
            let (x, y) = point(rng);
            events.push(InputEvent::Move { x, y });
        }
        3..=5 => {
            if chance(rng, 70) {
                let (x, y) = point(rng);
                events.push(InputEvent::Move { x, y });
            }
            let button = pick(rng, &[Button::Left, Button::Left, Button::Left, Button::Right, Button::Middle]).unwrap_or(Button::Left);
            events.push(InputEvent::Button { button, down: true });
            held.buttons.push(button);
        }
        6 => {
            if let Some(button) = held.buttons.pop() {
                events.push(InputEvent::Button { button, down: false });
            }
        }
        7..=8 => {
            let pressed = pick(rng, &KEYS).unwrap_or((b'A', 0x1E, false));
            events.push(key(pressed, true));
            held.keys.push(pressed);
        }
        9 => {
            if let Some(pressed) = held.keys.pop() {
                events.push(key(pressed, false));
            }
        }
        // 自動反復と、押す前にフォーカスの無かったキーの離し。
        10 => match held.keys.last() {
            Some(&pressed) => events.push(key(pressed, true)),
            None => events.push(key(pick(rng, &KEYS).unwrap_or((b'A', 0x1E, false)), false)),
        },
        11 => {
            let delta = if chance(rng, 50) { 120 } else { -120 };
            events.push(InputEvent::Wheel { delta });
        }
        12 => {
            let unit = pick(rng, &[0x61_u16, 0x20, 0x0D, 0x3042, 0xD83D, 0xDE00]).unwrap_or(0x61);
            events.push(InputEvent::Text { unit, down: true });
            events.push(InputEvent::Text { unit, down: false });
        }
        // フォーカスを失い、間に離したものの離しは届かない。戻らないこともある。
        13 => {
            events.push(InputEvent::Focus { focused: false });
            if chance(rng, 70) {
                held.keys.clear();
                held.buttons.clear();
            }
            if chance(rng, 70) {
                events.push(InputEvent::Focus { focused: true });
            }
        }
        14 => {
            events.push(InputEvent::Ime(Ime::Start));
            events.push(InputEvent::Ime(Ime::Compose { text: "か".to_owned() }));
            if chance(rng, 70) {
                events.push(InputEvent::Ime(Ime::Commit { text: "漢字".to_owned() }));
            }
            events.push(InputEvent::Ime(Ime::End));
        }
        _ => events.push(InputEvent::Restore),
    }
}

/// 利用者の操作の列 (届く時刻の順)。
pub(crate) fn session(rng: &mut Rng) -> Vec<(Instant, InputEvent)> {
    let mut held = Held::default();
    let mut at = Instant::ZERO;
    let mut session = Vec::new();
    for _ in 0..rng.below(EVENTS).saturating_add(1) {
        let mut events = Vec::new();
        act(rng, &mut held, &mut events);
        for event in events {
            // 四つに一つは前の出来事と同じ時刻に届く。
            if !chance(rng, 25) {
                at = at.checked_add(Duration::from_nanos(scaled(rng, 27))).unwrap_or(at);
            }
            session.push((at, event));
        }
    }
    session
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_is_in_arrival_order_and_covers_every_kind() {
        let sessions: Vec<_> = (0..500).map(|seed| session(&mut Rng::new(seed))).collect();
        assert!(sessions.iter().all(|events| events.windows(2).all(|pair| matches!(pair, [(first, _), (second, _)] if first <= second))));
        let all: Vec<&InputEvent> = sessions.iter().flatten().map(|(_, event)| event).collect();
        assert!(all.iter().any(|event| matches!(event, InputEvent::Move { .. })));
        assert!(all.iter().any(|event| matches!(event, InputEvent::Button { .. })));
        assert!(all.iter().any(|event| matches!(event, InputEvent::Wheel { .. })));
        assert!(all.iter().any(|event| matches!(event, InputEvent::Key { .. })));
        assert!(all.iter().any(|event| matches!(event, InputEvent::Text { .. })));
        assert!(all.iter().any(|event| matches!(event, InputEvent::Focus { .. })));
        assert!(all.iter().any(|event| matches!(event, InputEvent::Ime(_))));
        assert!(all.contains(&&InputEvent::Restore));
    }
}
