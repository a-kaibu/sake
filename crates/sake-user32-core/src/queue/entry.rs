//! 列の入力の側。

#[cfg(test)]
mod tests;

use std::collections::VecDeque;

use sake_geom::Rect;
use sake_host::Button;
use sake_input_core::key::Vk;
use sake_num::Clamped as _;
use sake_winapi::args::Hwnd;

use super::Queue;
use crate::changes::{QS_ALLPOSTMESSAGE, QS_KEY, QS_MOUSEBUTTON, QS_MOUSEMOVE, QS_POSTMESSAGE, QS_RAWINPUT};
use crate::input::{Click, Kind, Queued, WM_KEYDOWN, WM_MOUSEMOVE};
use crate::keys;
use crate::mapping::point_word;
use crate::message::signed;

impl<S> Queue<S> {
    /// 入力のメッセージ (届いた順)。
    ///
    /// # 契約
    /// - 後: 届いた順の入力 @test(the_input_scenario_matches_windows)
    #[must_use]
    pub const fn input(&self) -> &VecDeque<Queued> {
        &self.input
    }

    /// 入力 `entry` を積む。同じウィンドウへの続く WM_MOUSEMOVE は (間に WM_INPUT があっても) 最後の一つにし、同じキーの続く自動の繰り返しは前の入力の
    /// 繰り返しの数を足す。
    ///
    /// # 契約
    /// - 後: 入力を積むか前の入力へ重ね、入力の種類の印 ([`bits`]) を立てる @test(the_input_scenario_matches_windows)
    #[flux_rs::spec(fn(&mut Queue<S>, Queued))]
    pub fn push_input(&mut self, entry: Queued) {
        let message = entry.message;
        if message.message == WM_MOUSEMOVE
            && let Some(last) = self.input.iter().rposition(|queued| !matches!(queued.kind, Kind::Raw(_)))
            && self.input.get(last).is_some_and(|queued| queued.message.message == WM_MOUSEMOVE && queued.message.hwnd == message.hwnd)
        {
            self.input.remove(last);
        }
        match self.input.back_mut() {
            Some(last)
                if message.message == WM_KEYDOWN
                    && last.message.message == WM_KEYDOWN
                    && last.message.hwnd == message.hwnd
                    && last.message.wparam == message.wparam
                    && message.lparam & (1 << 30) != 0
                    && last.kind == entry.kind =>
            {
                last.message.lparam = keys::repeat(last.message.lparam);
            }
            Some(_) | None => self.input.push_back(entry),
        }
        self.changes.mark(input_bits(entry.kind));
    }

    /// 列にあるキーの宛先を、今のフォーカスにする (フォーカスが無ければ替えない)。
    ///
    /// Windows 実機 (guest/ctlinput.golden の key.tab): Tab の WM_KEYDOWN でフォーカスが移ると、もう届いていた WM_KEYUP は移った先が受ける。
    ///
    /// # 契約
    /// - 後: フォーカスがあれば、全てのキーの入力の宛先がそのウィンドウ @test(sake::guests ctlinput::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Queue<S>))]
    pub fn aim_keys(&mut self) {
        let Some(focus) = self.focus.hwnd() else { return };
        for queued in &mut self.input {
            if let Kind::Key { .. } = queued.kind {
                queued.message.hwnd = focus.0;
            }
        }
    }

    /// まだ取り出していないボタンの入力の宛先を、マウスを捕まえたウィンドウ `capture` (クライアントの長方形 `client`) にする。
    ///
    /// Windows 実機 (guest/dlgspy.golden の check.first): 続けて押して放すと、押したのを受けて捕まえたボタンが、もう届いていた
    /// 放したメッセージを、当たりを確かめずに受ける。
    ///
    /// # 契約
    /// - 後: ボタンの入力の全てが、捕まえたウィンドウ宛ての、捕まえた印のあるもの @test(sake::guests dlgspy::the_default_host_matches_windows)
    pub fn aim_buttons(&mut self, capture: Hwnd, client: Rect<i32>) {
        for queued in &mut self.input {
            if let Kind::Mouse { button: Some(_), captured } = &mut queued.kind
                && !*captured
            {
                *captured = true;
                queued.message.hwnd = capture.0;
                queued.message.lparam = signed(point_word(client.to_client(queued.message.pt)));
            }
        }
    }

    /// 通し番号 `serial` のマウスの入力の宛先を、当たりを通した先のウィンドウ `to` (クライアントの長方形 `client`) にする。
    ///
    /// # 契約
    /// - 後: その番号の入力の宛先が `to`、lParam が `client` のクライアントの点。他の入力は変えない @test(a_passed_input_is_aimed_below) @test(sake::guests tabinput::the_default_host_matches_windows)
    pub fn aim_below(&mut self, serial: u64, (to, client): (Hwnd, Rect<i32>)) {
        for queued in self.input.iter_mut().filter(|queued| queued.serial == serial) {
            queued.message.hwnd = to.0;
            queued.message.lparam = signed(point_word(client.to_client(queued.message.pt)));
        }
    }

    /// 通し番号 `serial` の入力を外す。
    ///
    /// # 契約
    /// - 後: その番号の入力が無くなる @test(the_input_scenario_matches_windows)
    #[flux_rs::spec(fn(&mut Queue<S>, u64))]
    pub fn remove_input(&mut self, serial: u64) {
        self.input.retain(|queued| queued.serial != serial);
    }

    /// 入力 `entry` を取り除いて取り出し、同期のキーの状態と、VK_PACKET の文字と、二度押しの判定のための最後の押しを変える。
    /// `double` はこの取り出しを二度押しにしたか。二度押しにした押しは覚えず、次の押しを一度目と数える。
    ///
    /// # 契約
    /// - 後: その番号の入力が無くなる。キーは同期の状態を変え、VK_PACKET なら文字を覚える。ボタンは同期の状態を変え、押しなら
    ///   最後の押しを `entry` にする (`double` なら忘れる)。他の種類は他を変えない @test(taken_input_updates_the_keys_and_the_click) @test(sake::guests menubar::the_default_host_matches_windows)
    pub fn take_input(&mut self, entry: &Queued, double: bool) {
        self.remove_input(entry.serial);
        match entry.kind {
            Kind::Key { side, down, packet } => {
                self.keys.press_sync(Vk(u8::clamped(entry.message.wparam)), side, down);
                if let Some(unit) = packet {
                    self.packet = unit;
                }
            }
            Kind::Mouse { button: Some((button, down)), .. } => {
                let vk = match button {
                    Button::Left => keys::VK_LBUTTON,
                    Button::Right => keys::VK_RBUTTON,
                    Button::Middle => keys::VK_MBUTTON,
                };
                self.keys.press_sync(vk, None, down);
                if down {
                    self.click = (!double).then_some(Click { button, hwnd: Hwnd(entry.message.hwnd), time: entry.message.time, pt: entry.message.pt });
                }
            }
            Kind::Mouse { button: None, .. } | Kind::Wheel { .. } | Kind::Leave | Kind::Raw(_) => {}
        }
    }

    /// ウィンドウ `hwnd` 宛ての投函と入力を捨てる。
    ///
    /// # 契約
    /// - 後: `hwnd` 宛ての投函と入力が無くなる @test(the_gui_scenario_matches_windows)
    #[flux_rs::spec(fn(&mut Queue<S>, u32))]
    pub fn forget_window(&mut self, hwnd: u32) {
        self.posted.retain(|message| message.hwnd != hwnd);
        self.input.retain(|queued| queued.message.hwnd != hwnd);
    }
}

impl<S> crate::rawinfo::Pending for Queue<S> {
    fn pending(&self) -> Vec<crate::rawinfo::Waiting> {
        self.input
            .iter()
            .filter_map(|queued| match queued.kind {
                Kind::Raw(raw) => Some(crate::rawinfo::Waiting { serial: queued.serial, raw, wparam: queued.message.wparam }),
                Kind::Key { .. } | Kind::Mouse { .. } | Kind::Wheel { .. } | Kind::Leave => None,
            })
            .collect()
    }

    fn read(&mut self, serials: &[u64]) {
        for &serial in serials {
            self.remove_input(serial);
        }
        if !serials.is_empty() {
            self.changes.mark(QS_RAWINPUT);
        }
    }
}

/// 入力の種類 `kind` の印 (QS_*)。
///
/// # 契約
/// - 後: キーは QS_KEY、マウスの動きは QS_MOUSEMOVE、ボタンとホイールは QS_MOUSEBUTTON、生の入力は QS_RAWINPUT、TrackMouseEvent の WM_MOUSELEAVE は投函なので QS_POSTMESSAGE・QS_ALLPOSTMESSAGE @test(sake::guests inputstate::the_default_host_matches_windows) @test(sake::guests rawmsg::the_default_host_matches_windows)
pub(super) const fn input_bits(kind: Kind) -> u32 {
    match kind {
        Kind::Key { .. } => QS_KEY,
        Kind::Mouse { button: None, .. } => QS_MOUSEMOVE,
        Kind::Mouse { button: Some(_), .. } | Kind::Wheel { .. } => QS_MOUSEBUTTON,
        Kind::Leave => QS_POSTMESSAGE | QS_ALLPOSTMESSAGE,
        Kind::Raw(_) => QS_RAWINPUT,
    }
}
