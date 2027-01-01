//! 呼んだプログラムの CREDENTIAL を読み、引いた資格情報をブロックに並べる。

use sake_winapi::encoding::Encoding;
use sake_kernel32_core::codepage;
use sake_num::host_len;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{Vault, block, guest, refused, text};
use crate::cases::Advapi32Case;
use crate::store::header::{Header, Row};
use crate::store::image::{Attribute, Credential, Sizes, image};
use crate::store::{Draft, Found, MOST_ATTRIBUTES, MOST_BLOB, MOST_VALUE};

/// 置き場の上限を決める大きさの並び。
struct Counted {
    /// 並びの番地。
    at: Va,
    /// 並びのバイト数。
    size: u32,
    /// 置き場の受け付ける上限。
    most: usize,
}

/// 並びのバイト。上限を超えれば、超える長さの 0 の並び (置き場が断る)。
fn bytes(vault: &mut dyn Vault, Counted { at, size, most }: Counted) -> Result<Vec<u8>, Halt> {
    let size = host_len(size);
    if size > most { Ok(vec![0; most.saturating_add(1)]) } else { guest(vault).read_vec(at, size) }
}

/// 番地 `at` の CREDENTIAL の欄。4 GiB より先を指す欄があれば `None`。
fn header(vault: &mut dyn Vault, at: Va) -> Result<Option<Header>, Halt> {
    let wide = vault.is_wide();
    let bytes = guest(vault).read_vec(at, Sizes::of(wide).credential)?;
    Ok(Header::read(&bytes, wide))
}

/// 番地 `at` の属性の欄。4 GiB より先を指す欄があれば `None`。
fn row(vault: &mut dyn Vault, at: Va) -> Result<Option<Row>, Halt> {
    let wide = vault.is_wide();
    let bytes = guest(vault).read_vec(at, Sizes::of(wide).attribute)?;
    Ok(Row::read(&bytes, wide))
}

/// 番地 `at` の CREDENTIAL の中身。上限を超える数と大きさは、超えたまま置き場へ渡す。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`、長すぎるか変換できない文字列は `Refused`
/// - 後: 中身。4 GiB より先を指す欄があれば `None` @test(what_is_written_is_read_back) @test(sake::guests credstore::the_default_host_matches_windows)
pub(super) fn draft(vault: &mut dyn Vault, chars: Encoding, at: Va) -> Result<Option<Draft>, Halt> {
    let Some(Header { flags, kind, target, comment, size, blob, persist, count, list, alias, user }) = header(vault, at)? else { return Ok(None) };
    let target = text(vault, chars, Va::new(target))?;
    let comment = text(vault, chars, Va::new(comment))?;
    let blob = bytes(vault, Counted { at: Va::new(blob), size, most: MOST_BLOB })?;
    let mut attributes = Vec::new();
    let mut at = Va::new(list);
    for _ in 0..count.min(MOST_ATTRIBUTES.saturating_add(1)) {
        if count > MOST_ATTRIBUTES {
            attributes.push((None, 0, Vec::new()));
            continue;
        }
        let Some(Row { keyword, flags, size, value }) = row(vault, at)? else { return Ok(None) };
        let keyword = text(vault, chars, Va::new(keyword))?;
        let value = bytes(vault, Counted { at: Va::new(value), size, most: MOST_VALUE })?;
        attributes.push((keyword, flags, value));
        at = at.wrapping_add(if vault.is_wide() { 24 } else { 16 });
    }
    let alias = text(vault, chars, Va::new(alias))?;
    let user = text(vault, chars, Va::new(user))?;
    Ok(Some(Draft { flags, kind, persist, target, comment, blob, attributes, alias, user }))
}

/// 返す文字の形。
#[derive(Clone, Copy)]
pub(super) struct Told {
    chars: Encoding,
    code_page: codepage::CodePage,
}

impl Told {
    pub(super) fn to(vault: &dyn Vault, chars: Encoding) -> Self {
        Self { chars, code_page: vault.code_page() }
    }

    /// 終わりの 0 を付けた、呼んだ側の形のバイトの並び。
    fn encoded(self, units: &[u16]) -> Result<Vec<u8>, Halt> {
        let units = [units, &[0]].concat();
        match self.chars {
            Encoding::Wide => Ok(units.iter().flat_map(|unit| unit.to_le_bytes()).collect()),
            Encoding::Ansi => codepage::ansi(&units, self.code_page).ok_or_else(|| refused(Advapi32Case::UnreadableName)),
        }
    }

    /// 有れば [`Self::encoded`]。
    fn optional(self, units: Option<&Vec<u16>>) -> Result<Option<Vec<u8>>, Halt> {
        Ok(match units {
            None => None,
            Some(units) => Some(self.encoded(units)?),
        })
    }

    /// 引いた資格情報を並べる形にする。
    pub(super) fn rendered(self, found: &Found<'_>) -> Result<Credential, Halt> {
        let stored = found.stored;
        let mut attributes = Vec::with_capacity(stored.attributes.len());
        for attribute in &stored.attributes {
            attributes.push(Attribute { keyword: self.encoded(&attribute.keyword)?, flags: attribute.flags, value: attribute.value.clone() });
        }
        Ok(Credential {
            flags: found.flags,
            kind: stored.kind.number(),
            target: self.encoded(&found.target)?,
            comment: self.optional(stored.comment.as_ref())?,
            written: stored.written,
            blob: stored.returned_blob().to_vec(),
            persist: stored.persist.number(),
            attributes,
            alias: self.optional(stored.alias.as_ref())?,
            user: self.optional(stored.user.as_ref())?,
        })
    }
}

/// ブロックに並べる形。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    /// 構造体一つ (`CredRead`)。
    Single,
    /// 番地の表と構造体 (`CredEnumerate`)。
    Table,
}

/// `list` を新しいブロックに並べて番地を返す。
///
/// # 契約
/// - 拒む: ヒープが尽きれば `Refused`
/// - 後: ブロックの番地。CredFree で返せる @test(what_is_written_is_read_back) @test(sake::guests credstore::the_default_host_matches_windows)
pub(super) fn arranged(vault: &mut dyn Vault, list: &[Credential], shape: Shape) -> Result<u32, Halt> {
    let exhausted = || refused(Advapi32Case::HeapExhausted);
    let sizes = Sizes::of(vault.is_wide());
    let table = shape == Shape::Table;
    let len = image(0, list, table, sizes).ok_or_else(exhausted)?.len();
    let at = block(vault, len)?;
    let bytes = image(at, list, table, sizes).ok_or_else(exhausted)?;
    guest(vault).write(Va::new(at), &bytes)?;
    Ok(at)
}
