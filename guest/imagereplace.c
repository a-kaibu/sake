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

static HBITMAP inverted(int width, int height) {
    static BYTE bits[2 * 64];
    int x;
    int y;
    int row = (width + 15) / 16 * 2;
    for (y = 0; y < height; y++) {
        for (x = 0; x < width; x++) {
            if (x < width / 2) {
                bits[y * row + x / 8] |= (BYTE)(0x80 >> x % 8);
            }
        }
    }
    return CreateBitmap(width, height, 1, 1, bits);
}

static void strips_of(HANDLE list) {
    IMAGEINFO info;
    GdiFlush();
    if (ImageList_GetImageInfo(list, 0, &info)) {
        show_strip("  image", info.image, TRUE);
        show_strip("  mask", info.mask, TRUE);
    }
}

/* 別のマスクで置き換えた所を、マスク無しで置き換える。 */
static void kept(UINT flags, int cx) {
    HANDLE list = made(flags, CX, 0);
    HBITMAP image = colors(cx, CY, 7, 0);
    HBITMAP mask = inverted(CX, CY);
    put("kept");
    value("flags", flags);
    value("width", (DWORD)cx);
    newline();
    SetLastError(MARK);
    answer(" first", (DWORD)ImageList_Replace(list, 1, image, mask));
    strips_of(list);
    SetLastError(MARK);
    answer(" second", (DWORD)ImageList_Replace(list, 1, image, NULL));
    strips_of(list);
    DeleteObject(image);
    DeleteObject(mask);
    ImageList_Destroy(list);
}

static void nothing(UINT flags) {
    HANDLE list = made(flags, CX, 0);
    HBITMAP mask = inverted(CX, CY);
    put("nothing");
    value("flags", flags);
    newline();
    SetLastError(MARK);
    answer(" no_image", (DWORD)ImageList_Replace(list, 1, NULL, mask));
    strips_of(list);
    DeleteObject(mask);
    ImageList_Destroy(list);
}

static void recolored(UINT flags) {
    HANDLE list = made(flags, CX, 0);
    HBITMAP image = colors(CX, CY, 7, 0);
    HBITMAP mask = inverted(CX, CY);
    put("recolored");
    value("flags", flags);
    newline();
    ImageList_SetBkColor(list, CLR_BACK);
    SetLastError(MARK);
    answer(" replace", (DWORD)ImageList_Replace(list, 1, image, mask));
    strips_of(list);
    DeleteObject(image);
    DeleteObject(mask);
    ImageList_Destroy(list);
}

static void backed(UINT flags) {
    HANDLE list = made(flags, CX, 0);
    put("backed");
    value("flags", flags);
    newline();
    ImageList_SetBkColor(list, CLR_BACK);
    strips_of(list);
    icon_of("backed_get", list, 1, 0);
    ImageList_Destroy(list);
}

void entry(void) {
    static const UINT FLAGS[4] = {0x21u, 0x01u, 0x20u, 0x19u};
    HANDLE list;
    DWORD i;
    int k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("imagereplace: start\r\n");
    list = made(0x01u, CX, 0);
    icon_of("first", list, 0, 0);
    ImageList_Destroy(list);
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
    kept(0x21u, CX);
    kept(0x01u, CX);
    kept(0x21u, CX / 2);
    kept(0x20u, CX);
    nothing(0x21u);
    nothing(0x20u);
    backed(0x21u);
    backed(0x01u);
    recolored(0x21u);
    recolored(0x01u);
    SetLastError(MARK);
    answer("null_icon", ImageList_GetIcon(NULL, 0, 0) != NULL);
    put("imagereplace: end\r\n");
    ExitProcess(42);
}
