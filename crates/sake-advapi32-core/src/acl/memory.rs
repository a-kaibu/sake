//! メモリの中の一覧を読む。

use sake_winapi::guest::{Guest, OrFault as _, Va};
use sake_winapi::step::Halt;

use super::{Base, HEAD, Listed, Listing, Verdict, verdict};
use crate::cases::Advapi32Case;

/// 一覧の頭の言う大きさ。
fn size([_, _, low, high, _, _, _, _]: [u8; HEAD]) -> usize {
    usize::from(u16::from_le_bytes([low, high]))
}

/// 番地 `acl` の一覧のバイト (頭の大きさの分)。
///
/// # 契約
/// - 後: 頭の大きさのとおりのバイト。読めないか、頭の大きさが頭より小さければ `None` @test(entries_are_added_in_order) @test(sake::guests acls::the_default_host_matches_windows)
///
/// # Errors
///
/// 触れられないことの外の止まり方。
pub fn read_acl(guest: &mut Guest<'_>, acl: Va) -> Result<Option<Vec<u8>>, Halt> {
    let Ok(head) = guest.read(acl).or_fault()? else { return Ok(None) };
    let size = size(head);
    if size < HEAD {
        return Ok(None);
    }
    Ok(guest.read_vec(acl, size).or_fault()?.ok())
}

/// 番地 `acl` の一覧のバイト (頭の大きさの分)。[`read_acl`] と違い、触れなければ `Fault`。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`
/// - 後: 頭の大きさのとおりのバイト (頭より小さければ頭だけ) @test(entries_are_added_in_order) @test(sake::guests rawptr::the_default_host_matches_windows)
pub(super) fn touch_acl(guest: &mut Guest<'_>, acl: Va) -> Result<Vec<u8>, Halt> {
    let size = size(guest.read(acl)?);
    guest.read_vec(acl, size.max(HEAD))
}

/// 番地 `acl` の正しい一覧のバイト。
///
/// # 契約
/// - 拒む: SID の後の中身による項目のある一覧
/// - 後: [`verdict`] が正しければバイト、正しくなければ (NULL も読めないものも) `None` @test(entries_are_added_in_order) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn valid_acl(guest: &mut Guest<'_>, acl: Va) -> Result<Option<Vec<u8>>, Halt> {
    let Some(bytes) = read_acl(guest, acl)? else { return Ok(None) };
    match verdict(&bytes) {
        Verdict::Valid => Ok(Some(bytes)),
        Verdict::Broken => Ok(None),
        Verdict::Unmeasured => Err(Halt::Refused(Advapi32Case::AceWithData.into())),
    }
}

/// 番地 `list` の `len` バイトの並びの項目の数 (65535 で止まる)。
///
/// # 契約
/// - 拒む: 触れない番地は `Fault`。大きさ 0 の項目
/// - 後: 前から項目の頭だけを読んで進み ([`Listing::take`])、ちょうど終われば項目の数。途中で終わる並びと、渡した版 `revision` で置けない
///   種類のある並びは `None`。SID は見ない @test(a_run_of_entries_is_put_at_its_place) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
pub(super) fn listed(guest: &mut Guest<'_>, list: Va, len: u32, revision: u8) -> Result<Option<u16>, Halt> {
    let mut state = Listing::start(len, revision);
    loop {
        state = match state {
            Listed::More(listing) => {
                let [head] = guest.words(Va::new(Base(list.get()).at(listing.at())))?;
                listing.take(head)
            }
            Listed::Items(items) => return Ok(Some(items)),
            Listed::Refused => return Ok(None),
            Listed::Endless => return Err(Halt::Refused(Advapi32Case::ZeroSizedAce.into())),
        };
    }
}
