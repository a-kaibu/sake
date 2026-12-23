/*
 * comctl32 の画像の並びを前の色なし (CLR_NONE) で混ぜて描くときの、マスクの扱いを問うゲスト。
 *
 * - `veil.<印>`: 全て描くマスク、縦に分かれるマスク、横に分かれるマスクの三枚の画像を、混ぜ方ごとに一度描いた後の、
 *   描いた画面と、画像とマスクの帯。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "imagelist.h"

/* 三枚の画像のマスク: 全て描く、左の半分だけ描く、上の一行だけ描く。 */
static HBITMAP halves(void) {
    static BYTE bits[2 * CY];
    int y;
    for (y = 0; y < CY; y++) {
        bits[y * 2] = 0x03;
        bits[y * 2 + 1] = y == 0 ? 0x00 : 0xF0;
    }
    return CreateBitmap(CX * 3, CY, 1, 1, bits);
}

static HANDLE veiled(UINT flags, int count) {
    HANDLE list = ImageList_Create(CX, CY, flags, 3, 2);
    HBITMAP image = colors(CX * 3, CY, 0, 0);
    HBITMAP mask = halves();
    ImageList_Add(list, image, mask);
    DeleteObject(image);
    DeleteObject(mask);
    while (count < 3) {
        ImageList_Remove(list, 2);
        count++;
    }
    return list;
}

static void veils(UINT flags) {
    typedef struct {
        int count;
        int index;
        int cx;
        int cy;
        COLORREF back;
        COLORREF fore;
        UINT style;
    } Ask;
    static const Ask ASKS[] = {
        {3, 0, 0, 0, CLR_NONE, CLR_NONE, ILD_BLEND50},
        {3, 1, 0, 0, CLR_NONE, CLR_NONE, ILD_BLEND50},
        {3, 2, 0, 0, CLR_NONE, CLR_NONE, ILD_BLEND50},
        {3, 0, 0, 0, CLR_NONE, CLR_NONE, ILD_BLEND25},
        {3, 1, 0, 0, CLR_NONE, CLR_NONE, ILD_BLEND25},
        {3, 2, 0, 0, CLR_NONE, CLR_NONE, ILD_BLEND25},
        {3, 1, 0, 0, CLR_NONE, CLR_NONE, ILD_BLEND25 | ILD_BLEND50},
        {3, 1, 0, 0, 0x0000FF00u, CLR_NONE, ILD_BLEND50},
        {3, 1, 0, 0, CLR_NONE, CLR_NONE, ILD_BLEND50 | 1u},
        {3, 0, 0, 0, CLR_NONE, CLR_NONE, ILD_BLEND50 | 0x10u},
        {3, 1, 0, 0, CLR_NONE, CLR_NONE, ILD_BLEND25 | 0x10u},
        {3, 1, 0, 0, 0x0000FF00u, CLR_NONE, ILD_BLEND50 | 0x10u},
        {3, 1, 0, 0, CLR_NONE, CLR_NONE, ILD_BLEND50 | 0x20u},
        {3, 1, 0, 0, CLR_NONE, CLR_NONE, ILD_BLEND50 | 0x30u},
        {3, 1, 0, 0, CLR_NONE, 0x000000FFu, ILD_BLEND50},
        {3, 1, 0, 0, CLR_NONE, 0x000000FFu, ILD_BLEND50 | 0x10u},
        {3, 1, 0, 0, 0x0000FF00u, 0x000000FFu, ILD_BLEND25},
        {3, 2, 6, 5, CLR_NONE, CLR_NONE, ILD_BLEND50},
        {2, 0, 7, 3, CLR_NONE, CLR_NONE, ILD_BLEND50},
        {2, 1, 8, 5, CLR_NONE, CLR_NONE, ILD_BLEND50},
        {2, 1, 8, 5, CLR_NONE, CLR_NONE, ILD_BLEND50 | 0x10u},
        {2, 1, 2, 2, CLR_NONE, CLR_NONE, ILD_BLEND50},
        {2, 1, 7, 3, CLR_NONE, 0x000000FFu, ILD_BLEND50},
        {2, 1, 7, 5, 0x0000FF00u, 0x000000FFu, ILD_BLEND25},
    };
    DWORD i;
    put("veil");
    value("flags", flags);
    newline();
    for (i = 0; i < sizeof(ASKS) / sizeof(ASKS[0]); i++) {
        const Ask *ask = &ASKS[i];
        IMAGEINFO info;
        HANDLE list = veiled(flags, ask->count);
        draw(list, ask->index, 2, 1, ask->cx, ask->cy, ask->back, ask->fore, ask->style, 0x00C0E0F0u);
        if (ImageList_GetImageInfo(list, 0, &info)) {
            show_strip("  image", info.image, TRUE);
            show_strip("  mask", info.mask, TRUE);
        }
        /* 画面の外にはみ出すところと、描く先の移り。 */
        draw(list, 0, -1, 1, 0, 0, CLR_NONE, CLR_NONE, ILD_BLEND50, 0x00E8D8F8u);
        ImageList_Destroy(list);
    }
}

void entry(void) {
    static const UINT FLAGS[] = {0x05, 0x11, 0x19, 0x21, 0xFF};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_screen();
    put("imageveil: start\r\n");
    for (i = 0; i < sizeof(FLAGS) / sizeof(FLAGS[0]); i++) {
        veils(FLAGS[i]);
    }
    put("imageveil: end\r\n");
    ExitProcess(42);
}
