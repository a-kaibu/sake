//! ゲストが、絵の全体を一画素ずつの呼び出しで読まない検査。
//!
//! 試験は一つのゲストを 8 通りのホストで解く。絵の全体を `GdipBitmapGetPixel` で読むと呼び出しが何十万回にもなり、
//! 試験が時間を超えた (gdipmodey は main の全件の CI で 90 秒を超えた)。

use crate::{Repo, Report};

/// 通し番号を幅で割って座標にする `GdipBitmapGetPixel` (絵の全体を順に読む形) を書かない。
pub(crate) fn guest_pixel_scans(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("guest/", ".c") {
        for (line, content) in crate::numbered(text) {
            let scan = content.split("GdipBitmapGetPixel(").skip(1).any(|call| call.split(';').next().is_some_and(|args| args.contains(" % ") && args.contains(" / ")));
            if scan {
                report.add(path, line, "絵の全体は一画素ずつ読まず、gdipbmp.h の read_pixels か hash_pixels で一度に借りて読む");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::found;

    #[test]
    fn a_whole_picture_scan_is_found() {
        let guest = "static void f(void) {\n    for (x = 0; x < 256; x++) { GdipBitmapGetPixel(image, x % 16, x / 16, &color); }\n    GdipBitmapGetPixel(image, 3, 4, &color);\n    hash = hash_pixels(image, 16, 16, 0, &count);\n}\n";
        assert_eq!(found("guest-pixel-scans", &[("guest/a.c", guest)]), ["guest/a.c:2"]);
    }
}
