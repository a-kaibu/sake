//! uxtheme の関数が止める、扱わない使い方。

sake_core::cases! {
    /// uxtheme の、扱わない使い方。
    UxthemeCase {
        ClosedTheme = "開いていないテーマのハンドル",
        FirstAppThemedAfterOthers = "uxtheme の他の関数の後の、プロセスで最初の IsAppThemed",
        UnmeasuredAppMode = "測っていない値の SetPreferredAppMode・GetIsImmersiveColorUsingHighContrast",
        UnmeasuredThemeClass = "Button と Progress の他のクラスの OpenThemeData",
        UnmeasuredThemePart = "13 × 13 のラジオとチェック、高さ 19 の進み具合の棒の枠・塗り・光の他の DrawThemeBackground",
        UnknownPaintBuffer = "BeginBufferedPaint が返したのでない (か、もう終えた) 描画のバッファのハンドル",
        UnknownPaintTarget = "DC でないハンドルへの描画のバッファ",
        PaintAreaTooLarge = "大きすぎる描画のバッファ",
        UnreadablePaintParams = "読めない RECT・BP_PAINTPARAMS・BLENDFUNCTION",
        UnwritablePaintAnswer = "答えを書けないポインタ",
    }
}
