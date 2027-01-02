/*
 * 性能の契約の画像転送のゲスト (dibloop): frames.txt の回数だけ、32 ビットの画素をウィンドウの DC へ StretchDIBits で送る。
 * 1 回あたりの確保の回数を、回数の違う二つの実行の差で測る (contracts/allocs.rs)。
 */
#include "out.h"
#include "user.h"

IMPORT HWND WINAPI CreateWindowExA(DWORD ex, LPCSTR cls, LPCSTR name, DWORD style, int x, int y, int cx, int cy, HWND parent, HMENU menu, HINSTANCE instance, LPVOID param);
IMPORT void *WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI StretchDIBits(void *dc, int x, int y, int cx, int cy, int sx, int sy, int scx, int scy, const void *bits, const void *info, UINT usage, DWORD rop);

/* frames.txt の十進の数。 */
static DWORD frames(void) {
    char text[16];
    DWORD read = 0, count = 0, i;
    HANDLE file = CreateFileA("frames.txt", GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    if (file == INVALID_HANDLE_VALUE || !ReadFile(file, text, sizeof(text), &read, NULL)) {
        ExitProcess(1);
    }
    CloseHandle(file);
    for (i = 0; i < read && text[i] >= '0' && text[i] <= '9'; i++) {
        count = count * 10 + (DWORD)(text[i] - '0');
    }
    return count;
}

#define WIDE 64
#define HIGH 48

static DWORD pixels[WIDE * HIGH];

void entry(void) {
    DWORD i, count = frames();
    DWORD info[10] = {40, WIDE, HIGH, 1 | (32u << 16), 0, 0, 0, 0, 0, 0};
    HWND window = CreateWindowExA(0, "STATIC", "loop", 0, 0, 0, 256, 192, NULL, NULL, NULL, NULL);
    void *dc;
    if (window == NULL) {
        ExitProcess(2);
    }
    dc = GetDC(window);
    for (i = 0; i < count; i++) {
        pixels[i % (WIDE * HIGH)] = i;
        if (StretchDIBits(dc, 0, 0, WIDE * 2, HIGH * 2, 0, 0, WIDE, HIGH, pixels, info, 0, 0x00CC0020u) != HIGH) {
            ExitProcess(3);
        }
    }
    ExitProcess(42);
}
