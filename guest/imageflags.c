/*
 * comctl32 (5.82) の、ImageList_Create の下の 8 ビットの他の ILC_* の印を問うゲスト。左半分が白、右半分が透ける
 * 16x16 の白黒のアイコンを足し、帯の形と、地が紫の 32 ビットの DIB へ描いた画素を書く。
 */
#include "out.h"
#include "user.h"
#include "gdi.h"

typedef unsigned char BYTE;
typedef struct {
    HBITMAP image;
    HBITMAP mask;
    int unused1;
    int unused2;
    RECT rect;
} IMAGEINFO;
typedef struct { LONG type, width, height, width_bytes; unsigned short planes, bpp; void *bits; } BITMAP_;

IMPORT void *WINAPI ImageList_Create(int width, int height, UINT flags, int initial, int grow);
IMPORT int WINAPI ImageList_ReplaceIcon(void *list, int index, HICON icon);
IMPORT BOOL WINAPI ImageList_Draw(void *list, int index, HDC dc, int x, int y, UINT style);
IMPORT BOOL WINAPI ImageList_GetImageInfo(void *list, int index, IMAGEINFO *info);
IMPORT int WINAPI ImageList_GetImageCount(void *list);
IMPORT BOOL WINAPI ImageList_Destroy(void *list);
IMPORT HICON WINAPI CreateIcon(HINSTANCE instance, int width, int height, BYTE planes, BYTE bits, const BYTE *and_bits, const BYTE *xor_bits);
IMPORT int WINAPI GetObjectA(HANDLE object, int size, void *out);

#define SIDE 16

static DWORD *pixels;
static HDC dc;
static HICON icon;

static void number(const char *label, DWORD value) {
    put(label);
    put_hex(value);
}

static void picture(void *list) {
    HBRUSH back = CreateSolidBrush(0x00FF00FFu);
    RECT all = {0, 0, SIDE, SIDE};
    int x;
    int y;
    FillRect(dc, &all, back);
    DeleteObject(back);
    number(" drawn=", (DWORD)ImageList_Draw(list, 0, dc, 0, 0, 1));
    put("\r\n");
    GdiFlush();
    for (y = 0; y < SIDE; y += 8) {
        for (x = 0; x < SIDE;) {
            DWORD color = pixels[y * SIDE + x] & 0x00FFFFFFu;
            int count = 0;
            while (x + count < SIDE && (pixels[y * SIDE + x + count] & 0x00FFFFFFu) == color) {
                count++;
            }
            put(" ");
            put_hex(color);
            number(":", (DWORD)count);
            x += count;
        }
        put("\r\n");
    }
}

static void shown(DWORD flags) {
    void *list;
    IMAGEINFO info = {0};
    BITMAP_ bitmap = {0};
    number("flags=", flags);
    SetLastError(1234);
    list = ImageList_Create(SIDE, SIDE, flags, 1, 1);
    number(" list=", (DWORD)(list != NULL));
    number(" error=", GetLastError());
    if (list == NULL) {
        put("\r\n");
        return;
    }
    number(" index=", (DWORD)ImageList_ReplaceIcon(list, -1, icon));
    number(" count=", (DWORD)ImageList_GetImageCount(list));
    number(" info=", (DWORD)ImageList_GetImageInfo(list, 0, &info));
    GetObjectA(info.image, sizeof bitmap, &bitmap);
    number(" bpp=", bitmap.bpp);
    number(" mask=", (DWORD)(info.mask != NULL));
    picture(list);
    ImageList_Destroy(list);
}

void entry(void) {
    static const DWORD flags[] = {
        0x21, 0x2021, 0x8021, 0x10021, 0x20021, 0x40021, 0x80021, 0x821, 0x1021, 0x4021, 0x101, 0x201, 0x401, 0x2001, 0x8001,
        0x100021, 0x80000021, 0xA021, 0x2000, 0x800, 0x200021, 0x400021, 0x800021, 0x1000021, 0x2000021, 0x4000021, 0x8000021, 0x10000021, 0x20000021,
        0x40000021, 0x2921,
    };
    static BYTE and_bits[32], xor_bits[32];
    BITMAPINFOHEADER header = {0};
    HBITMAP bitmap;
    LPVOID bits;
    unsigned at;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("imageflags: start\r\n");
    for (i = 0; i < 16; i++) {
        and_bits[i * 2 + 1] = 0xff;
        xor_bits[i * 2] = 0xff;
    }
    icon = CreateIcon(GetModuleHandleA(NULL), 16, 16, 1, 1, and_bits, xor_bits);
    dc = CreateCompatibleDC(NULL);
    header.size = sizeof header;
    header.width = SIDE;
    header.height = -SIDE;
    header.planes = 1;
    header.bit_count = 32;
    bitmap = CreateDIBSection(dc, &header, 0, &bits, NULL, 0);
    pixels = (DWORD *)bits;
    SelectObject(dc, bitmap);
    for (at = 0; at < sizeof flags / sizeof flags[0]; at++) {
        shown(flags[at]);
    }
    put("imageflags: end\r\n");
    ExitProcess(42);
}
