use core::num::NonZeroU32;

use kome::{InstanceId, ThreadId};
use proptest::prelude::*;
use sake_kernel32_core::handles::{Handles, Object, ThreadRef};
use sake_winapi::alloc::SoleHeap;
use sake_winapi::args::{AccessMask, Bool32, Capacity, Handle, InfoClass};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::{HandleOut, SecurityIn};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::{
    CURRENT_PROCESS, CURRENT_THREAD, EFFECTIVE_TOKEN, PROCESS_TOKEN, THREAD_TOKEN, Threads, Tokens, denied, duplicate_token, duplicate_token_ex, get_token_information, impersonate_self,
    open_process_token, open_thread_token, revert_to_self,
};
use crate::token::{self, Asked, Duplicate, Kind, KindNumber, Label, Level, LevelNumber, Question, Refusal, Rights, Token, Worn};

/// 呼んだスレッドと、もう一つのスレッドの番号。
const ME: u32 = 1;
const OTHER: u32 = 9;

fn thread(number: u32) -> ThreadId {
    ThreadId::saved(number, NonZeroU32::MIN, InstanceId::new(1))
}

/// ハンドルの表と、呼んだスレッドと他のスレッドのなりすまし。
#[derive(Default)]
pub(crate) struct Desk {
    pub(crate) handles: Handles,
    pub(crate) mine: Option<Worn>,
    /// もう一つのスレッドが生きているか。
    alive: bool,
    other: Option<Worn>,
}

impl Threads for Desk {
    fn handles(&mut self) -> &mut Handles {
        &mut self.handles
    }

    fn numbered(&self, id: u32) -> Option<ThreadId> {
        (self.alive && id == OTHER).then(|| thread(OTHER))
    }

    fn worn(&self, asked: ThreadId) -> Option<Worn> {
        if asked == thread(ME) { self.mine } else { self.other }
    }

    fn wear(&mut self, asked: ThreadId, worn: Option<Worn>) {
        assert_eq!(asked, thread(ME));
        self.mine = worn;
    }
}

/// 一つのプロセスの模型。
pub(crate) struct Model {
    pub(crate) heap: SoleHeap,
    pub(crate) desk: Desk,
    elevated: bool,
    word: Word,
}

impl Model {
    pub(crate) fn new() -> Self {
        Self { heap: SoleHeap::new(), desk: Desk::default(), elevated: false, word: Word::Narrow }
    }

    pub(crate) fn tokens(&mut self) -> Tokens<'_> {
        Tokens { guest: self.heap.guest(), threads: &mut self.desk, thread: thread(ME), elevated: self.elevated, word: self.word }
    }

    /// 番地 `at` のハンドルの指すもの。0 は `None`。
    fn given(&mut self, at: Va) -> Option<Object> {
        let [handle] = self.heap.guest().words(at).unwrap();
        self.desk.handles.get(Handle(handle))
    }
}

const PLACE: Va = Va::new(0x80);
const BUFFER: Va = Va::new(0x100);
const ATTRIBUTES: Va = Va::new(0x200);

fn out() -> HandleOut {
    HandleOut::narrow(PLACE)
}

fn failed(error: WinError) -> Result<Answer, Halt> {
    Ok(Answer::fail(error, 0))
}

fn refusal(refusal: Refusal) -> Result<Answer, Halt> {
    Ok(denied(refusal))
}

fn kind() -> impl Strategy<Value = Kind> {
    prop_oneof![Just(Kind::Primary), (0u32..4).prop_map(|level| Kind::Impersonation(Level::from_number(level).unwrap()))]
}

fn worn() -> impl Strategy<Value = Option<Worn>> {
    prop_oneof![Just(None), Just(Some(Worn::Impersonation)), Just(Some(Worn::Delegation))]
}

proptest! {
    /// 自分のプロセスのトークンは求めた権利で開き、書けない受け取り先は他の引数より先に断る。
    #[test]
    fn an_opened_token_has_the_asked_rights(access: u32, unwritable: bool) {
        let mut model = Model::new();
        if unwritable {
            let done = open_process_token(model.tokens(), (Handle(0), AccessMask(access), HandleOut::narrow(Va::new(0xFFFF_0000))));
            prop_assert_eq!(done.map(|answer| answer.value), Ok(0));
            prop_assert_ne!(done, failed(WinError::INVALID_HANDLE));
        }
        prop_assert_eq!(open_process_token(model.tokens(), (Handle(0), AccessMask(access), out())), failed(WinError::INVALID_HANDLE));
        prop_assert_eq!(model.given(PLACE), None);
        prop_assert_eq!(open_process_token(model.tokens(), (CURRENT_PROCESS, AccessMask(access), out())), Ok(Answer::new(1)));
        prop_assert_eq!(model.given(PLACE), Some(Object::Token(Rights::granted(access), Kind::Primary)));
        prop_assert!(matches!(open_process_token(model.tokens(), (Handle(4), AccessMask(access), out())), Err(Halt::Refused(_))));
    }

    /// 答えは入る大きさのときだけ置き場に書き、要る大きさはいつも書く。
    #[test]
    fn a_question_is_answered_as_far_as_it_fits(kind in kind(), access: u32, class in prop::sample::select(vec![8u32, 9, 18, 20, 25]), length in 0u32..40, elevated: bool, wide: bool) {
        let mut model = Model::new();
        (model.elevated, model.word) = (elevated, if wide { Word::Wide } else { Word::Narrow });
        let token = Token { rights: Rights::granted(access), kind };
        let handle = model.desk.handles.insert(Object::Token(token.rights, token.kind)).unwrap();
        model.heap.guest().write_words(PLACE, &[77]).unwrap();
        let done = get_token_information(model.tokens(), (handle, InfoClass(class), BUFFER, Capacity(length), PLACE));
        let mut expected = SoleHeap::new();
        let (told, size) = match token.answer(Question { class, length, elevated, wide }).unwrap() {
            token::Answer::Value(value) => {
                expected.guest().write_words(BUFFER, &[value]).unwrap();
                (Ok(Answer::new(1)), 4)
            }
            token::Answer::Label(level) => {
                for (at, words) in (Label { buffer: BUFFER.get(), level }).places(wide) {
                    expected.guest().write_words(Va::new(at), &words).unwrap();
                }
                (Ok(Answer::new(1)), Label::len(wide))
            }
            token::Answer::Short(needed) => (failed(WinError::INSUFFICIENT_BUFFER), needed),
            token::Answer::Denied => (failed(WinError::ACCESS_DENIED), 77),
            token::Answer::NotImpersonation => (failed(WinError::INVALID_PARAMETER), 77),
        };
        prop_assert_eq!(done, told);
        prop_assert_eq!(model.heap.guest().words(PLACE), Ok([size]));
        prop_assert_eq!(model.heap.read(BUFFER, 40), expected.read(BUFFER, 40));
    }

    /// 閉じたハンドルは 32 ビットの水準の問いでだけ大きさに触れ、疑似ハンドルはなりすましで指すものが変わる。
    #[test]
    fn closed_and_pseudo_handles_are_told_apart(mine in worn(), class in prop::sample::select(vec![8u32, 25]), wide: bool) {
        let mut model = Model::new();
        (model.desk.mine, model.word) = (mine, if wide { Word::Wide } else { Word::Narrow });
        model.heap.guest().write_words(PLACE, &[77]).unwrap();
        let mut ask = |token, class| (get_token_information(model.tokens(), (token, InfoClass(class), BUFFER, Capacity(28), PLACE)), model.heap.guest().words(PLACE).unwrap(), model.heap.guest().words(BUFFER).unwrap());
        let closed = if class == 25 && !wide { 0xFFFF_FFF8 } else { 77 };
        prop_assert_eq!(ask(Handle(0x7000), class), (failed(WinError::INVALID_HANDLE), [closed], [0xCCCC_CCCC]));
        if mine.is_none() {
            prop_assert_eq!(ask(THREAD_TOKEN, class), (failed(WinError::NO_TOKEN), [closed], [0xCCCC_CCCC]));
        } else {
            prop_assert_eq!(ask(THREAD_TOKEN, 8), (Ok(Answer::new(1)), [4], [2]));
        }
        prop_assert_eq!(ask(PROCESS_TOKEN, 8), (Ok(Answer::new(1)), [4], [1]));
        prop_assert_eq!(ask(EFFECTIVE_TOKEN, 8), (Ok(Answer::new(1)), [4], [if mine.is_some() { 2 } else { 1 }]));
    }

    /// 正しい水準だけがなりすましになり、戻せばどちらでも無くなる。
    #[test]
    fn a_thread_wears_and_reverts(mine in worn(), level in prop_oneof![0u32..6, any::<u32>()]) {
        let mut model = Model::new();
        model.desk.mine = mine;
        let done = impersonate_self(model.tokens(), (InfoClass(level),));
        let expected = Level::from_number(level).map(Worn::at);
        match expected {
            None => prop_assert_eq!(done, failed(WinError::BAD_IMPERSONATION_LEVEL)),
            Some(None) => prop_assert!(matches!(done, Err(Halt::Refused(_)))),
            Some(Some(_)) => prop_assert_eq!(done, Ok(Answer::new(1))),
        }
        prop_assert_eq!(model.desk.mine, expected.flatten().or(mine));
        prop_assert_eq!(revert_to_self(model.tokens(), ()), Ok(Answer::new(1)));
        prop_assert_eq!(model.desk.mine, None);
    }

    /// なりすましているスレッドのトークンだけが開き、水準はそのスレッドのもの。
    #[test]
    fn only_a_wearing_thread_has_a_token(mine in worn(), other in worn(), alive: bool, access: u32, thread: u32) {
        let mut model = Model::new();
        model.desk.mine = mine;
        (model.desk.alive, model.desk.other) = (alive, other);
        let other = other.filter(|_| alive);
        let handle = model.desk.handles.insert(Object::Thread(ThreadRef { id: OTHER, access: thread })).unwrap();
        for (asked, worn, open) in [(CURRENT_THREAD, mine, true), (handle, other, thread & 0x840 != 0)] {
            let done = open_thread_token(model.tokens(), (asked, AccessMask(access), Bool32(0), out()));
            let made = Asked(access).open(worn);
            prop_assert_eq!(done, match made {
                _ if !open => failed(WinError::ACCESS_DENIED),
                Ok(_) => Ok(Answer::new(1)),
                Err(reason) => refusal(reason),
            });
            prop_assert_eq!(model.given(PLACE), made.ok().filter(|_| open).map(|token| Object::Token(token.rights, token.kind)));
        }
        prop_assert_eq!(open_thread_token(model.tokens(), (Handle(0x7000), AccessMask(access), Bool32(0), out())), failed(WinError::INVALID_HANDLE));
    }

    /// 複製は求めた形と権利を持ち、断ればハンドルを足さない。記述子のある属性だけが止まる。
    #[test]
    fn a_copy_keeps_the_asked_shape(kind in kind(), held: u32, access: u32, level in 0u32..5, asked in 0u32..4, descriptor in 0u32..2) {
        let mut model = Model::new();
        let source = Token { rights: Rights::granted(held), kind };
        let from = model.desk.handles.insert(Object::Token(source.rights, kind)).unwrap();
        for simple in [true, false] {
            let number = if simple { KindNumber::IMPERSONATION } else { KindNumber(asked) };
            let made = Duplicate::requested(LevelNumber(level), number).and_then(|shape| shape.of(source));
            let done = if simple {
                duplicate_token(model.tokens(), (from, InfoClass(level), out()))
            } else {
                duplicate_token_ex(model.tokens(), (from, AccessMask(access), SecurityIn::narrow(Va::new(0)), InfoClass(level), InfoClass(asked), out()))
            };
            prop_assert_eq!(done, made.map_or_else(refusal, |_| Ok(Answer::new(1))));
            let rights = if simple { Rights::COPIED } else { Asked(access).over(source.rights) };
            prop_assert_eq!(model.given(PLACE), made.ok().map(|kind| Object::Token(rights, kind)));
        }
        model.heap.guest().write_words(ATTRIBUTES, &[12, descriptor, 0]).unwrap();
        let given = duplicate_token_ex(model.tokens(), (Handle(0), AccessMask(access), SecurityIn::narrow(ATTRIBUTES), InfoClass(2), InfoClass(2), out()));
        let refused = matches!(given, Err(Halt::Refused(_)));
        prop_assert_eq!((refused, given == failed(WinError::INVALID_HANDLE)), (descriptor != 0, descriptor == 0));
    }
}
