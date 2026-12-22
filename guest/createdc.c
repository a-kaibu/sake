/*
 * 画面の DC を名前で作る縦断シナリオ (gdi32 の CreateDCA)。古いゲームは CreateDCA("DISPLAY", NULL, NULL, NULL) で
 * 画面の DC を作り、色の深さを問うて DeleteDC で消す。
 *
 * - display.*: CreateDCA("DISPLAY") の DC が NULL でないか、GetObjectType、GetDeviceCaps の値が GetDC(NULL) の
 *   画面の DC と同じか、ReleaseDC(NULL) と DeleteDC (二度目も) の答えと最後のエラー。
 * - lower: 小文字の "display" で作れるか、ReleaseDC を呼ばずに DeleteDC で消せるか、その後の ReleaseDC。
 * - bad: 知らない名前 "SAKEDRV" の答えと最後のエラー。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "gdi.h"
#include "paint.h"

#ifndef MAKE
#define MAKE CreateDCA
#define STALE 1
#endif
IMPORT HDC WINAPI MAKE(const char *driver, const char *device, const char *port, const void *devmode);
IMPORT int WINAPI GetDeviceCaps(HDC dc, int index);
IMPORT DWORD WINAPI GetObjectType(HANDLE object);

#define MARK 1234u

static const int CAPS[8] = {8, 10, 12, 14, 24, 38, 88, 90};

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    HDC display;
    HDC screen;
    HDC other;
    DWORD i;
    DWORD same = 1;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("createdc: start\r\n");
    SetLastError(MARK);
    display = MAKE("DISPLAY", NULL, NULL, NULL);
    result("display.made", display != NULL);
    line("display.type", GetObjectType(display));
    screen = GetDC(NULL);
    for (i = 0; i < 8; i++) {
        if (GetDeviceCaps(display, CAPS[i]) != GetDeviceCaps(screen, CAPS[i])) {
            same = 0;
        }
    }
    line("display.caps_same_as_screen", same);
    line("display.not_screen", display != screen);
    ReleaseDC(NULL, screen);
    SetLastError(MARK);
    result("display.release", (DWORD)ReleaseDC(NULL, display));
    line("display.type_after_release", GetObjectType(display));
    SetLastError(MARK);
    result("display.delete", (DWORD)DeleteDC(display));
    if (STALE) {
        line("display.type_after_delete", GetObjectType(display));
    }
    SetLastError(MARK);
    result("display.delete_again", (DWORD)DeleteDC(display));
    SetLastError(MARK);
    other = MAKE("display", NULL, NULL, NULL);
    result("lower.made", other != NULL);
    SetLastError(MARK);
    result("lower.delete", (DWORD)DeleteDC(other));
    if (STALE) {
        line("lower.type_after_delete", GetObjectType(other));
    }
    SetLastError(MARK);
    result("lower.delete_again", (DWORD)DeleteDC(other));
    SetLastError(MARK);
    result("lower.release_after_delete", (DWORD)ReleaseDC(NULL, other));
    SetLastError(MARK);
    result("bad.made", MAKE("SAKEDRV", NULL, NULL, NULL) != NULL);
    put("createdc: exit\r\n");
    ExitProcess(42);
}
