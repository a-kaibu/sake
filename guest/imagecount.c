/*
 * comctl32 の ImageList_SetImageCount と ImageList_SetOverlayImage を問うゲスト。枚数を増減した後の並びの帯と、
 * 重ねの番号を付けて描いた画面の画素を書く。
 */
#include "imagelist.h"

IMPORT BOOL WINAPI ImageList_SetImageCount(HANDLE list, UINT count);
IMPORT BOOL WINAPI ImageList_SetOverlayImage(HANDLE list, int image, int overlay);
IMPORT BOOL WINAPI ImageList_Replace(HANDLE list, int index, HBITMAP image, HBITMAP mask);

static void strip(HANDLE list) {
    IMAGEINFO info;
    int count = ImageList_GetImageCount(list);
    answer(" count", (DWORD)count);
    if (count > 0 && ImageList_GetImageInfo(list, count - 1, &info)) {
        value("left", (DWORD)info.rect.left);
        value("top", (DWORD)info.rect.top);
        value("right", (DWORD)info.rect.right);
        value("bottom", (DWORD)info.rect.bottom);
        newline();
        show_strip("  image", info.image, TRUE);
        show_strip("  mask", info.mask, TRUE);
    }
}

static void counted(const char *name, UINT flags, UINT count) {
    HANDLE list = made(flags, CX, 0);
    put(name);
    value("flags", flags);
    value("count", count);
    newline();
    SetLastError(MARK);
    answer(" set", (DWORD)ImageList_SetImageCount(list, count));
    GdiFlush();
    strip(list);
    ImageList_Destroy(list);
}

static void again(const char *name, UINT first, UINT second) {
    HANDLE list = made(0x21, CX, 0);
    put(name);
    value("first", first);
    value("second", second);
    newline();
    SetLastError(MARK);
    answer(" set", (DWORD)ImageList_SetImageCount(list, first));
    answer(" again", (DWORD)ImageList_SetImageCount(list, second));
    GdiFlush();
    strip(list);
    ImageList_Destroy(list);
}

/* 数を増やしていったときの帯の高さ。 */
static void capacity(void) {
    static const UINT counts[10] = {5, 6, 7, 8, 9, 10, 12, 13, 2, 17};
    HANDLE list = made(0x20, CX, 0);
    IMAGEINFO info;
    int i;
    put("capacity");
    newline();
    for (i = 0; i < 10; i++) {
        value("count", counts[i]);
        answer(" set", (DWORD)ImageList_SetImageCount(list, counts[i]));
        if (ImageList_GetImageInfo(list, 0, &info)) {
            show_strip("  image", info.image, FALSE);
        }
    }
    for (i = 0; i < 5; i++) {
        HBITMAP image = colors(CX, CY, 1, 0);
        answer(" add", (DWORD)ImageList_Add(list, image, NULL));
        if (ImageList_GetImageInfo(list, 0, &info)) {
            show_strip("  image", info.image, FALSE);
        }
        DeleteObject(image);
    }
    ImageList_Destroy(list);
}

static void overlay(const char *name, HANDLE list, int image, int number) {
    put(name);
    value("image", (DWORD)image);
    value("overlay", (DWORD)number);
    newline();
    SetLastError(MARK);
    answer(" set", (DWORD)ImageList_SetOverlayImage(list, image, number));
}

static void drawn(HANDLE list, int number, UINT style) {
    draw(list, 0, 1, 1, 0, 0, CLR_NONE, CLR_DEFAULT, style | (UINT)number << 8, 0x00808080u);
}

static void overlays(UINT flags) {
    HANDLE list = made(flags, CX, 0);
    put("overlays");
    value("flags", flags);
    newline();
    overlay("first", list, 1, 1);
    overlay("second", list, 2, 4);
    overlay("zero", list, 1, 0);
    overlay("high", list, 1, 15);
    overlay("past", list, 1, 16);
    overlay("bad.image", list, 3, 2);
    overlay("negative.image", list, -1, 2);
    drawn(list, 1, 0);
    drawn(list, 1, 1);
    drawn(list, 4, 1);
    drawn(list, 3, 1);
    drawn(list, 15, 1);
    ImageList_Destroy(list);
}

/* 重ねる画像のマスクが下の画像と違う並び。画像 1 は (1,1) と (2,1) の他が透ける。 */
static void shaped(void) {
    static const BYTE bits[CY * 2] = {0xF0, 0, 0x90, 0, 0xF0, 0};
    static const UINT styles[5] = {0, 1, 4, 0x10, 0x20};
    static const DWORD backs[2] = {CLR_NONE, CLR_BACK};
    HANDLE list = made(0x21, CX, 0);
    HBITMAP image = colors(CX, CY, 5, 0);
    HBITMAP mask = CreateBitmap(CX, CY, 1, 1, bits);
    int i;
    int b;
    put("shaped");
    newline();
    answer(" replace", (DWORD)ImageList_Replace(list, 1, image, mask));
    overlay("shaped.set", list, 1, 2);
    for (b = 0; b < 2; b++) {
        for (i = 0; i < 5; i++) {
            draw(list, 0, 1, 1, 0, 0, backs[b], CLR_DEFAULT, styles[i] | 2u << 8, 0x00808080u);
        }
    }
    draw(list, 0, 1, 1, 2, 0, CLR_NONE, CLR_DEFAULT, 1u | 2u << 8, 0x00808080u);
    draw(list, 0, 6, 1, 0, 0, CLR_NONE, CLR_DEFAULT, 1u | 2u << 8, 0x00808080u);
    answer(" shrink", (DWORD)ImageList_SetImageCount(list, 1));
    draw(list, 0, 1, 1, 0, 0, CLR_NONE, CLR_DEFAULT, 1u | 2u << 8, 0x00808080u);
    answer(" regrow", (DWORD)ImageList_SetImageCount(list, 3));
    draw(list, 0, 1, 1, 0, 0, CLR_NONE, CLR_DEFAULT, 1u | 2u << 8, 0x00808080u);
    answer(" remove", (DWORD)ImageList_Remove(list, 1));
    draw(list, 0, 1, 1, 0, 0, CLR_NONE, CLR_DEFAULT, 1u | 2u << 8, 0x00808080u);
    DeleteObject(image);
    DeleteObject(mask);
    ImageList_Destroy(list);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("imagecount: start\r\n");
    open_screen();
    counted("grow", 0x20, 5);
    counted("grow", 0x21, 5);
    counted("shrink", 0x21, 2);
    counted("same", 0x21, 3);
    counted("empty", 0x21, 0);
    counted("one", 0x20, 1);
    again("shrink.grow", 2, 3);
    again("shrink.more", 1, 5);
    capacity();
    overlays(0x20);
    overlays(0x21);
    shaped();
    SetLastError(MARK);
    answer("null.count", (DWORD)ImageList_SetImageCount(NULL, 2));
    answer("null.overlay", (DWORD)ImageList_SetOverlayImage(NULL, 0, 1));
    put("imagecount: end\r\n");
    ExitProcess(42);
}
