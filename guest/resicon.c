/*
 * 実行ファイルの資源のアイコンの縦断シナリオ (user32 の LoadIconA・GetIconInfo・DestroyIcon、資源は guest/resicon.rc)。
 * 吉里吉里2 (VCL の Forms の初期化) は Application のアイコンを LoadIconA(実行ファイル, "MAINICON") で読む。その組には
 * 64・48・32・16 の大きさと 32・8・4・1 ビットの像がある。
 *
 * - LoadIconA(実行ファイル, "MAINICON"): 在るか、最後のエラー、二度目と小文字の名前と番号 7 (同じ組) が同じハンドルか。
 * - どの像を選んだか: GetIconInfo の fIcon・熱点・ビットマップの有無と、色のビットマップ (GetObjectA の幅・高さ・ビット数と、
 *   GetDIBits の 32 ビットの左上の画素) と、AND の面のビットマップ (GetObjectA)。
 * - 無い名前、像の番号 (RT_ICON の 3)、LoadCursorA(実行ファイル, "MAINICON")。
 * - DestroyIcon とその後の LoadIconA (同じハンドルか)。
 *
 * ハンドルの値は実行ごとに違いうるので書かず、在るか、どれと同じかだけを書く。各行の前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "gdi.h"

typedef struct {
    BOOL icon;
    DWORD hot_x;
    DWORD hot_y;
    HBITMAP mask;
    HBITMAP color;
} ICONINFO;

typedef struct {
    BITMAPINFOHEADER header;
    DWORD pixel[4];
} INFO32;

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT HANDLE WINAPI LoadIconA(HANDLE instance, LPCSTR name);
IMPORT HANDLE WINAPI LoadCursorA(HANDLE instance, LPCSTR name);
IMPORT BOOL WINAPI DestroyIcon(HANDLE icon);
IMPORT BOOL WINAPI GetIconInfo(HANDLE icon, ICONINFO *info);
IMPORT HDC WINAPI GetDC(HANDLE hwnd);
IMPORT int WINAPI ReleaseDC(HANDLE hwnd, HDC dc);
IMPORT int WINAPI GetDIBits(HDC dc, HBITMAP bitmap, UINT start, UINT lines, LPVOID bits, void *info, UINT usage);

#define MARK 1234u

static HANDLE first;

static void handle(const char *name, HANDLE value) {
    put(name);
    put(value == NULL ? "=null" : value == first ? "=first" : "=other");
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static HANDLE load(const char *name, HANDLE module, LPCSTR resource) {
    HANDLE got;
    SetLastError(MARK);
    got = LoadIconA(module, resource);
    handle(name, got);
    return got;
}

static void bitmap(const char *name, HBITMAP object) {
    BITMAP shape;
    int got;
    if (object == NULL) {
        put(name);
        put("=null\r\n");
        return;
    }
    SetLastError(MARK);
    got = GetObjectA(object, sizeof(shape), &shape);
    put(name);
    put(" got=");
    put_hex((DWORD)got);
    put(" size=");
    put_hex((DWORD)shape.width);
    put(" ");
    put_hex((DWORD)shape.height);
    put(" bits=");
    put_hex((DWORD)shape.bits_pixel);
    put(" planes=");
    put_hex((DWORD)shape.planes);
    put("\r\n");
}

static void corner(HBITMAP color) {
    INFO32 info;
    DWORD row[64];
    HDC dc = GetDC(NULL);
    int got;
    int i;
    for (i = 0; i < 64; i++) {
        row[i] = 0xEEEEEEEEu;
    }
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = 32;
    info.header.height = -1;
    info.header.planes = 1;
    info.header.bit_count = 32;
    info.header.compression = BI_RGB;
    info.header.size_image = 0;
    info.header.x_per_meter = 0;
    info.header.y_per_meter = 0;
    info.header.clr_used = 0;
    info.header.clr_important = 0;
    SetLastError(MARK);
    got = GetDIBits(dc, color, 0, 1, row, &info, DIB_RGB_COLORS);
    put("  pixel got=");
    put_hex((DWORD)got);
    put(" value=");
    put_hex(row[0]);
    put("\r\n");
    ReleaseDC(NULL, dc);
}

static void info(const char *name, HANDLE icon) {
    ICONINFO got;
    BOOL ok;
    got.icon = 0xEE;
    got.hot_x = 0xEEEEEEEEu;
    got.hot_y = 0xEEEEEEEEu;
    got.mask = NULL;
    got.color = NULL;
    SetLastError(MARK);
    ok = GetIconInfo(icon, &got);
    put(name);
    put(" answer=");
    put_hex((DWORD)ok);
    put(" error=");
    put_hex(GetLastError());
    put(" icon=");
    put_hex((DWORD)got.icon);
    put(" hot=");
    put_hex(got.hot_x);
    put(" ");
    put_hex(got.hot_y);
    put("\r\n");
    if (!ok) {
        return;
    }
    bitmap("  color", got.color);
    bitmap("  mask", got.mask);
    if (got.color != NULL) {
        corner(got.color);
        DeleteObject(got.color);
    }
    if (got.mask != NULL) {
        DeleteObject(got.mask);
    }
}

void entry(void) {
    HANDLE self = GetModuleHandleA(NULL);
    HANDLE cursor;
    out = GetStdHandle(STD_OUTPUT_HANDLE);

    first = load("main", self, "MAINICON");
    load("main.again", self, "MAINICON");
    load("main.lower", self, "mainicon");
    load("number", self, (LPCSTR)7);
    info("info", first);
    load("missing", self, "NOSUCHICON");
    load("image.id", self, (LPCSTR)3);
    SetLastError(MARK);
    cursor = LoadCursorA(self, "MAINICON");
    handle("cursor", cursor);
    SetLastError(MARK);
    line("destroy", (DWORD)DestroyIcon(first));
    line("destroy.error", GetLastError());
    load("after.destroy", self, "MAINICON");
    ExitProcess(42);
}
