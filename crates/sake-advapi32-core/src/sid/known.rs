//! 種類で決まった SID (advapi32 の `CreateWellKnownSid`・`IsWellKnownSid`)。
//!
//! 種類 (WELL_KNOWN_SID_TYPE) ごとの SID は、いつも同じものと、領域 (ドメインか機械) の SID の後に決まった部分を足すものと、
//! 作れないものに分かれる。表は Windows 実機の全ての答え (guest/sids.golden の known)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_winapi::args::{Psid, SidKind};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::memory::{place, read_valid};
use super::{HEAD, MOST_SUB_AUTHORITIES, REVISION, len as sid_len};
use crate::cases::Advapi32Case;

/// 種類の SID の決まり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Known {
    /// いつも同じ SID (権限の最後のバイトと部分)。
    Fixed(u8, &'static [u32]),
    /// 領域の SID の後に、この部分を足した SID。
    Domain(u32),
    /// 作れない。
    None,
}

/// 種類 0 からの SID の決まり方。
static KNOWN: [Known; 122] = [
    Known::Fixed(0, &[0]),
    Known::Fixed(1, &[0]),
    Known::Fixed(2, &[0]),
    Known::Fixed(3, &[0]),
    Known::Fixed(3, &[1]),
    Known::Fixed(3, &[2]),
    Known::Fixed(3, &[3]),
    Known::Fixed(5, &[]),
    Known::Fixed(5, &[1]),
    Known::Fixed(5, &[2]),
    Known::Fixed(5, &[3]),
    Known::Fixed(5, &[4]),
    Known::Fixed(5, &[6]),
    Known::Fixed(5, &[7]),
    Known::Fixed(5, &[8]),
    Known::Fixed(5, &[9]),
    Known::Fixed(5, &[10]),
    Known::Fixed(5, &[11]),
    Known::Fixed(5, &[12]),
    Known::Fixed(5, &[13]),
    Known::Fixed(5, &[14]),
    Known::None,
    Known::Fixed(5, &[18]),
    Known::Fixed(5, &[19]),
    Known::Fixed(5, &[20]),
    Known::Fixed(5, &[32]),
    Known::Fixed(5, &[32, 544]),
    Known::Fixed(5, &[32, 545]),
    Known::Fixed(5, &[32, 546]),
    Known::Fixed(5, &[32, 547]),
    Known::Fixed(5, &[32, 548]),
    Known::Fixed(5, &[32, 549]),
    Known::Fixed(5, &[32, 550]),
    Known::Fixed(5, &[32, 551]),
    Known::Fixed(5, &[32, 552]),
    Known::Fixed(5, &[32, 554]),
    Known::Fixed(5, &[32, 555]),
    Known::Fixed(5, &[32, 556]),
    Known::Domain(500),
    Known::Domain(501),
    Known::Domain(502),
    Known::Domain(512),
    Known::Domain(513),
    Known::Domain(514),
    Known::Domain(515),
    Known::Domain(516),
    Known::Domain(517),
    Known::Domain(518),
    Known::Domain(519),
    Known::Domain(520),
    Known::Domain(553),
    Known::Fixed(5, &[64, 10]),
    Known::Fixed(5, &[64, 21]),
    Known::Fixed(5, &[64, 14]),
    Known::Fixed(5, &[15]),
    Known::Fixed(5, &[1000]),
    Known::Fixed(5, &[32, 557]),
    Known::Fixed(5, &[32, 558]),
    Known::Fixed(5, &[32, 559]),
    Known::Fixed(5, &[32, 560]),
    Known::Fixed(5, &[32, 561]),
    Known::Fixed(5, &[32, 562]),
    Known::Fixed(5, &[32, 568]),
    Known::Fixed(5, &[17]),
    Known::Fixed(5, &[32, 569]),
    Known::Fixed(16, &[0]),
    Known::Fixed(16, &[4096]),
    Known::Fixed(16, &[8192]),
    Known::Fixed(16, &[12288]),
    Known::Fixed(16, &[16384]),
    Known::Fixed(5, &[33]),
    Known::Fixed(3, &[4]),
    Known::Domain(571),
    Known::Domain(572),
    Known::Fixed(5, &[22]),
    Known::Domain(521),
    Known::Fixed(5, &[32, 573]),
    Known::Domain(498),
    Known::Fixed(5, &[32, 574]),
    Known::Fixed(16, &[8448]),
    Known::None,
    Known::Fixed(2, &[1]),
    Known::Fixed(5, &[65, 1]),
    Known::None,
    Known::Fixed(15, &[2, 1]),
    Known::Fixed(15, &[3, 1]),
    Known::Fixed(15, &[3, 2]),
    Known::Fixed(15, &[3, 3]),
    Known::Fixed(15, &[3, 4]),
    Known::Fixed(15, &[3, 5]),
    Known::Fixed(15, &[3, 6]),
    Known::Fixed(15, &[3, 7]),
    Known::Fixed(15, &[3, 9]),
    Known::Fixed(15, &[3, 8]),
    Known::Fixed(15, &[3, 10]),
    Known::Fixed(5, &[32, 575]),
    Known::Fixed(5, &[32, 576]),
    Known::Fixed(5, &[32, 577]),
    Known::Fixed(5, &[84, 0, 0, 0, 0, 0]),
    Known::Fixed(5, &[32, 578]),
    Known::Domain(522),
    Known::Fixed(5, &[32, 579]),
    Known::Fixed(5, &[32, 580]),
    Known::Fixed(18, &[1]),
    Known::Fixed(18, &[2]),
    Known::Fixed(5, &[113]),
    Known::Fixed(5, &[114]),
    Known::Domain(525),
    Known::Fixed(15, &[3, 11]),
    Known::Fixed(15, &[3, 12]),
    Known::Domain(503),
    Known::Fixed(5, &[32, 581]),
    Known::Fixed(5, &[32, 582]),
    Known::Domain(526),
    Known::Domain(527),
    Known::Fixed(18, &[4]),
    Known::Fixed(18, &[5]),
    Known::Fixed(18, &[6]),
    Known::Fixed(18, &[3]),
    Known::Fixed(5, &[32, 583]),
    Known::Fixed(5, &[32, 584]),
    Known::Fixed(5, &[32, 585]),
];

/// ログオンごとの SID (S-1-5-5-X-Y) の種類。作れないが、当てはまるかは答える。
const LOGON_IDS: u32 = 21;
/// S-1-5-5-X-Y の頭と初めの部分。
const LOGON_HEAD: [u8; 12] = [1, 3, 0, 0, 0, 0, 0, 5, 5, 0, 0, 0];
/// S-1-5-21-A-B-C-R (領域か機械の利用者と組) の頭と初めの部分。
const DOMAIN_HEAD: [u8; 12] = [1, 5, 0, 0, 0, 0, 0, 5, 21, 0, 0, 0];

/// 種類 `kind` の SID の決まり方。
///
/// # 契約
/// - 後: 表の値。表の外の種類は `Known::None` @test(sake::guests sidtext::the_default_host_matches_windows)
fn known(kind: u32) -> Known {
    match usize::try_from(kind).ok().and_then(|kind| KNOWN.get(kind)) {
        Some(known) => *known,
        None => Known::None,
    }
}

/// 決まった SID のうち最も長いもの (部分が 6 個) の大きさ。
const LONGEST_FIXED: usize = 32;

/// 権限の最後のバイトが `authority`、部分が `parts` の SID のバイトと、使う長さ。
///
/// # 契約
/// - 拒む: 部分が 6 個を超えれば `None`
/// - 後: 版 1・部分の数・権限・部分の並びと、8 + 4 × 部分の数 @kani(known_sids_match_only_themselves) @test(sake::guests sids::the_default_host_matches_windows)
fn fixed(authority: u8, parts: &[u32]) -> Option<([u8; LONGEST_FIXED], usize)> {
    let len = sid_len(u8::try_from(parts.len()).ok()?);
    let mut bytes = [0u8; LONGEST_FIXED];
    let head = [REVISION, u8::try_from(parts.len()).ok()?, 0, 0, 0, 0, 0, authority];
    bytes.first_chunk_mut::<8>()?.copy_from_slice(&head);
    for (slot, part) in bytes.get_mut(HEAD..len)?.as_chunks_mut::<4>().0.iter_mut().zip(parts) {
        slot.copy_from_slice(&part.to_le_bytes());
    }
    Some((bytes, len))
}

/// 決まり方 `known` と領域の SID `domain` から作った SID のバイト。
///
/// # 契約
/// - 拒む: 作れない種類、領域の要る種類に領域が無いとき、領域の部分が既に 15 個あるときは `None`
/// - 後: 決まった SID か、領域の SID の部分の数を 1 増やして後に部分を足したもの @kani(known_sids_match_only_themselves) @kani(domain_sids_append_one_part) @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests sidtext::the_default_host_matches_windows)
fn made(known: Known, domain: Option<&[u8]>) -> Option<Vec<u8>> {
    match known {
        Known::Fixed(authority, parts) => {
            let (bytes, len) = fixed(authority, parts)?;
            Some(bytes.get(..len)?.to_vec())
        }
        Known::Domain(part) => {
            let mut bytes = domain?.to_vec();
            let count = bytes.get_mut(1)?;
            if *count >= MOST_SUB_AUTHORITIES {
                return None;
            }
            *count = count.saturating_add(1);
            bytes.extend_from_slice(&part.to_le_bytes());
            Some(bytes)
        }
        Known::None => None,
    }
}

/// SID のバイト `sid` が、決まり方が `known` の種類 `kind` に当てはまるか。
///
/// # 契約
/// - 後: 決まった SID は同じバイト、領域の種類は S-1-5-21 の後に部分が三つと決まった部分の一つ、ログオンの種類は S-1-5-5 の後に部分が二つ。他の種類は偽 @kani(known_sid_shapes) @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests sidtext::the_default_host_matches_windows)
fn matches(known: Known, kind: u32, sid: &[u8]) -> bool {
    match known {
        Known::Fixed(authority, parts) => fixed(authority, parts).is_some_and(|(bytes, len)| bytes.get(..len) == Some(sid)),
        Known::Domain(part) => sid.len() == 28 && sid.starts_with(&DOMAIN_HEAD) && sid.ends_with(&part.to_le_bytes()),
        Known::None => kind == LOGON_IDS && sid.len() == 20 && sid.starts_with(&LOGON_HEAD),
    }
}

/// `CreateWellKnownSid(種類, 領域の SID, SID, 大きさ)`。
///
/// # 契約
/// - 拒む: 大きさの足りる NULL の入れ物。触れられない大きさと入れ物は `Fault`
/// - 後: 領域が NULL でなく、読めないか正しくないか、その種類の SID が作れなければ何も書かずに ERROR_INVALID_PARAMETER。大きさが足りなければ
///   要る大きさだけを書いて ERROR_INSUFFICIENT_BUFFER (どちらも FALSE)。足りれば SID と大きさを書いて TRUE で、最後のエラーは変えない
///   @test(a_made_sid_is_of_its_kind) @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests sidtext::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn create_well_known_sid(mut guest: Guest<'_>, (kind, domain, sid, size): (SidKind, Psid, Psid, Va)) -> Result<Answer, Halt> {
    let [room] = guest.words(size)?;
    let base = if domain.0 == 0 {
        None
    } else {
        let Some(base) = read_valid(&mut guest, domain)? else { return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)) };
        Some(base)
    };
    let Some(bytes) = made(known(kind.0), base.as_deref()) else { return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)) };
    let need = u32::try_from(bytes.len()).map_err(|_| Halt::Refused(Advapi32Case::UnwritableReceiver.into()))?;
    if room >= need && sid.0 == 0 {
        return Err(Halt::Refused(Advapi32Case::UnwritableReceiver.into()));
    }
    guest.write_words(size, &[need])?;
    if room < need {
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
    }
    place(&mut guest, sid, &bytes)?;
    Ok(Answer::new(1))
}

/// `IsWellKnownSid(SID, 種類)`。
///
/// # 契約
/// - 後: 正しくない SID (NULL も読めないものも) は FALSE で最後のエラーを変えない。正しければその種類に当てはまるかを返して、最後のエラーを
///   0 にする @test(a_made_sid_is_of_its_kind) @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests sidtext::the_default_host_matches_windows)
///
/// # Errors
///
/// 触れられないことの外の止まり方。
pub fn is_well_known_sid(mut guest: Guest<'_>, (sid, kind): (Psid, SidKind)) -> Result<Answer, Halt> {
    Ok(match read_valid(&mut guest, sid)? {
        Some(bytes) => Answer::fail(WinError::SUCCESS, u32::from(matches(known(kind.0), kind.0, &bytes))),
        None => Answer::new(0),
    })
}
