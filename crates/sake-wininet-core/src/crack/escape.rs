//! `%XX` を戻す規則。

/// 16 進の数字 `unit` の値。
fn digit(unit: u16) -> Option<u8> {
    let c = u8::try_from(unit).ok().map(char::from);
    c.and_then(|c| c.to_digit(16)).and_then(|v| u8::try_from(v).ok())
}

/// 先頭の `%XX` が戻すバイト。`%` でないか、二桁が無いなら `None`。
fn escaped<T: Copy + Into<u16>>(units: &[T]) -> Option<u8> {
    match *units {
        [percent, high, low, ..] if percent.into() == u16::from(b'%') => Some(digit(high.into())?.wrapping_mul(16).wrapping_add(digit(low.into())?)),
        _ => None,
    }
}

/// `units` の `%XX` を戻した並びと、戻せない `%` があったか。
fn decoded<T: Copy + Into<u16> + From<u8>>(units: &[T]) -> (Vec<T>, bool) {
    let mut out = Vec::with_capacity(units.len());
    let mut broken = false;
    let mut rest = units;
    while let Some((&first, after)) = rest.split_first() {
        match escaped(rest) {
            Some(byte) => {
                out.push(T::from(byte));
                rest = rest.get(3..).unwrap_or_default();
            }
            None => {
                broken |= first.into() == u16::from(b'%');
                out.push(first);
                rest = after;
            }
        }
    }
    (out, broken)
}

/// `%XX` を全て戻す。戻せない `%` はそのまま残す。
///
/// # 契約
/// - 後: 上の通り。長さは `units` を超えない @test(escapes_shrink_and_keep_other_units)
#[must_use]
pub fn lenient<T: Copy + Into<u16> + From<u8>>(units: &[T]) -> Vec<T> {
    decoded(units).0
}

/// ホスト・利用者・合言葉・ポートの戻し方: 戻せない `%` と、戻した 0 は URL が正しくないので `None`。
///
/// # 契約
/// - 後: 上の通り @test(a_strict_unescape_refuses_broken_escapes_and_zeros)
#[must_use]
pub fn strict(units: &[u8]) -> Option<Vec<u8>> {
    let (out, broken) = decoded(units);
    (!broken && !out.contains(&0)).then_some(out)
}

/// ICU_DECODE の写し先の中の戻し方: `units` (終わりの 0 を含まない) を写した後、頭から戻した並びと 0 を上へ書く。戻した 0 で
/// 書くのを止め、後ろには写したままが残る。返すのは写し先の中身 (長さは `units` と同じ)。
///
/// # 契約
/// - 後: 上の通り @test(an_in_place_decode_keeps_the_length_and_the_tail)
#[must_use]
pub fn in_place<T: Copy + Into<u16> + From<u8> + Default + PartialEq>(units: &[T]) -> Vec<T> {
    let out = lenient(units);
    let written = out.iter().position(|unit| *unit == T::default()).map_or(out.len(), |at| at);
    let mut buffer = units.to_vec();
    for (place, unit) in buffer.iter_mut().zip(out.iter().take(written)) {
        *place = *unit;
    }
    if let Some(place) = buffer.get_mut(written) {
        *place = T::default();
    }
    buffer
}
