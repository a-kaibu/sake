/*
 * comctl32 の ImageList_SetImageCount と ImageList_SetOverlayImage を問うゲスト。枚数を増減した後の並びの帯と、
 * 重ねの番号を付けて描いた画面の画素を書く。
 */
#include "imagelist.h"

IMPORT BOOL WINAPI ImageList_SetImageCount(HANDLE list, UINT count);
IMPORT BOOL WINAPI ImageList_SetOverlayImage(HANDLE list, int image, int overlay);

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
    overlays(0x20);
    overlays(0x21);
    SetLastError(MARK);
    answer("null.count", (DWORD)ImageList_SetImageCount(NULL, 2));
    answer("null.overlay", (DWORD)ImageList_SetOverlayImage(NULL, 0, 1));
    put("imagecount: end\r\n");
    ExitProcess(42);
}
