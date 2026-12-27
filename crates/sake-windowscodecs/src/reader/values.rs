//! メタデータの値をゲストに書く。

use super::*;

/// VT_UNKNOWN。
pub(super) const VT_UNKNOWN: u8 = 13;

/// 種類 `kind` と二つの語の PROPVARIANT。
///
/// # 契約
/// - 後: 種類・0 の予約・値の 16 バイト @test(sake::guests wicmeta::the_default_host_matches_windows)
pub(super) const fn laid(kind: u8, first: u32, second: u32) -> [u8; 16] {
    let ([a, b, c, d], [e, f, g, h]) = (first.to_le_bytes(), second.to_le_bytes());
    [kind, 0, 0, 0, 0, 0, 0, 0, a, b, c, d, e, f, g, h]
}

/// VT_VECTOR の、PROPVARIANT の二つ目のバイト。
pub(super) const VECTOR: u8 = 0x10;

/// 値を PROPVARIANT に書く。文字列と並びは新しいブロックに置く。
///
/// # 契約
/// - 拒む: ブロックを取れなければ E_OUTOFMEMORY。書けなければ access violation
/// - 後: 値の種類ごとの PROPVARIANT @test(sake::guests wicmeta::the_default_host_matches_windows) @test(sake::guests wickinds::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ブロックを取った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Va, &Value) -> Result<(), Halt>)]
pub(super) fn variant(ctx: &mut Ctx<'_, '_, Windowscodecs>, out: Va, value: &Value) -> Result<(), Halt> {
    let count = |len: usize| u32::try_from(len).map_err(|_| Halt::from(Refusal::OutOfMemory));
    let laid = match value {
        Value::Empty => laid(0, 0, 0),
        Value::Flag(flag) => laid(11, u32::from(*flag), 0),
        Value::Byte(byte) => laid(17, u32::from(*byte), 0),
        Value::Short(word) => laid(18, u32::from(*word), 0),
        Value::Long(long) => laid(19, *long, 0),
        Value::Text(text) => laid(30, placed(ctx, &[text.as_slice(), &[0]].concat())?, 0),
        Value::Wide(units) => {
            let bytes: Vec<u8> = units.iter().chain([&0]).flat_map(|unit| unit.to_le_bytes()).collect();
            laid(31, placed(ctx, &bytes)?, 0)
        }
        Value::Blob(bytes) => laid(65, count(bytes.len())?, placed(ctx, bytes)?),
        Value::Bytes(bytes) => vector(laid(17, count(bytes.len())?, placed(ctx, bytes)?)),
        Value::Shorts(words) => {
            let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
            vector(laid(18, count(words.len())?, placed(ctx, &bytes)?))
        }
        Value::Block(_) => return Err(state("塊の値").into()),
    };
    write(ctx, out, &laid)
}

/// 並びの種類にする。
///
/// # 契約
/// - 後: 種類に VT_VECTOR を足した PROPVARIANT @test(sake::guests wicmeta::the_default_host_matches_windows)
pub(super) const fn vector(laid: [u8; 16]) -> [u8; 16] {
    let [kind, _, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = laid;
    [kind, VECTOR, c, d, e, f, g, h, i, j, k, l, m, n, o, p]
}

/// `bytes` を新しいブロックに置く。
///
/// # 契約
/// - 拒む: ブロックを取れなければ E_OUTOFMEMORY
/// - 後: CoTaskMemFree で返せるブロックの番地 @test(sake::guests wicmeta::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ブロックを取った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &[u8]) -> Result<u32, Halt>)]
pub(crate) fn placed(ctx: &mut Ctx<'_, '_, Windowscodecs>, bytes: &[u8]) -> Result<u32, Halt> {
    let size = u32::try_from(bytes.len()).map_err(|_| Refusal::OutOfMemory)?;
    let addr = ctx.heap_alloc_zeroed(size)?.ok_or(Refusal::OutOfMemory)?;
    if !bytes.is_empty() {
        write(ctx, Va::new(addr), bytes)?;
    }
    Ok(addr)
}

/// IWICMetadataQueryReader::GetEnumerator。
///
/// # 契約
/// - 拒む: 読み手でなければ `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。名前を初めから並べる、参照 1 の IEnumString を書いて S_OK @test(sake::guests wicmeta::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_enumerator(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IWICMetadataQueryReader::GetEnumerator";
    let source = reader_at(ctx, API, this.0)?.source;
    settled(given(out).and_then(|()| {
        retain(ctx, API, source.owner)?;
        hand_out(ctx, Object::Names(Listing { source, at: 0, copied: false }), out)
    }))
}
