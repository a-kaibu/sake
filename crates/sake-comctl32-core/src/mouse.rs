//! マウスの離れの追跡 (comctl32 の `_TrackMouseEvent`)。
//!
//! Windows 実機 (808) で user32 の `TrackMouseEvent` と同じ問いをして、同じ答えだった (guest/trackcc.golden と guest/track.golden)。

use sake_winapi::guest::Va;
use sake_winapi::step::{Ask, Halt, Operation, Step};

/// この関数の答えを user32 の `TrackMouseEvent` にする頼み。
#[derive(Debug, PartialEq, Eq)]
pub struct Track(pub Va);

impl Ask for Track {
    type Reply = ();
}

/// `_TrackMouseEvent(event)`。user32 の `TrackMouseEvent` と同じ。
pub struct TrackMouseEvent;

impl Operation for TrackMouseEvent {
    type Args = (Va,);
    type State<'a> = ();
    type Ask = Track;
    type Next = ();

    fn start((): (), (event,): (Va,)) -> Result<Step<Track, ()>, Halt> {
        Ok(Step::Ask(Track(event), ()))
    }

    fn resume((): (), (): (), (): ()) -> Result<Step<Track, ()>, Halt> {
        Err(Halt::Broken(sake_core::end::Broken::State("user32 に任せた関数が続きに戻った")))
    }
}
