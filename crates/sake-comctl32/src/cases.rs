//! comctl32 の関数が止める、扱わない使い方。

sake::cases! {
    /// comctl32 の、扱わない使い方。
    Comctl32Case {
        FlatOtherProperty = "版 5.82 の FlatSB_SetScrollProp の、様式 (WSB_PROP_VSTYLE・WSB_PROP_HSTYLE) と背景の色 (WSB_PROP_VBKGCOLOR・WSB_PROP_HBKGCOLOR) の他の番号",
        FlatPositionBar = "FlatSB_GetScrollPos の SB_HORZ・SB_VERT の他",
        FlatScrollStyles = "版 5.82 のスクロールバーの様式のあるウィンドウの InitializeFlatSB",
        FlatAdjustedRelease = "性質か範囲を置いた後の版 5.82 の UninitializeFlatSB",
        FlatMessage = "版 5.82 の平らなスクロールバーのウィンドウへ送る、測っていないメッセージ (wParam 0 の WM_NCCALCSIZE など)",
        SheetShape = "PSH_USECALLBACK だけの旗で持ち主の無い、CreatePropertySheetPage のハンドルのページを並べた PROPSHEETHEADERA の他",
        SheetChangedItems = "PSCB_PRECREATE で部品を書き換えた枠のひな形",
        SheetPages = "一ページでないシートと、0 から始めないシート",
        MixedPages = "PropertySheet の A と W の違うページ",
        SheetPageShape = "PSP_DLGINDIRECT・PSP_USETITLE・PSP_USECALLBACK だけの旗の、測った様式のひな形のページの他",
        SheetRefusedPage = "PSPCB_CREATE が 0 を返すか、作れないページのダイアログ",
        SheetNotify = "PSN_SETACTIVE の後の知らせと、モーダルの輪",
        SheetMessage = "PSBTN_OK の他のシートへのメッセージと、開いていないシート",
        HeadingOutsidePage = "大きさに入らない見出しの旗のある PROPSHEETPAGE (実機は範囲の外を読む)",
        NullStream = "NULL の IStream からの ImageList_Read",
        NullSizeOut = "ImageList_GetIconSize の NULL の出力先",
        OutOfHeap = "プロセスのヒープから取れないページの写し",
        OtherListHead = "0x10FF・0x21・0x20 の他の印か、大きさか持てる数が 0 の画像の並びの見出し",
        StripShape = "見出しと違う大きさか、測っていないビット数と色の数の、画像の並びの帯",
        UnknownPage = "CreatePropertySheetPage の作ったページでないハンドル",
        UnreadablePage = "読めない PROPSHEETPAGE の欄か文字列",
        UnknownList = "NULL の並びの ImageList_GetImageInfo と、並びでないハンドル",
        IconArtwork = "Windows の絵のアイコンの ImageList_ReplaceIcon",
        AlphaIconOnPalette = "16 色の並びへの、上の 8 ビットのあるアイコンの ImageList_ReplaceIcon (Windows はディザをかける)",
        ListFlags = "ImageList_Create の下の 8 ビットの他の ILC_* の印",
        FlatList = "幅か高さが 0 以下の画像の並びへ足すか描くとき",
        ReadListGrowth = "ImageList_Read で作った画像の並びへ足すとき",
        MaskColor = "ImageList_AddMasked の、上の 8 ビットのある CLR_DEFAULT と CLR_NONE の他の色",
        MaskSourceDepth = "24 と 32 ビットの他のビットマップの ImageList_AddMasked",
        RepeatedLaterClasses = "ICC_* のビット 8 から 13 の二度目の登録",
    }
}
