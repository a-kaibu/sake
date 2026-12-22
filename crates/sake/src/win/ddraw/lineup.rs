//! 版ごとの仮想関数の表の並び。古い版の表は新しい版の表の初めの部分と同じで、違えばビルドが止まる。

use super::vtables::{IDIRECT3D, IDIRECT3D2, IDIRECT3D3, IDIRECT3D7, IDIRECT3DTEXTURE, IDIRECT3DTEXTURE2, IDIRECTDRAW, IDIRECTDRAW2, IDIRECTDRAW4, IDIRECTDRAW7, IDIRECTDRAWGAMMACONTROL, IDIRECTDRAWSURFACE1, IDIRECTDRAWSURFACE2, IDIRECTDRAWSURFACE3, IDIRECTDRAWSURFACE4, IDIRECTDRAWSURFACE7};
use crate::win::ole32::com::{Interface, Slot};

const _: () = assert!(continues(&IDIRECTDRAWSURFACE1, &IDIRECTDRAWSURFACE7), "IDirectDrawSurface の表が IDirectDrawSurface7 の表の初めと違う");
const _: () = assert!(continues(&IDIRECTDRAWSURFACE2, &IDIRECTDRAWSURFACE7), "IDirectDrawSurface2 の表が IDirectDrawSurface7 の表の初めと違う");
const _: () = assert!(continues(&IDIRECTDRAWSURFACE3, &IDIRECTDRAWSURFACE7), "IDirectDrawSurface3 の表が IDirectDrawSurface7 の表の初めと違う");
const _: () = assert!(continues(&IDIRECTDRAWSURFACE4, &IDIRECTDRAWSURFACE7), "IDirectDrawSurface4 の表が IDirectDrawSurface7 の表の初めと違う");
const _: () = assert!(continues(&IDIRECTDRAW2, &IDIRECTDRAW7), "IDirectDraw2 の表が IDirectDraw7 の表の初めと違う");
const _: () = assert!(continues(&IDIRECTDRAW4, &IDIRECTDRAW7), "IDirectDraw4 の表が IDirectDraw7 の表の初めと違う");

/// 初めの三つが IUnknown でなければならない、ほかのインターフェイス。
const UNKNOWNS: [&Interface; 9] = [&IDIRECTDRAW, &IDIRECT3D, &IDIRECT3D2, &IDIRECT3D3, &IDIRECT3D7, &IDIRECT3DTEXTURE, &IDIRECT3DTEXTURE2, &IDIRECTDRAWGAMMACONTROL, &IDIRECTDRAWSURFACE7];

const _: () = {
    let mut rest: &[&Interface] = &UNKNOWNS;
    while let Some((first, others)) = rest.split_first() {
        assert!(matches(first, &IDIRECTDRAW7, 3), "表の初めの三つが IUnknown の方法でない");
        rest = others;
    }
};

/// `older` の表の全てが、`newer` の表の初めの部分と同じか。
///
/// # 契約
/// - 後: どの番目の方法も名前 (インターフェイスの名前を除く) と引数の数が同じなら真 @test(only_a_leading_part_lines_up)
///
/// 篩型で絞らない: 表を比べるだけ
#[flux_rs::spec(fn(&Interface, &Interface) -> bool)]
const fn continues(older: &Interface, newer: &Interface) -> bool {
    matches(older, newer, older.slots.len())
}

/// 二つの表の初めの `count` 個が同じか。
///
/// # 契約
/// - 後: どちらの表にも `count` 個の方法があり、同じ番目の名前 (インターフェイスの名前を除く) と引数の数が同じなら真 @test(only_a_leading_part_lines_up)
///
/// 篩型で絞らない: 表を比べるだけ
#[flux_rs::spec(fn(&Interface, &Interface, usize) -> bool)]
const fn matches(left: &Interface, right: &Interface, count: usize) -> bool {
    let (mut lefts, mut rights, mut done) = (left.slots, right.slots, 0_usize);
    while done < count {
        let (Some((one, more)), Some((other, others))) = (lefts.split_first(), rights.split_first()) else { return false };
        let same = match (one, other) {
            (Slot::Api(one), Slot::Api(other)) => one.args == other.args && same_bytes(tail(one.name, left.name), tail(other.name, right.name)),
            (Slot::Missing(one), Slot::Missing(other)) => same_bytes(tail(one, left.name), tail(other, right.name)),
            (Slot::Api(_), Slot::Missing(_)) | (Slot::Missing(_), Slot::Api(_)) => false,
        };
        if !same {
            return false;
        }
        (lefts, rights) = (more, others);
        done = done.saturating_add(1);
    }
    true
}

/// 方法の名前 `name` から、インターフェイスの名前 `interface` を除いた残り。
///
/// # 契約
/// - 拒む: `name` が `interface` より短ければ空
/// - 後: `interface` の長さより後ろのバイト列 @test(only_a_leading_part_lines_up)
///
/// 篩型で絞らない: 名前はどの長さでも (分けるだけ)
#[flux_rs::spec(fn(&str, &str) -> &[u8])]
const fn tail<'a>(name: &'a str, interface: &str) -> &'a [u8] {
    match name.as_bytes().split_at_checked(interface.len()) {
        Some((_, rest)) => rest,
        None => &[],
    }
}

/// 二つのバイト列が同じで、空でないか。
///
/// # 契約
/// - 後: 長さと中身が同じで、空でなければ真 @test(only_a_leading_part_lines_up)
///
/// 篩型で絞らない: 長さはどの値でも (比べるだけ)
#[flux_rs::spec(fn(&[u8], &[u8]) -> bool)]
const fn same_bytes(left: &[u8], right: &[u8]) -> bool {
    if left.is_empty() || left.len() != right.len() {
        return false;
    }
    let (mut lefts, mut rights) = (left, right);
    while let (Some((one, more)), Some((other, others))) = (lefts.split_first(), rights.split_first()) {
        if *one != *other {
            return false;
        }
        (lefts, rights) = (more, others);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 新しい版は古い版の初めの部分ではなく、別の物の表や、足りない表は並ばない。
    #[test]
    fn only_a_leading_part_lines_up() {
        assert!(continues(&IDIRECTDRAWSURFACE3, &IDIRECTDRAWSURFACE4));
        assert!(!continues(&IDIRECTDRAWSURFACE4, &IDIRECTDRAWSURFACE3));
        assert!(!continues(&IDIRECTDRAWSURFACE1, &IDIRECTDRAW7));
        assert!(!continues(&IDIRECTDRAW, &IDIRECTDRAW7));
        assert!(matches(&IDIRECT3D, &IDIRECT3DTEXTURE, 4) && !matches(&IDIRECT3D, &IDIRECT3DTEXTURE, 5));
        assert!(!same_bytes(b"", b"") && !same_bytes(b"ab", b"ac") && same_bytes(b"ab", b"ab"));
        assert_eq!(tail("A::B", "A"), b"::B");
        assert_eq!(tail("A", "Long"), b"");
    }
}
