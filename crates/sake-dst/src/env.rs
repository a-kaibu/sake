//! 確かめる種を、環境変数で決める。

use std::ops::Range;

/// 環境変数 `name` の数 (無ければ `None`)。
fn number(name: &str) -> Result<Option<u64>, String> {
    match std::env::var(name) {
        Ok(text) => text.parse().map(Some).map_err(|error| format!("{name}={text}: {error}")),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(error) => Err(format!("{name}: {error}")),
    }
}

/// 確かめる種。環境変数 `SAKE_DST_SEED` があればその種だけ (再現)、無ければ 0 から `SAKE_DST_SEEDS` 個 (それも無ければ `count` 個)。
///
/// # Errors
///
/// 環境変数が数でない。
pub fn seeds(count: u64) -> Result<Range<u64>, String> {
    Ok(match number("SAKE_DST_SEED")? {
        Some(seed) => seed..seed.saturating_add(1),
        None => 0..number("SAKE_DST_SEEDS")?.unwrap_or(count),
    })
}
