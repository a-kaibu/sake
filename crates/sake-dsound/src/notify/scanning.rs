//! 鳴っている位置が通知の位置を越えたかを調べる。

use sake_dsound_core::cursor;
use sake_dsound_core::notify::STOP;
use crate::cases::DsoundCase;
use super::super::Kind;
use sake::end::End;
use sake::win::ctx::Ctx;
use super::super::Dsound;
use sake::win::api::unsupported;
use super::*;

/// 通知の走査の本体。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32, bool, Option<(u32, u32)>) -> Result<(), End>)]
pub(super) fn scan_mode(ctx: &mut Ctx<'_, '_, Dsound>, target: u32, stop_fires: bool, seek: Option<(u32, u32)>) -> Result<(), End> {
    let now = ctx.now();
    let mut fire = Vec::new();
    {
        let Kind::Buffer(buffer) = super::super::api::dobject_mut(ctx, API, target)? else { return Err(unsupported(API, DsoundCase::NotifyTargetNotBuffer)) };
        let playing = buffer.is_playing(now);
        let looping = buffer.is_looping();
        let interval_looping = if playing { looping } else { buffer.notify_looping };
        let interval_playing = playing || buffer.notify_was_playing;
        let starting = playing && !buffer.notify_was_playing;
        let advanced = since_scan(buffer, now);
        let clocked = cursor::Clocked { cursor: buffer.notify_cursor, total: buffer.notify_total, advanced };
        let (previous, mut total, forward) = cursor::travel(clocked, seek.map(|(from, to)| cursor::Seek { from, to }));
        if interval_playing && !interval_looping {
            total = total.min(u64::from(buffer.bytes.get()));
        }
        let current = cursor::position(buffer.bytes.get(), total, interval_looping);
        for note in &buffer.notifications {
            if note.offset == STOP {
                if stop_fires && !playing {
                    fire.push(note.event);
                }
                continue;
            }
            let crossed = cursor::distance(cursor::Scan { size: buffer.bytes.get(), from: previous, looping: interval_looping }, note.offset).is_some_and(|at| u64::from(at) <= forward);
            if interval_playing && (crossed || (starting && note.offset == current)) {
                fire.push(note.event);
            }
        }
        buffer.notify_cursor = current;
        buffer.notify_total = total;
        buffer.notify_scan_time = now;
        buffer.notify_was_playing = playing;
        buffer.notify_looping = looping;
    }
    for handle in fire {
        if let Some(event) = ctx.core().event(handle) {
            ctx.raise_signal(event)?;
        }
    }
    Ok(())
}
