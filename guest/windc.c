/*
 * ウィンドウ全体の DC (user32 の GetWindowDC) のシナリオ:
 *
 * - 見せた重なるウィンドウ (WS_OVERLAPPEDWINDOW) と枠の無いポップアップで GetWindowDC し、描ける範囲 (GetClipBox)、
 *   DC の原点とウィンドウの左上の差 (GetDCOrgEx)、クライアントの左上の位置、同時に持つ二つの DC、ReleaseDC の答えを書く。
 * - 隠れたウィンドウの DC の描ける範囲を書く。
 * - ウィンドウの DC でクライアントの所を塗り、クライアントの DC の GetPixel で読む。DC は隠れているうちに得て、ウィンドウを移してから見せる。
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
IMPORT BOOL WINAPI PatBlt(HDC dc, int x, int y, int width, int height, DWORD rop);
IMPORT COLORREF WINAPI GetPixel(HDC dc, int x, int y);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int width, int height, BOOL repaint);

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

/* ウィンドウの DC の (8, 31) はクライアントの (0, 0) (上で測った差)。隠れているうちに DC を得て移し、見せてから塗る。 */
static void drawn(void) {
    HWND window;
    HDC client;
    HDC whole;
    window = CreateWindowExA(0, "SakeWinDc", "windc", 0x00cf0000u, 40, 50, 320, 200, NULL, NULL, GetModuleHandleA(NULL), NULL);
    whole = GetWindowDC(window);
    MoveWindow(window, 60, 70, 320, 200, 0);
    ShowWindow(window, 5);
    client = GetDC(window);
    PatBlt(client, 0, 0, 50, 50, 0x00ff0062u);
    PatBlt(whole, 8 + 2, 31 + 3, 4, 4, 0x00000042u);
    line("drawn.in", GetPixel(client, 2, 3));
    line("drawn.left", GetPixel(client, 1, 3));
    line("drawn.right", GetPixel(client, 6, 3));
    /* 枠 (クライアントの外) の塗り。標準出力には出ず、ホストへ枠の画面として届く (crates/sake/tests/windc.rs)。 */
    PatBlt(whole, 2, 3, 4, 4, 0x00000042u);
    ReleaseDC(window, whole);
    ReleaseDC(window, client);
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
    drawn();
    put("windc: exit\r\n");
    ExitProcess(42);
}
