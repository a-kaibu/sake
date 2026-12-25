/*
 * 背景の色のある画像の並びへ、上の 8 ビットのあるアイコンを足す関数 (ImageList_ReplaceIcon) と、その後の ImageList_Add・
 * ImageList_SetBkColor を問うゲスト。
 *
 * - `mixed.<印>`: 上の 8 ビットが混ざるアイコンを、背景の色のある並びへ足し、置き換え、背景の色を変えて戻す。
 * - `first.<印>`: 画像の無い並びへ、初めにアイコンを足してからビットマップを足すときの最後のエラー。
 */
#include "imagelist.h"

typedef struct {
    BOOL icon;
    DWORD x;
    DWORD y;
    HBITMAP mask;
    HBITMAP color;
} ICONINFO;

IMPORT int WINAPI ImageList_ReplaceIcon(HANDLE list, int index, HICON icon);
IMPORT HICON WINAPI CreateIconIndirect(ICONINFO *info);
IMPORT BOOL WINAPI DestroyIcon(HICON icon);

static HICON icon_of(HBITMAP color) {
    ICONINFO info;
    HICON made;
    info.icon = TRUE;
    info.x = info.y = 0;
    info.mask = checker(CX, CY);
    info.color = color;
    made = CreateIconIndirect(&info);
    DeleteObject(info.mask);
    DeleteObject(info.color);
    return made;
}

/* 一つの画素だけが上の 8 ビットを持つ色の面。 */
static HBITMAP lone(DWORD pixel) {
    DWORD *bits;
    HBITMAP bitmap = section(CX, CY, &bits);
    int i;
    for (i = 0; i < CX * CY; i++) {
        bits[i] = 0x00305070u + (DWORD)i * 0x00070B0Du;
    }
    bits[5] = pixel;
    GdiFlush();
    return bitmap;
}

static void whole(HANDLE list) {
    IMAGEINFO info;
    if (ImageList_GetImageInfo(list, 0, &info)) {
        show_strip("  image", info.image, TRUE);
        show_strip("  mask", info.mask, TRUE);
    }
}

static void replace(const char *name, HANDLE list, int index, HICON icon) {
    put(name);
    value("index", (DWORD)index);
    SetLastError(MARK);
    answer("", (DWORD)ImageList_ReplaceIcon(list, index, icon));
}

static void back(HANDLE list, COLORREF color) {
    put(" back");
    value("color", color);
    SetLastError(MARK);
    answer("", ImageList_SetBkColor(list, color));
    whole(list);
}

static void add(HANDLE list) {
    HBITMAP image = colors(CX, CY, 0, 1);
    SetLastError(MARK);
    answer(" bitmap", (DWORD)ImageList_Add(list, image, NULL));
    DeleteObject(image);
}

void entry(void) {
    static const UINT FLAGS[] = {0x21u, 0x20u, 0xFFu, 0xFEu, 0x19u, 0x11u};
    HICON mixed;
    HICON faint;
    HICON ghost;
    HANDLE list;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("iconback: start\r\n");
    mixed = icon_of(colors(CX, CY, 6, 2));
    faint = icon_of(lone(0x01000000u));
    ghost = icon_of(lone(0x80402010u));
    for (i = 0; i < sizeof(FLAGS) / sizeof(FLAGS[0]); i++) {
        put("mixed");
        value("flags", FLAGS[i]);
        newline();
        list = made(FLAGS[i], CX, 1);
        ImageList_SetBkColor(list, 0x0060A0C0u);
        replace(" mixed", list, -1, mixed);
        replace(" faint", list, 0, faint);
        replace(" ghost", list, 1, ghost);
        whole(list);
        back(list, 0x00102030u);
        back(list, CLR_NONE);
        replace(" faint", list, 0, faint);
        replace(" mixed", list, 2, mixed);
        whole(list);
        ImageList_Destroy(list);
        put("first");
        value("flags", FLAGS[i]);
        newline();
        list = ImageList_Create(CX, CY, FLAGS[i], 1, 1);
        replace(" icon", list, -1, mixed);
        add(list);
        add(list);
        replace(" icon", list, -1, mixed);
        ImageList_Remove(list, -1);
        replace(" icon", list, -1, mixed);
        add(list);
        add(list);
        ImageList_Destroy(list);
    }
    put("iconback: end\r\n");
    ExitProcess(42);
}
