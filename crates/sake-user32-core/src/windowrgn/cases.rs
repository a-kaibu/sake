//! SetWindowRgn と GetWindowRgn が止める、扱わない使い方。

sake_core::cases! {
    /// 領域の関数の、扱わない使い方。
    RegionCase {
        RegionEmptiedPart = "全体でない領域のウィンドウを、空の領域にして描き直す SetWindowRgn",
        RegionEmptyChild = "子のウィンドウを空の領域にする SetWindowRgn",
        RegionNotARegion = "領域でないハンドルに写す GetWindowRgn",
        RegionOnChild = "隠れた子、親が子を切り抜かない子、見える兄弟か子のある子の SetWindowRgn",
        RegionOnSystemWindow = "ゲストのクラスでないウィンドウの SetWindowRgn",
        RegionWithChildren = "見える子のある最上位のウィンドウを描き直す SetWindowRgn",
        RegionWithFrame = "クライアントの外のあるウィンドウの SetWindowRgn",
    }
}
