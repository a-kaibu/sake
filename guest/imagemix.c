/*
 * comctl32 の画像の並びを混ぜて描く (ImageList_DrawEx の ILD_BLEND25・ILD_BLEND50) ときの、割合と、混ぜた画像を作る枠に残る画素を問う
 * ゲスト。
 *
 * - `mix.<印>`: 混ぜ方と前の色と背景の色の組。
 * - `spare.<印>`: 新しい並びに一度だけ描いた後の、画像とマスクの帯。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "imagelist.h"

/* 混ぜ方・前の色・背景の色の組と、混ぜた画像の残る所。 */
static void mixes(UINT flags) {
    static const UINT STYLES[] = {ILD_BLEND25, ILD_BLEND50, ILD_BLEND25 | ILD_BLEND50};
    static const COLORREF FORES[] = {CLR_NONE, 0x00654321u, 0x00FFFFFFu};
    HANDLE list = made(flags, CX, 0);
    DWORD i;
    DWORD j;
    put("mix");
    value("flags", flags);
    newline();
    for (i = 0; i < 3u; i++) {
        for (j = 0; j < 3u; j++) {
            draw(list, 1, 2, 1, 0, 0, CLR_NONE, FORES[j], STYLES[i], 0x00C0E0F0u);
            draw(list, 0, 2, 1, 0, 0, 0x00123456u, FORES[j], STYLES[i], 0x00E8D8F8u);
            if (FORES[j] == CLR_NONE) {
                image_of(" mixed", list);
            }
        }
    }
    draw(list, 2, 1, 1, 6, 5, CLR_NONE, CLR_NONE, ILD_BLEND50, 0x00C0E0F0u);
    draw(list, 2, 1, 1, 2, 2, CLR_NONE, CLR_NONE, ILD_BLEND50, 0x00C0E0F0u);
    draw(list, 2, -1, 4, 0, 0, CLR_NONE, CLR_NONE, ILD_BLEND50, 0x00C0E0F0u);
    image_of(" edge", list);
    SetViewportOrgEx(screen, 3, 2, NULL);
    SetWindowOrgEx(screen, 1, 1, NULL);
    draw(list, 2, 1, 1, 0, 0, CLR_NONE, CLR_NONE, ILD_BLEND50, 0x00C0E0F0u);
    SetViewportOrgEx(screen, 0, 0, NULL);
    SetWindowOrgEx(screen, 0, 0, NULL);
    draw(list, 1, 2, 1, 0, 0, CLR_NONE, CLR_NONE, ILD_BLEND50 | 0x10u, 0x00C0E0F0u);
    draw(list, 1, 2, 1, 0, 0, 0x0000FF00u, 0x000000FFu, ILD_BLEND50 | 0x20u, 0x00C0E0F0u);
    ImageList_Destroy(list);
}

/* 新しい並びに一度だけ描いた後の、画像とマスクの帯 (終わりの画像の次の枠に残るもの)。 */
static void spares(UINT flags, int count) {
    typedef struct {
        int cx;
        int cy;
        COLORREF back;
        COLORREF fore;
        UINT style;
    } Ask;
    static const Ask ASKS[] = {
        {0, 0, CLR_NONE, CLR_NONE, 0},
        {0, 0, 0x0000FF00u, CLR_NONE, 0},
        {0, 0, CLR_NONE, 0x000000FFu, ILD_BLEND50},
        {0, 0, 0x0000FF00u, 0x000000FFu, ILD_BLEND50},
        {0, 0, CLR_NONE, CLR_NONE, ILD_BLEND50},
        {0, 0, CLR_NONE, CLR_NONE, ILD_BLEND50 | 0x10u},
        {0, 0, 0x0000FF00u, 0x000000FFu, ILD_BLEND50 | 0x20u},
        {6, 5, CLR_NONE, CLR_NONE, 0},
        {6, 5, CLR_NONE, 0x000000FFu, ILD_BLEND50},
        {6, 5, 0x0000FF00u, 0x000000FFu, ILD_BLEND50},
        {6, 5, CLR_NONE, CLR_NONE, ILD_BLEND50},
        {5, 3, CLR_NONE, 0x000000FFu, ILD_BLEND50},
        {4, 4, CLR_NONE, 0x000000FFu, ILD_BLEND50},
        {5, 3, CLR_NONE, CLR_NONE, ILD_BLEND50},
        {4, 4, CLR_NONE, CLR_NONE, ILD_BLEND50},
    };
    DWORD i;
    put("spare");
    value("flags", flags);
    value("count", (DWORD)count);
    newline();
    for (i = 0; i < sizeof(ASKS) / sizeof(ASKS[0]); i++) {
        const Ask *ask = &ASKS[i];
        IMAGEINFO info;
        HANDLE list = made(flags, CX, 0);
        if (count < 3) {
            ImageList_Remove(list, 2);
            ImageList_Remove(list, 1);
        }
        draw(list, count - 1, 2, 1, ask->cx, ask->cy, ask->back, ask->fore, ask->style, 0x00C0E0F0u);
        /* 二度目は一度目の残りの上に描く。 */
        draw(list, 0, 1, 1, 0, 0, CLR_NONE, CLR_NONE, ILD_BLEND50, 0x00E8D8F8u);
        if (ImageList_GetImageInfo(list, 0, &info)) {
            show_strip("  image", info.image, TRUE);
            show_strip("  mask", info.mask, TRUE);
        }
        ImageList_Destroy(list);
    }
}

void entry(void) {
    static const UINT FLAGS[] = {0x05, 0x04, 0x11, 0x10, 0x19, 0x18, 0x21};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_screen();
    put("imagemix: start\r\n");
    for (i = 0; i < sizeof(FLAGS) / sizeof(FLAGS[0]); i++) {
        mixes(FLAGS[i]);
    }
    for (i = 0; i < sizeof(FLAGS) / sizeof(FLAGS[0]); i++) {
        spares(FLAGS[i], 3);
        spares(FLAGS[i], 1);
    }
    put("imagemix: end\r\n");
    ExitProcess(42);
}
