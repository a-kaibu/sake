/*
 * GetDeviceCaps の全ての番号の値の縦断シナリオ (gdi32):
 *
 * - 画面の DC (GetDC(NULL)) の番号 0x00-0x7F の値と最後のエラー。
 * - 画面と互換のメモリ DC (CreateCompatibleDC(NULL)) の同じ番号。
 * - 番号の範囲の外 (0x80、0x100、-1) と、DC でないハンドル。
 *
 * 各行の前に最後のエラーを 1234 にする。CI の Windows (96 DPI、1024x768) の値が sake の表の元になる。
 */
#include "out.h"
#include "paint.h"

IMPORT int WINAPI GetDeviceCaps(HDC dc, int index);

#define MARK 1234u

static void caps(const char *name, HDC dc, int index) {
    int value;
    SetLastError(MARK);
    value = GetDeviceCaps(dc, index);
    put(name);
    put(".");
    put_hex((DWORD)index);
    put("=");
    put_hex((DWORD)value);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void all(const char *name, HDC dc) {
    int index;
    for (index = 0; index < 0x80; index++) {
        caps(name, dc, index);
    }
    caps(name, dc, 0x80);
    caps(name, dc, 0x100);
    caps(name, dc, -1);
}

void entry(void) {
    HDC screen;
    HDC memory;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    screen = GetDC(NULL);
    all("screen", screen);
    memory = CreateCompatibleDC(NULL);
    all("memory", memory);
    line("release", (DWORD)ReleaseDC(NULL, screen));
    line("delete", (DWORD)DeleteDC(memory));
    caps("nodc", (HDC)0x1234, 0x0C);
    caps("null", NULL, 0x0C);
    put("devcaps: exit\r\n");
    ExitProcess(42);
}
