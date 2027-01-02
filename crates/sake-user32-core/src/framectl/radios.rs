//! ラジオボタンの一辺ごとの絵 (一辺 1 から 19。正方形の左上の一画素左上から)。Windows 実機 guest/drawradio.golden と、色を替えた記録。
//!
//! `s` は COLOR_3DSHADOW、`l` は 3DDKSHADOW、`k` は 3DLIGHT、`d` は 3DHILIGHT、`w` は中。`.` は塗らない。

/// 一辺ごとの絵。
pub(super) const RADIOS: [&[&str]; 19] = [
    &["....", "slld", "slkd"],
    &["....", "slld", "slkd"],
    &[".....", ".slld", ".slkd", "..dd."],
    &["......", "ssll..", "slwwkd", "slwwkd", "..kkdd"],
    &[".......", ".ssll..", ".slwwkd", ".slwwkd", "...kkdd", "...ddd."],
    &[".......", "..sss..", ".sslld.", ".slwwkd", ".slwwkd", "..skkdd", "...ddd."],
    &[".........", "..sllls..", ".sllwwld.", ".slwwwwkd", ".slwwwwkd", "..slwwkkd", "...dkkkd.", "....ddd.."],
    &[".........", "...ssss..", "..sllll..", ".sllwwwkd", ".slwwwwkd", ".slwwwwkd", ".slwwwkkd", "...kkkkd.", "...dddd.."],
    &["..........", "....ssss..", "...slllls.", "..sllwwwkd", "..slwwwwkd", "..slwwwwkd", "..slwwwkkd", "...skkkkd.", "....dddd.."],
    &["...........", "....ssss...", "..sslllls..", "..slwwwwwd.", ".slwwwwwwkd", ".slwwwwwwkd", ".slwwwwwwkd", ".slwwwwwwkd", "..swwwwwkd.", "...dkkkkdd.", "....dddd..."],
    &["............", ".....ssss...", "...sslllls..", "...slwwwwld.", "..slwwwwwwkd", "..slwwwwwwkd", "..slwwwwwwkd", "..slwwwwwwkd", "...slwwwwkd.", "....dkkkkdd.", ".....dddd..."],
    &[".............", ".....ssss....", "...ssllllss..", "..sllwwwwlld.", "..slwwwwwwkd.", ".slwwwwwwwwkd", ".slwwwwwwwwkd", ".slwwwwwwwwkd", ".slwwwwwwwwkd", "..slwwwwwwkd.", "..skkwwwwkkd.", "...ddkkkkdd..", ".....dddd...."],
    &["..............", "......ssss....", "....ssllllss..", "...sllwwwwlld.", "...slwwwwwwkd.", "..slwwwwwwwwkd", "..slwwwwwwwwkd", "..slwwwwwwwwkd", "..slwwwwwwwwkd", "...slwwwwwwkd.", "...skkwwwwkkd.", "....ddkkkkdd..", "......dddd...."],
    &["..............", "..............", "......ssss....", "....ssllllss..", "...sllwwwwlld.", "...slwwwwwwkd.", "..slwwwwwwwwkd", "..slwwwwwwwwkd", "..slwwwwwwwwkd", "..slwwwwwwwwkd", "...slwwwwwwkd.", "...slkwwwwkkd.", "....ddkkkkdd..", "......dddd...."],
    &["................", "......sssss.....", ".....ssllllss...", "....sllwwwwlls..", "...slwwwwwwwwkd.", "..sslwwwwwwwwkd.", "..slwwwwwwwwwwkd", "..slwwwwwwwwwwkd", "..slwwwwwwwwwwkd", "..slwwwwwwwwwwkd", "...slwwwwwwwwkdd", "...slwwwwwwwwkd.", "....dkkwwwwkkd..", ".....ddkkkkdd...", ".......ddddd...."],
    &["................", "................", "......ssssss....", ".....ssllllss...", "....sllwwwwlls..", "...slwwwwwwwwkd.", "..sslwwwwwwwwkdd", "..slwwwwwwwwwwkd", "..slwwwwwwwwwwkd", "..slwwwwwwwwwwkd", "..slwwwwwwwwwwkd", "..sslwwwwwwwwkdd", "...slwwwwwwwwkd.", "....skkwwwwkkd..", ".....ddkkkkdd...", "......dddddd...."],
    &[".................", ".................", ".......ssssss....", "......sslllllss..", ".....sllwwwwllsd.", "....slwwwwwwwwkd.", "...sslwwwwwwwwkkd", "...slwwwwwwwwwwkd", "...slwwwwwwwwwwkd", "...slwwwwwwwwwwkd", "...slwwwwwwwwwwkd", "...sllwwwwwwwwkdd", "....slwwwwwwwwkd.", "....sskkwwwwkkd..", ".....ddkkkkkdd...", ".......dddddd...."],
    &["..................", "..................", ".......ssssss.....", ".....ssllllllss...", "....ssllwwwwlls...", "...sslwwwwwwwwldd.", "...slwwwwwwwwwwkd.", "..sllwwwwwwwwwwkkd", "..slwwwwwwwwwwwwkd", "..slwwwwwwwwwwwwkd", "..slwwwwwwwwwwwwkd", "..slwwwwwwwwwwwwkd", "..sslwwwwwwwwwwkkd", "...slwwwwwwwwwwkd.", "...sskwwwwwwwwkdd.", ".....dkkwwwwkkdd..", ".....ddkkkkkkdd...", ".......dddddd....."],
    &["...................", "...................", "........ssssss.....", "......ssllllllss...", ".....ssllwwwwllss..", "....sslwwwwwwwwldd.", "....slwwwwwwwwwwkd.", "...sllwwwwwwwwwwkkd", "...slwwwwwwwwwwwwkd", "...slwwwwwwwwwwwwkd", "...slwwwwwwwwwwwwkd", "...slwwwwwwwwwwwwkd", "...sllwwwwwwwwwwkkd", "....slwwwwwwwwwwkd.", "....sslwwwwwwwwkdd.", ".....sdkkwwwwkkdd..", "......ddkkkkkkdd...", "........dddddd....."],
];

/// 一辺ごとの印の画素の横の列: 行、左端、幅。
pub(super) const DOTS: [&[[i32; 3]]; 19] = [
    &[[1, 2, 1], [2, 2, 1]],
    &[[1, 2, 1], [2, 2, 1]],
    &[[1, 2, 2], [2, 2, 2]],
    &[[2, 2, 2], [3, 2, 2]],
    &[[2, 3, 2], [3, 3, 2]],
    &[[3, 3, 2], [4, 3, 2]],
    &[[3, 4, 2], [4, 4, 2]],
    &[[3, 4, 2], [4, 3, 4], [5, 3, 4], [6, 4, 2]],
    &[[3, 5, 2], [4, 4, 4], [5, 4, 4], [6, 5, 2]],
    &[[4, 5, 2], [5, 4, 4], [6, 4, 4], [7, 5, 2]],
    &[[4, 6, 2], [5, 5, 4], [6, 5, 4], [7, 6, 2]],
    &[[5, 6, 2], [6, 5, 4], [7, 5, 4], [8, 6, 2]],
    &[[5, 7, 2], [6, 6, 4], [7, 6, 4], [8, 7, 2]],
    &[[5, 6, 4], [6, 5, 6], [7, 5, 6], [8, 5, 6], [9, 5, 6], [10, 6, 4]],
    &[[5, 7, 4], [6, 6, 6], [7, 6, 6], [8, 6, 6], [9, 6, 6], [10, 7, 4]],
    &[[6, 7, 4], [7, 6, 6], [8, 6, 6], [9, 6, 6], [10, 6, 6], [11, 7, 4]],
    &[[6, 8, 4], [7, 7, 6], [8, 7, 6], [9, 7, 6], [10, 7, 6], [11, 8, 4]],
    &[[7, 8, 4], [8, 7, 6], [9, 7, 6], [10, 7, 6], [11, 7, 6], [12, 8, 4]],
    &[[6, 9, 4], [7, 8, 6], [8, 7, 8], [9, 7, 8], [10, 7, 8], [11, 7, 8], [12, 8, 6], [13, 9, 4]],
];
