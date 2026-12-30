//! 書き換えと取り込みの命令の列を組む。

use super::{Bound, Run};

pub(super) fn uleb(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let [low, ..] = value.to_le_bytes();
        value >>= 7;
        if value == 0 {
            out.push(low & 0x7F);
            return;
        }
        out.push(low | 0x80);
    }
}

fn sleb(out: &mut Vec<u8>, mut value: i64) {
    loop {
        let [low, ..] = value.to_le_bytes();
        let low = low & 0x7F;
        value >>= 7;
        if (value == 0 && low & 0x40 == 0) || (value == -1 && low & 0x40 != 0) {
            out.push(low);
            return;
        }
        out.push(low | 0x80);
    }
}

pub(super) fn slots(run: Run) -> impl Iterator<Item = u64> {
    (0..run.count).map(move |number| run.start.saturating_add(number.saturating_mul(run.gap.saturating_add(1))))
}

/// 欄の位置へ動く命令。`set` は位置を決め、`add` は足し、`scaled` は欄の数を足す。
fn seek(out: &mut Vec<u8>, set: u8, add: u8, run: Run, scaled: Option<u8>) {
    out.push(set | 1);
    match (run.form, scaled) {
        (1, _) => {
            uleb(out, 0);
            out.push(add);
            uleb(out, run.start.saturating_mul(8));
        }
        (2, Some(scaled)) if run.start < 16 => {
            uleb(out, 0);
            out.push(scaled | u8::try_from(run.start).unwrap());
        }
        _ => uleb(out, run.start.saturating_mul(8)),
    }
}

pub(super) fn rebase_table(runs: &[Run]) -> Vec<u8> {
    let mut out = vec![0x11];
    for &run in runs {
        seek(&mut out, 0x20, 0x30, run, Some(0x40));
        let skip = run.gap.saturating_mul(8);
        if run.gap == 0 && run.form < 2 {
            out.push(0x50 | u8::try_from(run.count).unwrap());
        } else if run.gap == 0 && run.form == 2 {
            out.push(0x60);
            uleb(&mut out, run.count);
        } else if run.form == 3 {
            for _ in 0..run.count {
                out.push(0x70);
                uleb(&mut out, skip);
            }
        } else {
            out.push(0x80);
            uleb(&mut out, run.count);
            uleb(&mut out, skip);
        }
    }
    out.push(0);
    out
}

pub(super) fn bind_table(binds: &[Bound], lazy: bool) -> Vec<u8> {
    let mut out = vec![0x51];
    for bind in binds {
        if bind.ordinal < 0 {
            out.push(0x30 | (bind.ordinal.cast_unsigned() & 0xF));
        } else if bind.run.form == 4 {
            out.push(0x20);
            uleb(&mut out, u64::from(bind.ordinal.cast_unsigned()));
        } else {
            out.push(0x10 | bind.ordinal.cast_unsigned());
        }
        out.push(0x40 | u8::from(bind.weak));
        out.extend_from_slice(bind.name.as_bytes());
        out.push(0);
        out.push(0x60);
        sleb(&mut out, bind.addend);
        seek(&mut out, 0x70, 0x80, bind.run, None);
        let skip = bind.run.gap.saturating_mul(8);
        if bind.run.gap == 0 && bind.run.form == 0 {
            out.extend((0..bind.run.count).map(|_| 0x90));
        } else if bind.run.form == 1 {
            for _ in 0..bind.run.count {
                out.push(0xA0);
                uleb(&mut out, skip);
            }
        } else if bind.run.form == 2 && bind.run.gap < 16 {
            out.extend((0..bind.run.count).map(|_| 0xB0 | u8::try_from(bind.run.gap).unwrap()));
        } else {
            out.push(0xC0);
            uleb(&mut out, bind.run.count);
            uleb(&mut out, skip);
        }
        // (遅い束縛は一件ごとに区切る)
        if lazy {
            out.push(0);
        }
    }
    out.push(0);
    out
}
