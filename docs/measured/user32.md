
## 区切りとメニューの項目の印 (guest/menusep.golden)

- 資源の名前の空の項目は灰色で選べない項目 (MF_GRAYED | MF_DISABLED) になり、サブメニューでなければ区切り (MF_SEPARATOR) に
  なる。区切りは資源の番号を持ち (0 でも 11 でも)、GetMenuItemID はその番号、GetMenuStringA は 0 (最後のエラーは変えない)。
  名前の空のサブメニューはサブメニューのまま灰色で選べない。
- GetMenuState は MF_GRAYED (1)・MF_DISABLED (2)・MF_CHECKED (8)・MF_SEPARATOR (0x800) の和に、サブメニューなら
  (項目の数 << 8) | MF_POPUP を足す (印のあるサブメニュー 0x21B も)。
- MF_BYCOMMAND は区切りも番号で見つけ、位置の順にサブメニューの中を先に探す (番号 0 の DeleteMenu は入れ子の区切りを消す)。
- CheckMenuItem は区切りとサブメニューの項目にも印をつけ、前の印 (8 か 0) を返す。MF_GRAYED は見ない。無い項目は -1 (エラーは
  変えない)、メニューでないハンドルは -1 と ERROR_INVALID_MENU_HANDLE。
- EnableMenuItem は灰色と選べないを旗のとおりにし (MF_ENABLED は両方外す)、前の二つの和を返す。MF_CHECKED は見ない。
- AppendMenuA: MF_STRING と MF_GRAYED | MF_CHECKED は名前の項目、MF_SEPARATOR は灰色で選べない区切り (番号を持つ)、MF_POPUP は
  サブメニュー。どれも TRUE で最後のエラーを変えない。メニューでないハンドルは FALSE と ERROR_INVALID_MENU_HANDLE。
