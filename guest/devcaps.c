/*
 * GetDeviceCaps の全ての番号の値の縦断シナリオ (gdi32):
 *
 * - 画面の DC (GetDC(NULL)) の番号 0x00-0x7F の値と最後のエラー。
 * - 画面と互換のメモリ DC (CreateCompatibleDC(NULL)) の同じ番号。
 * - 番号の範囲の外 (0x80、0x100、-1) と、DC でないハンドル、NULL。
 * - 画面・メモリ・ウィンドウ (GetDC(hwnd)) の DC の -0x10000 から 0x10000 までの番号のうち、0x00-0x7F の外で
 *   0 でない値か 1234 でない最後のエラーの番号 (`odd.種類.番号`)、0x00-0x7F で画面の DC と違う値の番号
 *   (`differs.種類.番号`)。
 *
 * 各行の前に最後のエラーを 1234 にする。CI の Windows (96 DPI、1024x768) の値が sake の表の元になる。
 */
#include "out.h"
#include "user.h"
#include "paint.h"

IMPORT int WINAPI GetDeviceCaps(HDC dc, int index);

#define MARK 1234u
#define LOW 0x80

static int screen_caps[LOW];

static void show(const char *what, const char *name, int index, int value, DWORD error) {
    put(what);
    put(name);
    put(".");
    put_hex((DWORD)index);
    put("=");
    put_hex((DWORD)value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void caps(const char *name, HDC dc, int index) {
    int value;
    SetLastError(MARK);
    value = GetDeviceCaps(dc, index);
    show("", name, index, value, GetLastError());
}

static void all(const char *name, HDC dc) {
    int index;
    for (index = 0; index < LOW; index++) {
        caps(name, dc, index);
    }
    caps(name, dc, 0x80);
    caps(name, dc, 0x100);
    caps(name, dc, -1);
}

static void scan(const char *name, HDC dc) {
    int index;
    for (index = -0x10000; index <= 0x10000; index++) {
        int value;
        DWORD error;
        SetLastError(MARK);
        value = GetDeviceCaps(dc, index);
        error = GetLastError();
        if (index >= 0 && index < LOW) {
            if (value != screen_caps[index] || error != MARK) {
                show("differs.", name, index, value, error);
            }
        } else if (value != 0 || error != MARK) {
            show("odd.", name, index, value, error);
        }
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

void entry(void) {
    HDC screen;
    HDC memory;
    HDC client;
    HWND window;
    WNDCLASSA wc;
    int index;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    screen = GetDC(NULL);
    all("screen", screen);
    memory = CreateCompatibleDC(NULL);
    all("memory", memory);
    for (index = 0; index < LOW; index++) {
        screen_caps[index] = GetDeviceCaps(screen, index);
    }
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeCaps";
    line("class.ok", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeCaps", "caps", 0x00CA0000u, 0, 0, 320, 240, NULL, NULL, wc.instance, NULL);
    line("window.ok", window != NULL);
    client = GetDC(window);
    scan("screen", screen);
    scan("memory", memory);
    scan("window", client);
    line("release.window", (DWORD)ReleaseDC(window, client));
    line("destroy", (DWORD)DestroyWindow(window));
    line("release", (DWORD)ReleaseDC(NULL, screen));
    line("delete", (DWORD)DeleteDC(memory));
    caps("nodc", (HDC)0x1234, 0x0C);
    caps("null", NULL, 0x0C);
    put("devcaps: exit\r\n");
    ExitProcess(42);
}
