/*
 * comctl32 の画像の並びの、guest/imageops.c が問わない所を問うゲスト。
 *
 * - `state.<印>`: 描く・背景の色を替えるたびに、並びの帯が変わるか (上の 8 ビットが 0xFF の画像)。
 * - `phase`: 幅 3 の画像を混ぜて描く (ILD_BLEND25・ILD_BLEND50) ときの、混ぜる画素の並びの起点。
 * - `target`: 写す先の画素の上の 8 ビットと、原点・clip のある DC。
 * - `depth.<印>`: 4・16・24 ビットの並びへ足した画素。
 * - `later`: 背景の色を決めた後に足した画像、重ねる画像の番号 (ILD_OVERLAYMASK) の付いた形。
 */
#include "imagelist.h"

static void states(UINT flags) {
    HANDLE list;
    put("state.");
    value("flags", flags);
    newline();
    list = made(flags, CX, 1);
    image_of(" new", list);
    draw(list, 1, 2, 1, 0, 0, CLR_NONE, CLR_NONE, 0, 0x00C0E0F0u);
    image_of(" drawn", list);
    draw(list, 1, 2, 1, 0, 0, CLR_NONE, CLR_NONE, 1, 0x00C0E0F0u);
    image_of(" transparent", list);
    draw(list, 1, 2, 1, 0, 0, 0x0000FF00u, CLR_NONE, 0, 0x00C0E0F0u);
    image_of(" coloured", list);
    ImageList_Destroy(list);
    list = made(flags, CX, 1);
    draw(list, 1, 2, 1, 0, 0, CLR_NONE, CLR_NONE, 0x10u, 0x00C0E0F0u);
    image_of(" masked", list);
    draw(list, 1, 2, 1, 0, 0, CLR_NONE, CLR_NONE, 0x20u, 0x00C0E0F0u);
    image_of(" copied", list);
    draw(list, 1, 2, 1, 0, 0, CLR_NONE, 0x000000FFu, ILD_BLEND50, 0x00C0E0F0u);
    image_of(" blended", list);
    ImageList_Destroy(list);
    list = made(flags, CX, 1);
    ImageList_SetBkColor(list, CLR_NONE);
    image_of(" none", list);
    ImageList_SetBkColor(list, CLR_BACK);
    image_of(" back", list);
    ImageList_SetBkColor(list, CLR_BACK);
    image_of(" again", list);
    ImageList_SetBkColor(list, 0);
    image_of(" black", list);
    ImageList_SetBkColor(list, CLR_NONE);
    image_of(" cleared", list);
    ImageList_Destroy(list);
    list = made(flags, CX, 1);
    ImageList_SetBkColor(list, CLR_DEFAULT);
    image_of(" default", list);
    draw(list, 1, 2, 1, 0, 0, CLR_DEFAULT, CLR_NONE, 0, 0x00C0E0F0u);
    ImageList_SetBkColor(list, 0x12345678u);
    image_of(" indexed", list);
    draw(list, 1, 2, 1, 0, 0, CLR_DEFAULT, CLR_NONE, 0, 0x00C0E0F0u);
    ImageList_Destroy(list);
}

static void phases(UINT flags) {
    HANDLE list = made(flags, 3, 0);
    int index;
    put("phase");
    value("flags", flags);
    newline();
    for (index = 0; index < 3; index++) {
        draw(list, index, 2, 1, 0, 0, CLR_NONE, 0x000000FFu, ILD_BLEND25, 0x00C0E0F0u);
        draw(list, index, 3, 1, 0, 0, CLR_NONE, 0x000000FFu, ILD_BLEND50, 0x00C0E0F0u);
        draw(list, index, 3, 2, 2, 2, CLR_NONE, 0x000000FFu, ILD_BLEND50, 0x00C0E0F0u);
    }
    draw(list, 0, -1, -1, 0, 0, CLR_NONE, 0x000000FFu, ILD_BLEND50, 0x00C0E0F0u);
    draw(list, 0, 1, 1, 6, 5, CLR_NONE, 0x000000FFu, ILD_BLEND50, 0x00C0E0F0u);
    draw(list, 0, 1, 1, 6, 5, 0x0000FF00u, 0x000000FFu, ILD_BLEND50, 0x00C0E0F0u);
    draw(list, 0, 1, 1, 6, 5, 0x0000FF00u, CLR_NONE, 0, 0x00C0E0F0u);
    draw(list, 0, 1, 1, 6, 5, 0x0000FF00u, CLR_NONE, 0x10u, 0x00C0E0F0u);
    ImageList_Destroy(list);
}

static void targets(UINT flags, int alpha) {
    static const UINT STYLES[] = {0, 1, 4, 0x10, 0x20};
    HANDLE list = made(flags, CX, alpha);
    DWORD i;
    put("target");
    value("flags", flags);
    value("alpha", (DWORD)alpha);
    newline();
    for (i = 0; i < sizeof(STYLES) / sizeof(STYLES[0]); i++) {
        draw(list, 1, 0, 0, 0, 0, CLR_NONE, 0x000000FFu, STYLES[i], 0x80C0E0F0u);
        draw(list, 1, 0, 0, 0, 0, 0x0000FF00u, 0x000000FFu, STYLES[i], 0x80C0E0F0u);
    }
    SetViewportOrgEx(screen, 3, 2, NULL);
    SetWindowOrgEx(screen, 1, 1, NULL);
    IntersectClipRect(screen, 1, 2, 5, 4);
    draw(list, 1, 2, 1, 0, 0, CLR_NONE, CLR_NONE, 0, 0x00C0E0F0u);
    draw(list, 1, 2, 1, 0, 0, 0x0000FF00u, 0x000000FFu, ILD_BLEND50, 0x00C0E0F0u);
    SelectClipRgn(screen, NULL);
    SetViewportOrgEx(screen, 0, 0, NULL);
    SetWindowOrgEx(screen, 0, 0, NULL);
    ImageList_Destroy(list);
}

static void depths(UINT flags) {
    HANDLE list = made(flags, CX, 0);
    put("depth");
    value("flags", flags);
    newline();
    image_of(" image", list);
    draw(list, 1, 2, 1, 0, 0, CLR_NONE, CLR_NONE, 0, 0x00C0E0F0u);
    draw(list, 1, 2, 1, 0, 0, 0x00123456u, 0x00654321u, ILD_BLEND50, 0x00C0E0F0u);
    draw(list, 1, 2, 1, 0, 0, CLR_NONE, 0x00654321u, ILD_BLEND50, 0x00C0E0F0u);
    draw(list, 2, 2, 1, 0, 0, 0x00FFFFFFu, 0x00654321u, ILD_BLEND25, 0x00C0E0F0u);
    draw(list, 2, 2, 1, 0, 0, CLR_NONE, CLR_NONE, ILD_BLEND50, 0x00C0E0F0u);
    image_of(" blended", list);
    draw(list, 0, 2, 1, 0, 0, 0x00123456u, CLR_NONE, 0, 0x00C0E0F0u);
    draw(list, 0, 2, 1, 0, 0, 0x00FFFFFFu, CLR_NONE, 0, 0x00C0E0F0u);
    ImageList_SetBkColor(list, CLR_BACK);
    image_of(" back", list);
    draw(list, 0, 2, 1, 0, 0, CLR_NONE, CLR_NONE, 0, 0x00C0E0F0u);
    draw(list, 0, 2, 1, 0, 0, CLR_DEFAULT, CLR_NONE, 0, 0x00C0E0F0u);
    ImageList_Destroy(list);
}

static void later(UINT flags) {
    HANDLE list = made(flags, CX, 0);
    HBITMAP image = colors(CX * 2, CY, 5, 1);
    HBITMAP mask = checker(CX * 2, CY);
    put("later");
    value("flags", flags);
    newline();
    ImageList_SetBkColor(list, CLR_BACK);
    ImageList_Add(list, image, mask);
    image_of(" added", list);
    ImageList_Add(list, image, NULL);
    image_of(" plain", list);
    ImageList_SetBkColor(list, CLR_NONE);
    draw(list, 1, 2, 1, 0, 0, CLR_NONE, CLR_NONE, 0x100u, 0x00C0E0F0u);
    draw(list, 1, 2, 1, 0, 0, CLR_NONE, CLR_NONE, 0x200u, 0x00C0E0F0u);
    DeleteObject(image);
    DeleteObject(mask);
    ImageList_Destroy(list);
}

void entry(void) {
    static const UINT DEPTHS[] = {0x01, 0x05, 0x11, 0x19, 0x10};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_screen();
    put("imageextra: start\r\n");
    states(0x21u);
    states(0x20u);
    states(0xFFu);
    phases(0x21u);
    phases(0x20u);
    targets(0x21u, 0);
    targets(0x21u, 1);
    targets(0x20u, 1);
    for (i = 0; i < sizeof(DEPTHS) / sizeof(DEPTHS[0]); i++) {
        depths(DEPTHS[i]);
    }
    later(0x21u);
    later(0x20u);
    put("imageextra: end\r\n");
    ExitProcess(42);
}
