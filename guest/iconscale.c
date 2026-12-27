/*
 * アイコンを指定の大きさで読むゲスト (comctl32 6 の LoadIconWithScaleDown、序数 381)。Notepad++ がタブと木の小さいアイコンを 11x11 で読む。
 *
 * 組の中身は guest/iconscale.rc。組と大きさごとに、答え、最後のエラー、ICONINFO の欄、色の面 (32 ビット、上の行から) と
 * AND の面 (1 ビット) の全ての画素を書く。失敗の引数 (無い名前、0 の大きさ、NULL の受け取り先) の答えも書く。
 * ハンドルの数値は書かない。
 */
#include "out.h"
#include "gdi.h"

typedef struct {
    BOOL icon;
    DWORD x;
    DWORD y;
    HGDIOBJ mask;
    HGDIOBJ color;
} ICONINFO;

IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef LONG (WINAPI *ScaleDown)(HINSTANCE module, const WORD *name, int cx, int cy, HANDLE *icon);

IMPORT BOOL WINAPI GetIconInfo(HANDLE icon, ICONINFO *info);
IMPORT BOOL WINAPI DestroyIcon(HANDLE icon);
IMPORT int WINAPI GetDIBits(HDC dc, HGDIOBJ bitmap, UINT start, UINT lines, void *bits, void *info, UINT usage);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);

#define MARK 1234u

static unsigned char pixels[64 * 64 * 4];
static HDC dc;
static ScaleDown scale;

static void field(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

/* ビットマップ `bitmap` の寸法と、`bits` ビットで上の行から読んだ全ての画素。 */
static void plane(const char *name, HGDIOBJ bitmap, WORD bits) {
    BITMAP shape;
    BITMAPINFO256 info;
    DWORD stride;
    DWORD i;
    int row;
    int lines;
    put(name);
    if (bitmap == NULL) {
        put(" none\r\n");
        return;
    }
    shape.width = 0;
    GetObjectA(bitmap, sizeof shape, &shape);
    field(" width=", (DWORD)shape.width);
    field(" height=", (DWORD)shape.height);
    field(" bits=", shape.bits_pixel);
    for (i = 0; i < sizeof info; i++) {
        ((unsigned char *)&info)[i] = 0;
    }
    info.header.size = sizeof info.header;
    info.header.width = shape.width;
    info.header.height = -shape.height;
    info.header.planes = 1;
    info.header.bit_count = bits;
    stride = ((DWORD)shape.width * bits + 31) / 32 * 4;
    lines = GetDIBits(dc, bitmap, 0, (UINT)shape.height, pixels, &info, DIB_RGB_COLORS);
    field(" lines=", (DWORD)lines);
    put("\r\n");
    for (row = 0; row < lines; row++) {
        const DWORD *line = (const DWORD *)(pixels + (DWORD)row * stride);
        put(" ");
        for (i = 0; i < stride / 4; i++) {
            put(" ");
            put_hex(line[i]);
        }
        put("\r\n");
    }
}

/* 組 `group` を `width`x`height` で読む。 */
static void take(HINSTANCE module, DWORD group, int width, int height) {
    HANDLE icon = NULL;
    ICONINFO info;
    LONG answer;
    field("group=", group);
    field(" width=", (DWORD)width);
    field(" height=", (DWORD)height);
    SetLastError(MARK);
    answer = scale(module, (const WORD *)(__UINTPTR_TYPE__)group, width, height, &icon);
    field(" answer=", (DWORD)answer);
    field(" error=", GetLastError());
    field(" null=", icon == NULL);
    put("\r\n");
    if (icon == NULL) {
        return;
    }
    if (!GetIconInfo(icon, &info)) {
        put("no info\r\n");
        return;
    }
    field("  icon=", (DWORD)info.icon);
    field(" x=", info.x);
    field(" y=", info.y);
    put("\r\n");
    plane("  color", info.color, 32);
    plane("  mask", info.mask, 1);
    DeleteObject(info.color);
    DeleteObject(info.mask);
    field("  destroyed=", (DWORD)DestroyIcon(icon));
    put("\r\n");
}

void entry(void) {
    HINSTANCE module;
    void *found;
    LONG answer;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    module = (HINSTANCE)GetModuleHandleA(NULL);
    found = GetProcAddress(LoadLibraryA("comctl32.dll"), (LPCSTR)(__UINTPTR_TYPE__)381);
    line("found", found != NULL);
    scale = (ScaleDown)found;
    take(module, 101, 11, 11);
    take(module, 101, 8, 8);
    take(module, 101, 24, 24);
    take(module, 102, 11, 11);
    take(module, 102, 12, 12);
    take(module, 102, 8, 8);
    take(module, 102, 16, 16);
    take(module, 102, 24, 24);
    take(module, 102, 32, 32);
    take(module, 102, 11, 8);
    take(module, 103, 11, 11);
    take(module, 103, 16, 16);
    take(module, 103, 24, 24);
    take(module, 104, 11, 11);
    take(module, 104, 13, 13);
    take(module, 104, 16, 16);
    take(module, 105, 11, 11);
    take(module, 105, 16, 16);
    take(module, 105, 20, 20);
    take(module, 105, 24, 24);
    take(module, 105, 40, 40);
    take(module, 105, 64, 64);
    take(module, 106, 11, 11);
    take(module, 106, 16, 16);
    take(module, 999, 11, 11);
    take(module, 101, 0, 0);
    SetLastError(MARK);
    answer = scale(module, (const WORD *)(__UINTPTR_TYPE__)101, 11, 11, NULL);
    field("nowhere answer=", (DWORD)answer);
    field(" error=", GetLastError());
    put("\r\n");
    ExitProcess(42);
}
