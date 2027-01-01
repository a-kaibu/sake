/*
 * comctl32 (5.82) の、資源のアイコンを画像の並びへ足すのを問うゲスト。組は guest/listresicon.rc。LoadImageA の 16x16 の共有のアイコンを
 * 16x16 の並びへ、LoadIconA のアイコンを 32x32 の並びへ足し、地が紫の 32 ビットの DIB へ ImageList_Draw で描いた全ての画素を書く。
 */
#include "out.h"
#include "user.h"
#include "gdi.h"

IMPORT void WINAPI InitCommonControls(void);
IMPORT void *WINAPI ImageList_Create(int width, int height, UINT flags, int initial, int grow);
IMPORT int WINAPI ImageList_ReplaceIcon(void *list, int index, HICON icon);
IMPORT BOOL WINAPI ImageList_Draw(void *list, int index, HDC dc, int x, int y, UINT style);
IMPORT BOOL WINAPI ImageList_Destroy(void *list);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HANDLE WINAPI LoadImageA(HINSTANCE instance, LPCSTR name, UINT type, int width, int height, UINT flags);

#define SIDE 32

static DWORD *pixels;
static HDC dc;

static void number(const char *label, DWORD value) {
    put(label);
    put_hex(value);
}

static void shown(const char *label, HICON icon, int side) {
    void *list = ImageList_Create(side, side, 0x21, 1, 0);
    int index = ImageList_ReplaceIcon(list, -1, icon);
    HBRUSH back = CreateSolidBrush(0x00FF00FFu);
    RECT all;
    int x;
    int y;
    all.left = 0;
    all.top = 0;
    all.right = SIDE;
    all.bottom = SIDE;
    FillRect(dc, &all, back);
    DeleteObject(back);
    put(label);
    number(" side=", (DWORD)side);
    number(" icon=", (DWORD)(icon != NULL));
    number(" index=", (DWORD)index);
    number(" drawn=", (DWORD)ImageList_Draw(list, 0, dc, 0, 0, 1));
    put("\r\n");
    GdiFlush();
    for (y = 0; y < side; y++) {
        for (x = 0; x < side;) {
            DWORD color = pixels[y * SIDE + x] & 0x00FFFFFFu;
            int count = 0;
            while (x + count < side && (pixels[y * SIDE + x + count] & 0x00FFFFFFu) == color) {
                count++;
            }
            put(" ");
            put_hex(color);
            number(":", (DWORD)count);
            x += count;
        }
        put("\r\n");
    }
    ImageList_Destroy(list);
}

void entry(void) {
    BITMAPINFOHEADER header = {0};
    HINSTANCE module = GetModuleHandleA(NULL);
    HBITMAP bitmap;
    LPVOID bits;
    int group;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listresicon: start\r\n");
    InitCommonControls();
    dc = CreateCompatibleDC(NULL);
    header.size = sizeof header;
    header.width = SIDE;
    header.height = -SIDE;
    header.planes = 1;
    header.bit_count = 32;
    bitmap = CreateDIBSection(dc, &header, 0, &bits, NULL, 0);
    pixels = (DWORD *)bits;
    SelectObject(dc, bitmap);
    for (group = 100; group <= 103; group++) {
        number("group=", (DWORD)group);
        put("\r\n");
        shown("image", (HICON)LoadImageA(module, (LPCSTR)(unsigned long)group, 1, 16, 16, 0x8000), 16);
        shown("icon", LoadIconA(module, (LPCSTR)(unsigned long)group), 32);
    }
    put("listresicon: end\r\n");
    ExitProcess(42);
}
