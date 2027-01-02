//! core の関数の借りる状態を組み立てる: user32 の入力の状態を [`Desk`] にする。

use kome::{ObjectId, ProcessId};
use sake::win::ctx::Ctx;
use sake::win::Core;
use sake::win::handles::{Handle, Object};
use sake::win::args::Hwnd;
use sake::win::step::Guest;
use sake::win::word::Word;
use sake_dinput_core::device::Front;
use sake_dinput_core::handlers::{Desk, Desks, Listener as Heard, Listening, View};
use sake_dinput_core::object::{Edition, Gear};
use sake_input_core::dinput::queue::{Buffer, Read};
use sake_user32::input::feeds::{Alarm, Listener, Watch};
use sake_user32::{Travel, User};

use super::{Dinput8, needs};
use sake::end::End;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_dinput_core::handlers::com::Com;
use sake_dinput_core::handlers::enumerate::Listing;
use sake_dinput_core::object::{Face, Kind};
use sake::win::ole32::com::Interface;
use super::vtables;
use crate::dinput::vtables as classic;
use sake_dinput_core::handlers::notice::Refs;
use sake::win::Reply;
use sake::win::callback::{Arg, Callback};
use sake_save::Save;

impl Carry<Dinput8> for Refs {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dinput8>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        let process = ctx.core().process;
        let kernel = &mut *ctx.env().kernel;
        match self {
            Refs::Retain(event) => {
                kernel.retain_object(process, event)?;
            }
            Refs::Release(event) => {
                kernel.release_object(process, event)?;
            }
        }
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(sake::win::state("DirectInput の参照の頼みは待たない"))
    }
}

impl Carry<Dinput8> for Listing {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dinput8>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        Ok(match self {
            Listing::Error(error) => {
                ctx.set_last_error(error)?;
                Carried::Now(0, keep)
            }
            Listing::Call { callback, block, context } => {
                let args = vec![Arg::Block(block), Arg::Value(context)];
                Carried::Later(Reply::Call(Callback { target: callback, args: args.into(), then: keep.then() }))
            }
        })
    }

    fn received(arrived: Arrived<'_>) -> Result<u32, End> {
        arrived.result()
    }
}

/// `kind` のオブジェクトの `face` の仮想関数の表。
const fn interface(kind: Kind, face: Face) -> &'static Interface {
    match (kind, face) {
        (Kind::Input(Edition::Eight), Face::Ansi) => &vtables::IDIRECTINPUT8A,
        (Kind::Input(Edition::Eight), Face::Wide) => &vtables::IDIRECTINPUT8W,
        (Kind::Input(Edition::Eight), Face::Unknown) => &vtables::IDIRECTINPUT8_UNKNOWN,
        (Kind::Device(Edition::Eight, _, _), Face::Ansi) => &vtables::IDIRECTINPUTDEVICE8A,
        (Kind::Device(Edition::Eight, _, _), Face::Wide) => &vtables::IDIRECTINPUTDEVICE8W,
        (Kind::Device(Edition::Eight, _, _), Face::Unknown) => &vtables::IDIRECTINPUTDEVICE8_UNKNOWN,
        (Kind::Input(Edition::Classic), Face::Ansi) => &classic::IDIRECTINPUTA,
        (Kind::Input(Edition::Classic), Face::Wide) => &classic::IDIRECTINPUTW,
        (Kind::Input(Edition::Classic), Face::Unknown) => &classic::IDIRECTINPUT_UNKNOWN,
        (Kind::Device(Edition::Classic, _, _), Face::Ansi) => &classic::IDIRECTINPUTDEVICEA,
        (Kind::Device(Edition::Classic, _, _), Face::Wide) => &classic::IDIRECTINPUTDEVICEW,
        (Kind::Device(Edition::Classic, _, _), Face::Unknown) => &classic::IDIRECTINPUTDEVICE_UNKNOWN,
    }
}

impl Carry<Dinput8> for Com {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dinput8>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        Ok(match self {
            Com::New(kind, face) => Carried::Now(ctx.com_object(interface(kind, face))?, keep),
            Com::Free(address) => {
                ctx.free_com_object(address)?;
                Carried::Now(0, keep)
            }
            Com::Release(event) => {
                let process = ctx.core().process;
                ctx.env().kernel.release_object(process, event)?;
                Carried::Now(0, keep)
            }
        })
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(sake::win::state("DirectInput の区画の頼みは待たない"))
    }
}

/// user32 の状態。
pub(crate) struct UserDesk<'a> {
    user: &'a mut User,
    core: &'a Core,
    process: ProcessId,
}

/// [`UserDesk`] の型の族。
pub(crate) struct UserDesks;

impl Desks for UserDesks {
    type Desk<'a> = UserDesk<'a>;
}

impl Desk for UserDesk<'_> {
    fn detached(&self, feed: u32) -> bool {
        self.user.detached(feed)
    }

    fn front(&self, window: Option<Hwnd>) -> Front {
        needs::front_of(self.user, window)
    }

    fn events(&self, gear: Gear) -> u64 {
        needs::events_of(self.user, gear)
    }

    fn buttons(&self) -> [u8; 3] {
        self.user.desktop.pointer.buttons()
    }

    fn keys_since(&self, since: u64) -> [u8; 256] {
        self.user.desktop.scans.since(since)
    }

    fn travel(&self, edition: Edition, feed: u32) -> Travel {
        needs::travel_of(self.user, edition, feed)
    }

    fn left(&self, edition: Edition, window: Option<Hwnd>, feed: u32) -> Option<Travel> {
        needs::left_of(self.user, edition, window, feed)
    }

    fn attachable(&self, hwnd: Hwnd) -> Option<bool> {
        needs::attachable_of(self.user, hwnd)
    }

    fn stop(&mut self, feed: u32) {
        self.user.release_grab(feed);
        if let Some(watch) = self.user.desktop.feeds.get_mut(feed) {
            watch.stop();
        }
    }

    fn buffer(&self, feed: u32) -> Option<Buffer> {
        self.user.desktop.feeds.get(feed).map(|watch| watch.feed.buffer().clone())
    }

    fn close(&mut self, feed: u32) {
        self.user.release_grab(feed);
        self.user.desktop.feeds.close(feed);
    }

    fn open(&mut self, Listening { feed, listener, window, event, exclusive }: Listening) -> u32 {
        let listener = match listener {
            Heard::Keyboard => Listener::Keyboard,
            Heard::ClassicMouse => Listener::ClassicMouse,
            Heard::Mouse => Listener::Mouse,
        };
        let process = self.process;
        let alarm = event.map(|event| Alarm { process, event });
        let number = self.user.desktop.feeds.open(Watch::new(feed, listener, window, alarm));
        if exclusive && let Some((hwnd, _)) = window {
            self.user.grab(number, hwnd, self.process);
        }
        number
    }

    fn read(&mut self, feed: u32, want: u32, peek: bool) -> Option<Read> {
        self.user.desktop.feeds.get_mut(feed).map(|watch| watch.feed.buffer_mut().read(want, peek))
    }

    fn image_of(&self, at: u32) -> Option<u32> {
        self.core.guest_image_at(at).map(|(base, _, _)| base)
    }

    fn event(&self, handle: Handle) -> Option<ObjectId> {
        match self.core.handles.get(handle) {
            Some(Object::Event(signal)) => Some(signal.object),
            _ => None,
        }
    }
}

/// DirectInput の方法の借りる状態。
pub(crate) fn view<'a>(ctx: &'a mut Ctx<'_, '_, Dinput8>) -> View<'a, UserDesk<'a>> {
    let process = ctx.process();
    let word = if ctx.view().is_wide() { Word::Wide } else { Word::Narrow };
    let (dinput, under, core, env) = ctx.layers();
    View {
        word,
        guest: Guest::new(env, process),
        objects: &mut dinput.objects,
        formats: &mut dinput.formats,
        app: &mut dinput.app,
        acquired: &mut dinput.acquired,
        desk: UserDesk { user: &mut under.user, core, process: core.process },
    }
}
