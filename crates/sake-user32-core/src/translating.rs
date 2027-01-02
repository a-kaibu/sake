//! `TranslateMessage` (押したキーのメッセージの文字を積む)。`IsDialogMessageA` などの中からの変換も同じ規則を使う。

#[cfg(test)]
mod tests;

use core::marker::PhantomData;

use kome::{ObjectId, ThreadId};
use sake_core::end::Broken;
use sake_input_core::key::Vk;
use sake_save::Save;
use sake_winapi::portable::MsgAt;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use crate::cases::User32Case;
use crate::keys::{Keys, VK_MENU, VK_PACKET, us_char};
use crate::message::{Msg, narrow};
use crate::queue::Queues;
use crate::queued::QueueAsk;

sake_core::cases! {
    /// `TranslateMessage` の扱わない使い方。
    TranslateCase {
        WideWParam = "32 ビットを超える引数のキーのメッセージの TranslateMessage",
        VirtualKeyAbove255 = "256 以上の仮想キーの TranslateMessage",
        UnreadableMsg = "読めない MSG の TranslateMessage",
    }
}

const WM_KEYDOWN: u32 = 0x0100;
const WM_KEYUP: u32 = 0x0101;
const WM_CHAR: u32 = 0x0102;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WM_SYSKEYUP: u32 = 0x0105;

/// メッセージが文字になりうるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 文字にせず、この値を返す。
    Done(u32),
    /// 押したキー: 仮想キー (wParam) から文字を決める。
    Key(u32),
}

/// `message` を分ける。
///
/// # Errors
/// Alt でないキーの `WM_SYSKEYDOWN`・`WM_SYSKEYUP` と、32 ビットを超える wParam か lParam の `WM_KEYDOWN`。
///
/// # 契約
/// - 後: `WM_KEYUP` と Alt だけの押し離しは TRUE、`WM_KEYDOWN` はキー、他は FALSE @test(only_a_key_down_becomes_a_character)
pub fn classify(message: &Msg) -> Result<Kind, Halt> {
    match message.message {
        WM_KEYUP => Ok(Kind::Done(TRUE)),
        // Alt だけの押し離しは文字にならず、TRUE (guest/menubar.golden)。
        WM_SYSKEYDOWN | WM_SYSKEYUP if message.wparam == u64::from(VK_MENU.0) => Ok(Kind::Done(TRUE)),
        WM_SYSKEYDOWN | WM_SYSKEYUP => Err(Halt::Refused(User32Case::SysKeyMessage.into())),
        WM_KEYDOWN => match (narrow(message.wparam), narrow(message.lparam)) {
            (Ok(wparam), Ok(_)) => Ok(Kind::Key(wparam)),
            _ => Err(Halt::Refused(TranslateCase::WideWParam.into())),
        },
        _ => Ok(Kind::Done(FALSE)),
    }
}

/// キーの状態 `keys` と最後に取り出した `VK_PACKET` の文字 `packet` での、仮想キー `wparam` の文字。
#[derive(Clone, Copy)]
pub struct Typing<'a> {
    /// 同期のキーの状態。
    pub keys: &'a Keys,
    /// 最後に取り出した `VK_PACKET` の文字。
    pub packet: u16,
}

impl Typing<'_> {
    /// 仮想キー `wparam` の文字 (文字の無いキーは `None`)。
    ///
    /// # Errors
    /// 256 以上の仮想キーと、ASCII でない文字。
    ///
    /// # 契約
    /// - 後: `VK_PACKET` は送られた文字、他は US 配列の文字 @test(a_character_is_ascii_or_refused)
    pub fn unit(self, wparam: u32) -> Result<Option<u16>, Halt> {
        let unit = if wparam == u32::from(VK_PACKET.0) {
            Some(self.packet)
        } else {
            let vk = u8::try_from(wparam).map_err(|_| Halt::Refused(TranslateCase::VirtualKeyAbove255.into()))?;
            us_char(Vk(vk), self.keys).map(u16::from)
        };
        match unit {
            Some(unit) if unit > 0x7F => Err(Halt::Refused(User32Case::NonAsciiCodePageChar.into())),
            unit => Ok(unit),
        }
    }
}

/// キーのメッセージ `typed` の文字 `unit` の `WM_CHAR`。
///
/// # 契約
/// - 後: 番号が `WM_CHAR`、wParam が文字で、他は `typed` のまま @test(a_character_message_keeps_the_rest)
#[must_use]
pub fn character_message(typed: Msg, unit: u16) -> Msg {
    Msg { message: WM_CHAR, wparam: u64::from(unit), ..typed }
}

/// `TranslateMessage` の借りる状態。
pub struct Translating<'a, S> {
    /// スレッドごとの列。
    pub queues: &'a mut Queues<S>,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 変換の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Typed {
    /// 呼んだスレッドの列ができたら文字を積む。
    Opened {
        /// 変換するキーのメッセージ。
        typed: Msg,
        /// 仮想キー。
        vk: u32,
    },
    /// 起こしたら終わる。
    Woken,
}

/// 変換の一手。
type Turn = Result<Step<QueueAsk, Typed>, Halt>;

/// `TranslateMessage`。
///
/// # 契約
/// - 拒む: [`classify`] と [`Typing::unit`] の拒むもの、読めない MSG
/// - 後: 文字のあるキーは `WM_CHAR` を呼んだスレッドの列へ積んで起こし TRUE @test(a_typed_key_posts_its_character) @test(sake::guests dlgspy::the_default_host_matches_windows)
pub struct TranslateMessage<S>(PhantomData<S>);

impl<S: 'static> Operation for TranslateMessage<S> {
    type Args = (MsgAt,);
    type State<'a> = Translating<'a, S>;
    type Ask = QueueAsk;
    type Next = Typed;

    fn start(mut state: Translating<'_, S>, (msg,): Self::Args) -> Turn {
        let short = || Halt::Broken(Broken::State("MSG の長さが違う"));
        let mut room = [0; Msg::LONGEST];
        let bytes = room.get_mut(..Msg::len(msg.width())).ok_or_else(short)?;
        sake_winapi::step::refuse_fault(state.guest.read_into(msg.at(), bytes), TranslateCase::UnreadableMsg)?;
        let typed = Msg::from_bytes(msg.width(), bytes).ok_or_else(short)?;
        match classify(&typed)? {
            Kind::Done(value) => Ok(Step::Done(Answer::new(value))),
            Kind::Key(vk) => Ok(Step::Ask(QueueAsk::Open(state.thread), Typed::Opened { typed, vk })),
        }
    }

    fn resume(state: Translating<'_, S>, next: Typed, (): ()) -> Turn {
        match next {
            Typed::Opened { typed, vk } => {
                let queue = state.queues.get_mut(&state.thread).ok_or(Halt::Broken(Broken::State("メッセージの列が無い")))?;
                match (Typing { keys: &queue.keys, packet: queue.packet }).unit(vk)? {
                    Some(unit) => {
                        queue.post(character_message(typed, unit));
                        let wake: ObjectId = queue.wake;
                        Ok(Step::Ask(QueueAsk::Wake(state.thread, wake), Typed::Woken))
                    }
                    None => Ok(Step::Done(Answer::new(TRUE))),
                }
            }
            Typed::Woken => Ok(Step::Done(Answer::new(TRUE))),
        }
    }
}
