/*
 * comctl32 の ImageList_Replace と ImageList_GetIcon を問うゲスト。差し替えた後の並びの帯と、取り出したアイコンの
 * GetIconInfo の色とマスクのビットマップの画素を書く。
 */
#include "imagelist.h"

typedef struct {
    BOOL icon;
    DWORD x;
    DWORD y;
    HBITMAP mask;
    HBITMAP color;
} ICONINFO;

IMPORT BOOL WINAPI ImageList_Replace(HANDLE list, int index, HBITMAP image, HBITMAP mask);
IMPORT HANDLE WINAPI ImageList_GetIcon(HANDLE list, int index, UINT flags);
IMPORT BOOL WINAPI GetIconInfo(HANDLE icon, ICONINFO *info);
IMPORT BOOL WINAPI DestroyIcon(HANDLE icon);

static void replaced(const char *name, UINT flags, int index, int cx, int use_mask, int alpha) {
    HANDLE list = made(flags, CX, alpha);
    HBITMAP image = colors(cx, CY, 7, alpha);
    HBITMAP mask = use_mask ? checker(cx, CY) : NULL;
    IMAGEINFO info;
    put(name);
    value("flags", flags);
    value("index", (DWORD)index);
    value("width", (DWORD)cx);
    newline();
    SetLastError(MARK);
    answer(" replace", (DWORD)ImageList_Replace(list, index, image, mask));
    GdiFlush();
    answer(" count", (DWORD)ImageList_GetImageCount(list));
    if (ImageList_GetImageInfo(list, 0, &info)) {
        show_strip("  image", info.image, TRUE);
        show_strip("  mask", info.mask, TRUE);
    }
    DeleteObject(image);
    if (mask != NULL) {
        DeleteObject(mask);
    }
    ImageList_Destroy(list);
}

static void icon_of(const char *name, HANDLE list, int index, UINT style) {
    ICONINFO parts;
    HANDLE icon;
    put(name);
    value("index", (DWORD)index);
    value("style", style);
    newline();
    SetLastError(MARK);
    icon = ImageList_GetIcon(list, index, style);
    answer(" icon", icon != NULL);
    if (icon == NULL) {
        return;
    }
    SetLastError(MARK);
    answer(" info", (DWORD)GetIconInfo(icon, &parts));
    value("kind", (DWORD)parts.icon);
    value("x", parts.x);
    value("y", parts.y);
    newline();
    show_strip("  color", parts.color, TRUE);
    show_strip("  mask", parts.mask, TRUE);
    DeleteObject(parts.color);
    DeleteObject(parts.mask);
    answer(" destroy", (DWORD)DestroyIcon(icon));
}

void entry(void) {
    static const UINT FLAGS[4] = {0x21u, 0x01u, 0x20u, 0x19u};
    HANDLE list;
    DWORD i;
    int k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("imagereplace: start\r\n");
    for (i = 0; i < 4; i++) {
        replaced("replaced", FLAGS[i], 1, CX, (FLAGS[i] & ILC_MASK) != 0, 0);
    }
    replaced("null_mask", 0x21u, 1, CX, 0, 0);
    replaced("wider", 0x21u, 0, CX * 2, 1, 0);
    replaced("past", 0x21u, 3, CX, 1, 0);
    replaced("negative", 0x21u, -1, CX, 1, 0);
    replaced("alpha", 0x20u, 2, CX, 0, 2);
    list = made(0x21u, CX, 0);
    SetLastError(MARK);
    answer("null_list", (DWORD)ImageList_Replace(NULL, 0, NULL, NULL));
    answer("null_image", (DWORD)ImageList_Replace(list, 0, NULL, NULL));
    ImageList_Destroy(list);
    for (i = 0; i < 4; i++) {
        put("list");
        value("flags", FLAGS[i]);
        newline();
        list = made(FLAGS[i], CX, 0);
        for (k = -1; k <= 3; k += 2) {
            icon_of("get", list, k, 0);
        }
        icon_of("get", list, 1, 1);
        ImageList_Destroy(list);
    }
    list = made(0x20u, CX, 2);
    icon_of("alpha", list, 1, 0);
    ImageList_Destroy(list);
    SetLastError(MARK);
    answer("null_icon", ImageList_GetIcon(NULL, 0, 0) != NULL);
    put("imagereplace: end\r\n");
    ExitProcess(42);
}
