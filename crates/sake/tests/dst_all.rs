//! sake が動かす golden のあるゲストを全て DST で確かめる (docs/dst.md)。ゲストは guest/guests.toml から取るので、足したゲストは
//! 手で何も書かなくても対象になる。PR では決まった一部だけを確かめ、毎朝の CI が `SAKE_DST_EVERY=1` で全てを確かめる。
//!
//! - `SAKE_DST_EVERY`: 何本に一本を調べるか (無ければ [`SAMPLE`])。1 なら全て。
//! - `SAKE_DST_SEEDS`: 一つのゲストを調べる種の数。
//! - `SAKE_DST_SEED`: 初めの種。無ければ、全てを調べるときは日ごとに変わり (毎日違う世界を調べる)、一部のときは 0。
//! - `SAKE_DST_GUESTS`: 調べるゲストの名前 (`,` で区切る)。

use std::ops::Range;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use sake_dst_windows::{Plan, Subject, explore, run};
use sake_testkit::{GUESTS, Guest};

#[path = "common/machine_fonts.rs"]
mod machine_fonts;

/// 一つのゲストを調べる種の数 (指定が無いとき)。
const SEEDS: u64 = 2;

/// 指定が無いとき、何本に一本を調べるか。
const SAMPLE: u64 = 64;

/// 既定の世界でこの数より多くの命令を実行するゲストは、ここでは調べない。一つの世界を何度も動かすので、重いゲストは
/// 一つで何分もかかる。そのうち調べたいものは `dst.rs` の `subjects!` に書く。
const HEAVY_STEPS: u64 = 2_000_000;

/// 環境変数 `name` の値 (無ければ `None`)。
fn variable(name: &str) -> Result<Option<String>, String> {
    match std::env::var(name) {
        Ok(text) => Ok(Some(text)),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(error) => Err(format!("{name}: {error}")),
    }
}

/// 環境変数 `name` の数 (無ければ `None`)。
fn number(name: &str) -> Result<Option<u64>, String> {
    variable(name)?.map(|text| text.parse().map_err(|error| format!("{name}={text}: {error}"))).transpose()
}

/// 何本に一本を調べるか。名前を指定したときは、その全て。
fn every() -> Result<u64, String> {
    Ok(match (number("SAKE_DST_EVERY")?, variable("SAKE_DST_GUESTS")?) {
        (Some(every), _) => every.max(1),
        (None, Some(_)) => 1,
        (None, None) => SAMPLE,
    })
}

/// 調べる種。
fn seeds() -> Result<Range<u64>, String> {
    let count = match number("SAKE_DST_SEEDS")? {
        Some(count) => count,
        None => SEEDS,
    };
    let first = if let Some(seed) = number("SAKE_DST_SEED")? {
        seed
    } else if every()? == 1 {
        let since = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|error| format!("時計: {error}"))?;
        (since.as_secs() / 86_400).saturating_mul(count)
    } else {
        0
    };
    Ok(first..first.saturating_add(count))
}

/// golden があり、sake も動かすゲストを調べる。実機で表を測るだけのゲスト (guests.toml の measured_only) は、sake が同じ出力を
/// 作らず、命令の数を見るための一回の実行だけで何分もかかる。
const fn explorable(guest: &Guest) -> bool {
    guest.golden.is_some() && guest.sake
}

/// 調べるゲスト。
fn chosen() -> Result<Vec<&'static Guest>, String> {
    let only = variable("SAKE_DST_GUESTS")?;
    let step = usize::try_from(every()?).map_err(|error| format!("SAKE_DST_EVERY: {error}"))?;
    let chosen: Vec<&Guest> = GUESTS
        .iter()
        .filter(|guest| explorable(guest) && only.as_ref().is_none_or(|only| only.split(',').any(|name| name == guest.name)))
        .step_by(step)
        .collect();
    if chosen.is_empty() {
        return Err("調べるゲストが無い".to_owned());
    }
    Ok(chosen)
}

/// 一つのゲストを調べる。重いゲストは調べない (`Ok(false)`)。
fn holds(guest: &Guest, fonts: &[sake::run::MachineFont<'_>], seeds: Range<u64>) -> Result<bool, String> {
    let subject = Subject::new(sake::run::Program::exe(guest.exe).with_fonts(fonts));
    // 既定の世界で panic するものも、下の explore が見つける。
    let plain = std::panic::catch_unwind(|| run::<sake_windows::All>(&subject, &Plan::default(), &[]));
    if let Ok(Ok(ran)) = plain && ran.outcome.steps > HEAVY_STEPS {
        return Ok(false);
    }
    explore::<sake_windows::All>(&subject, seeds).map(|()| true).map_err(|failure| format!("{} (SAKE_DST_GUESTS={} SAKE_DST_SEED={} で再現): {failure}", guest.name, guest.name, failure.seed))
}

#[test]
fn every_guest() {
    let result = seeds().and_then(|seeds| {
        let guests = chosen()?;
        let next = AtomicUsize::new(0);
        let failures = Mutex::new(Vec::new());
        let threads = std::thread::available_parallelism().map_err(|error| format!("並べる数: {error}"))?;
        machine_fonts::with_machine_fonts(|fonts| {
            std::thread::scope(|scope| {
                for _ in 0..threads.get() {
                    scope.spawn(|| {
                        while let Some(guest) = guests.get(next.fetch_add(1, Ordering::Relaxed)) {
                            let began = std::time::Instant::now();
                            let held = holds(guest, fonts, seeds.clone());
                            println!("{} {:.1}s {held:?}", guest.name, began.elapsed().as_secs_f32());
                            if let Err(failure) = held
                                && let Ok(mut failures) = failures.lock()
                            {
                                failures.push(failure);
                            }
                        }
                    });
                }
            });
            Ok(())
        })?;
        let failures = failures.into_inner().map_err(|error| format!("失敗の記録: {error}"))?;
        if failures.is_empty() { Ok(()) } else { Err(failures.join("\n")) }
    });
    assert_eq!(result, Ok(()));
}

#[test]
fn a_guest_that_only_measures_a_table_is_not_explored() {
    let table = GUESTS.iter().find(|guest| guest.golden.is_some() && !guest.sake);
    assert_eq!(table.map(explorable), Some(false));
}
