//! 乱数の呼び出し列。Blood 版の bench.blood と同じ列・同じ要約値。

use crate::{Failed, Step, World, WAIT_FAILED};

fn next(seed: &mut u64) -> u64 {
    *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
    *seed >> 33
}

fn mix(sum: u64, value: u64) -> u64 {
    (sum ^ value).wrapping_mul(1_099_511_628_211)
}

fn value(step: Result<Step, Failed>) -> u64 {
    match step {
        Ok(Step::Done(v)) => u64::from(v),
        Ok(Step::Blocked(_)) => 1,
        Err(Failed::Refused(r)) => u64::from(r.code()) << 32,
        Err(Failed::Overflow(_)) => u64::from(WAIT_FAILED),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn syncw_run(calls: u64, start: u64) -> u64 {
    let mut seed = start;
    let mut w = World::default();
    w.mutex(None);
    w.mutex(Some(1));
    w.event(false, true);
    w.event(true, false);
    w.semaphore(1, 2).expect("セマフォ");
    w.section();
    let mut sum = 14_695_981_039_346_656_037;
    for _ in 0..calls {
        let me = (next(&mut seed) % 3) as u32 + 1;
        let handle = (next(&mut seed) % 7) as u32 * 4;
        let other = (next(&mut seed) % 7) as u32 * 4;
        let millis = (next(&mut seed) % 2) as u32;
        sum = mix(sum, match next(&mut seed) % 8 {
            0 => value(w.wait_one(me, handle, millis, false)),
            1 => value(w.wait_many(me, &[handle, other], false, millis, false)),
            2 => value(w.wait_many(me, &[handle, other], true, millis, false)),
            3 => value(w.signal_and_wait(me, handle, other, millis, false)),
            4 => w.release_mutex(handle, me).map_or_else(|r| u64::from(r.code()), |()| 1),
            5 => w.release_semaphore(handle, (next(&mut seed) % 3) as i32).map_or_else(|r| u64::from(r.code()) << 16, u64::from),
            6 => w.set_event(handle, millis == 0).map_or_else(|r| u64::from(r.code()), |()| 1),
            _ => {
                w.exit(me, None);
                0
            }
        });
    }
    sum
}
