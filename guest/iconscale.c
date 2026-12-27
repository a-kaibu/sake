/*
 * アイコンを指定の大きさで読むゲスト (comctl32 6 の LoadIconWithScaleDown、序数 381)。Notepad++ がタブと木の小さいアイコンを 11x11 で読む。
 *
 * 組の中身は guest/iconscale.rc。組と大きさごとに、答え、最後のエラー、ICONINFO の欄、色の面と AND の面 (どちらも 32 ビット、上の行から) の全ての画素を書く。無い名前と 0 の大きさの答えも書く。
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
IMPORT void WINAPI InitCommonControls(void);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);

#define MARK 1234u

static unsigned char pixels[64 * 64 * 4];
static HDC dc;
static ScaleDown scale;

static void field(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

/* `width`x`height` のビットマップ `bitmap` の、32 ビットで上の行から読んだ全ての画素。 */
static void plane(const char *name, HGDIOBJ bitmap, int width, int height) {
    BITMAPINFO256 info;
    DWORD i;
    int row;
    int lines;
    put(name);
    if (bitmap == NULL) {
        put(" none\r\n");
        return;
    }
    field(" width=", (DWORD)width);
    field(" height=", (DWORD)height);
    for (i = 0; i < sizeof info; i++) {
        ((unsigned char *)&info)[i] = 0;
    }
    info.header.size = sizeof info.header;
    info.header.width = width;
    info.header.height = -height;
    info.header.planes = 1;
    info.header.bit_count = 32;
    lines = GetDIBits(dc, bitmap, 0, (UINT)height, pixels, &info, DIB_RGB_COLORS);
    field(" lines=", (DWORD)lines);
    put("\r\n");
    for (row = 0; row < lines; row++) {
        const DWORD *line = (const DWORD *)pixels + row * width;
        put(" ");
        for (i = 0; i < (DWORD)width; i++) {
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
    int side;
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
    side = width == 0 ? 16 : width;
    plane("  color", info.color, side, side);
    plane("  mask", info.mask, side, info.color == NULL ? side * 2 : side);
    DeleteObject(info.color);
    DeleteObject(info.mask);
    field("  destroyed=", (DWORD)DestroyIcon(icon));
    put("\r\n");
}

void entry(void) {
    HINSTANCE module;
    void *found;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    InitCommonControls();
    dc = CreateCompatibleDC(NULL);
    module = (HINSTANCE)GetModuleHandleA(NULL);
    found = GetProcAddress(LoadLibraryA("comctl32.dll"), (LPCSTR)(__UINTPTR_TYPE__)381);
    line("found", found != NULL);
    scale = (ScaleDown)found;
    take(module, 102, 16, 16);
    take(module, 103, 16, 16);
    take(module, 104, 11, 11);
    take(module, 104, 13, 13);
    take(module, 104, 16, 16);
    take(module, 105, 16, 16);
    take(module, 106, 11, 11);
    take(module, 107, 16, 16);
    take(module, 108, 16, 16);
    take(module, 999, 11, 11);
    take(module, 101, 0, 0);
#ifdef _WIN64
    /* 色の面の縮小は、x86 の Windows と x64 の Windows で丸めが違う。 */
    take(module, 101, 11, 11);
    take(module, 101, 8, 8);
    take(module, 102, 11, 11);
    take(module, 102, 12, 12);
    take(module, 102, 8, 8);
    take(module, 103, 11, 11);
    take(module, 105, 11, 11);
    take(module, 105, 20, 20);
    take(module, 105, 24, 24);
    take(module, 105, 40, 40);
    take(module, 107, 11, 11);
    take(module, 108, 11, 11);
#endif
    ExitProcess(42);
}
