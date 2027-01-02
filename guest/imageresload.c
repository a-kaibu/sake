/*
 * comctl32 の ImageList_LoadImageA と ImageList_LoadImageW を問うゲスト。資源のビットマップから作った並びの大きさと数、帯の形と
 * 画素、最後のエラーを書く。
 */
#include "imagelist.h"

IMPORT HANDLE WINAPI ImageList_LoadImageA(HINSTANCE instance, LPCSTR name, int cx, int grow, COLORREF mask, UINT type, UINT flags);
IMPORT HANDLE WINAPI ImageList_LoadImageW(HINSTANCE instance, const unsigned short *name, int cx, int grow, COLORREF mask, UINT type, UINT flags);

static void loaded(const char *api, HANDLE list) {
    IMAGEINFO info;
    int cx = 0;
    int cy = 0;
    answer(api, list != NULL);
    if (list == NULL) {
        return;
    }
    ImageList_GetIconSize(list, &cx, &cy);
    value("cx", (DWORD)cx);
    value("cy", (DWORD)cy);
    value("count", (DWORD)ImageList_GetImageCount(list));
    value("back", ImageList_GetBkColor(list));
    newline();
    if (ImageList_GetImageInfo(list, 0, &info)) {
        show_strip("  image", info.image, TRUE);
        show_strip("  mask", info.mask, TRUE);
    }
    SetLastError(MARK);
    answer(" destroy", (DWORD)ImageList_Destroy(list));
}

static void load(WORD id, int cx, COLORREF mask, UINT flags) {
    HINSTANCE self = GetModuleHandleA(NULL);
    put("load");
    value("id", id);
    value("cx", (DWORD)cx);
    value("mask", mask);
    value("flags", flags);
    newline();
    SetLastError(MARK);
    loaded(" w", ImageList_LoadImageW(self, (const unsigned short *)(DWORD)id, cx, 2, mask, 0, flags));
}

void entry(void) {
    static const WORD IDS[7] = {1, 2, 3, 5, 7, 8, 10};
    HINSTANCE self = GetModuleHandleA(NULL);
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("imageresload: start\r\n");
    for (i = 0; i < 7; i++) {
        load(IDS[i], 0, CLR_NONE, 0);
        load(IDS[i], 4, CLR_DEFAULT, 0);
    }
    load(7, 4, CLR_NONE, 0);
    load(7, 4, CLR_NONE, 0x2000u);
    load(8, 4, CLR_NONE, 0x2000u);
    load(2, 4, CLR_NONE, 0x2000u);
    load(7, 4, 0x00000000u, 0);
    load(7, 4, 0x00FFFFFFu, 0x2000u);
    load(7, 13, CLR_DEFAULT, 0x2000u);
    load(7, 20, CLR_NONE, 0);
    load(99, 4, CLR_NONE, 0);
    SetLastError(MARK);
    loaded(" a", ImageList_LoadImageA(self, (LPCSTR)(DWORD)7, 4, 2, CLR_DEFAULT, 0, 0));
    SetLastError(MARK);
    loaded(" null_name", ImageList_LoadImageW(self, NULL, 4, 2, CLR_NONE, 0, 0));
    put("imageresload: end\r\n");
    ExitProcess(42);
}
