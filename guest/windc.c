/*
 * ウィンドウ全体の DC (user32 の GetWindowDC) のシナリオ:
 *
 * - 見せた重なるウィンドウ (WS_OVERLAPPEDWINDOW) と枠の無いポップアップで GetWindowDC し、描ける範囲 (GetClipBox)、
 *   DC の原点とウィンドウの左上の差 (GetDCOrgEx)、クライアントの左上の位置、同時に持つ二つの DC、ReleaseDC の答えを書く。
 * - 隠れたウィンドウの DC の描ける範囲を書く。
 *
 * 座標はウィンドウの左上からの差で書く (置き場所は起動のたびに変わらないが、比べるのは DC の座標)。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "input.h"
#include "paint.h"

IMPORT HDC WINAPI GetWindowDC(HWND hwnd);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT int WINAPI GetClipBox(HDC dc, RECT *rect);
IMPORT BOOL WINAPI GetDCOrgEx(HDC dc, POINT *origin);
IMPORT int WINAPI IntersectClipRect(HDC dc, int left, int top, int right, int bottom);

static LRESULT WINAPI proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void box(const char *name, HWND window, HDC dc) {
    RECT whole;
    RECT clip;
    POINT origin;
    put(name);
    put(": ");
    GetWindowRect(window, &whole);
    line("width", (DWORD)(whole.right - whole.left));
    line("height", (DWORD)(whole.bottom - whole.top));
    line("clip.kind", (DWORD)GetClipBox(dc, &clip));
    line("clip.left", (DWORD)clip.left);
    line("clip.top", (DWORD)clip.top);
    line("clip.right", (DWORD)clip.right);
    line("clip.bottom", (DWORD)clip.bottom);
    line("org.ok", (DWORD)GetDCOrgEx(dc, &origin));
    line("org.dx", (DWORD)(origin.x - whole.left));
    line("org.dy", (DWORD)(origin.y - whole.top));
}

static void one(const char *name, DWORD style, int show) {
    HWND window;
    HDC first;
    HDC second;
    POINT client;
    RECT whole;
    window = CreateWindowExA(0, "SakeWinDc", "windc", style, 40, 50, 320, 200, NULL, NULL, GetModuleHandleA(NULL), NULL);
    if (show) {
        ShowWindow(window, 5);
    }
    client.x = 0;
    client.y = 0;
    ClientToScreen(window, &client);
    GetWindowRect(window, &whole);
    put(name);
    put(": ");
    line("client.dx", (DWORD)(client.x - whole.left));
    line("client.dy", (DWORD)(client.y - whole.top));
    first = GetWindowDC(window);
    line("dc", first != NULL);
    second = GetWindowDC(window);
    line("distinct", first != second);
    box(name, window, first);
    line("intersect", (DWORD)IntersectClipRect(first, 2, 3, 100, 20));
    line("release.first", (DWORD)ReleaseDC(window, first));
    line("release.second", (DWORD)ReleaseDC(window, second));
    line("release.again", (DWORD)ReleaseDC(window, second));
    DestroyWindow(window);
}

void entry(void) {
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("windc: start\r\n");
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeWinDc";
    line("class", RegisterClassA(&wc) != 0);
    one("overlapped", 0x00cf0000u, 1);
    one("popup", 0x80000000u, 1);
    one("hidden", 0x00cf0000u, 0);
    put("windc: exit\r\n");
    ExitProcess(42);
}
