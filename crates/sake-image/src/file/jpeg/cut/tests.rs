use super::*;

/// 96x96 の 4:4:4。
const BIG: &[u8] = include_bytes!("../consume/data/big.jpg");

#[test]
fn a_cut_file_is_completed_with_gray_blocks() {
    let whole = completed(&BIG[..12664]).unwrap();
    assert!(whole.starts_with(&[0xff, 0xd8]) && whole.ends_with(&[0xff, 0xd9]));
    // 書き直したファイルは足りているので、もう一度は直さない。
    assert_eq!(completed(&whole[..whole.len().saturating_sub(2)]), None);
    assert!(completed(&include_bytes!("../consume/data/restart.jpg")[..9000]).is_some());
    assert!(completed(&include_bytes!("../consume/data/big420.jpg")[..700]).is_some());
}

#[test]
fn files_that_need_no_repair_are_left_alone() {
    assert_eq!(completed(BIG), None);
    assert_eq!(completed(&BIG[..BIG.len().saturating_sub(2)]), None);
    assert_eq!(completed(&BIG[..100]), None);
    assert_eq!(completed(&include_bytes!("../consume/data/bigprog.jpg")[..9000]), None);
    assert_eq!(completed(b"BM"), None);
}
