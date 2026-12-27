//! 取り除く入力を、同期のキーの状態と二度押しの記録に写す。

use sake::host::{Button, Vk};
use sake_num::Clamped;
use sake_user32_core::keys::{VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
use crate::{Hwnd, Message};
use super::super::input::{Kind, Queued};

/// 取り除く入力 `entry` を、同期のキーの状態と二度押しの記録に写す。`double` は二度押しのメッセージ。
///
/// # 契約
/// - 後: キーとボタンの押し離しを写し、押しは二度押しでなければ次の二度押しの相手にする @test(sake::guests dlgspy::the_default_host_matches_windows)
pub(super) fn pressed(queue: &mut crate::Queue, entry: &Queued, double: Option<Message>) {
    match entry.kind {
        Kind::Key { side, down, packet } => {
            queue.keys.press_sync(Vk(u8::clamped(entry.message.wparam)), side, down);
            if let Some(unit) = packet {
                queue.packet = unit;
            }
        }
        Kind::Mouse { button: Some((button, down)), .. } => {
            let vk = match button {
                Button::Left => VK_LBUTTON,
                Button::Right => VK_RBUTTON,
                Button::Middle => VK_MBUTTON,
            };
            queue.keys.press_sync(vk, None, down);
            if down {
                queue.click = match double {
                    Some(_) => None,
                    None => Some(super::super::input::Click { button, hwnd: Hwnd(entry.message.hwnd), time: entry.message.time, pt: entry.message.pt }),
                };
            }
        }
        Kind::Mouse { button: None, .. } | Kind::Wheel { .. } | Kind::Leave | Kind::Raw(_) => {}
    }
}
