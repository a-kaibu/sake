//! 名前で問い合わせて値を返す。

use super::*;

/// [`get_metadata_by_name`] の中身。
///
/// # 契約
/// - 拒む: [`get_metadata_by_name`] の拒むもの
/// - 後: 値を書いた @test(sake::guests wicnames::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 塊を探した後で止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, Va, Va) -> Result<(), Halt>)]
pub(super) fn named(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, name: Va, out: Va) -> Result<(), Halt> {
    const API: &str = "IWICMetadataQueryReader::GetMetadataByName";
    let reader = reader_at(ctx, API, this)?;
    given(name)?;
    let text = needs::units(ctx, name)?;
    let source = &reader.source;
    let ansi = needs::narrowing(ctx);
    let answer = source.meta.find(source.place, &text, &asked(ctx, API, source)?.opened, ansi);
    stirred(ctx, API, source, Stir { cleared: answer.cleared, named: answer.named, reached: answer.reached, opened: answer.opened, listing: false })?;
    match answer.result {
        Ok(Found::Value(value)) => {
            if out.get() != 0 {
                variant(ctx, out, &value)?;
            }
            Ok(())
        }
        Ok(Found::Block(place)) => {
            loads::reader(ctx, out.get() != 0 && matches!(place, Place::Xmp(_)))?;
            if out.get() != 0 {
                inner(ctx, API, &reader, place, &text, out)?;
            }
            loads::automation(ctx, Deed::ImagingBlock)?;
            Ok(())
        }
        Err(miss) => {
            let whole = source.place == Place::Whole;
            if miss == Miss::Slash && whole {
                loads::photo(ctx)?;
            }
            Err(match missed(miss, whole) {
                Some(refusal) => Halt::from(refusal),
                None => unsupported(API, WindowscodecsCase::Metadata).into(),
            })
        }
    }
}

/// 塊 `place` の新しい読み手を VARIANT に書く。
///
/// # 契約
/// - 拒む: 書けなければ access violation
/// - 後: 読み手の参照は 1 で、`parent` と同じデコーダーの参照を一つ持つ。居場所は `parent` の居場所に `text` をつないだもの @test(sake::guests wicholds::the_default_host_matches_windows) @test(sake::guests wicnames::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, &MetaReader, Place, &[u16], Va) -> Result<(), Halt>)]
pub(super) fn inner(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, parent: &MetaReader, place: Place, text: &[u16], out: Va) -> Result<(), Halt> {
    let source = Source { place, ..parent.source.clone() };
    retain(ctx, api, source.owner)?;
    let addr = made(ctx, Object::Reader(MetaReader { source, path: [parent.path.as_slice(), text].concat() }))?;
    let unknown = shown(ctx, addr, Face::Unknown)?;
    write(ctx, out, &laid(VT_UNKNOWN, unknown, 0))
}

/// 見つからない訳の答え。`whole` は全体の読み手に尋ねたか。
///
/// # 契約
/// - 拒む: 測っていない塊と名前は `None`
/// - 後: 訳ごとの答え @test(sake::guests wicnames::the_default_host_matches_windows) @kani(wic_misses_are_failures)
pub(super) const fn missed(miss: Miss, whole: bool) -> Option<Refusal> {
    Some(match miss {
        Miss::Slash if whole => Refusal::PropertyNotSupported,
        Miss::Slash | Miss::Star => Refusal::RootOnly,
        Miss::Kind => Refusal::WrongState,
        Miss::Word => Refusal::InvalidQuery,
        Miss::Index => Refusal::InvalidQueryCharacter,
        Miss::Far => Refusal::ValueOverflow,
        Miss::Absent => Refusal::PropertyNotFound,
        Miss::Argument => Refusal::InvalidArgument,
        Miss::Within => Refusal::UnexpectedMetadata,
        Miss::Mismatch => Refusal::TypeMismatch,
        Miss::Range => Refusal::TypeOverflow,
        Miss::Broken(fault) => faulted(fault),
        Miss::Unmeasured => return None,
    })
}
