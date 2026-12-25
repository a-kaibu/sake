/*
 * WS_CLIPCHILDREN の親の DC を子より先に取り、そのまま持ち続けて、子を作り・見せ・動かし・隠し・壊した後の描ける範囲を見る縦断シナリオ
 * (user32 の GetDC と gdi32 の PtVisible・GetClipBox)。16 ビットの SkiFree は、成績の小窓を作る前に取った本体の DC で滑走の絵を描く。
 *
 * 子の中の 1 点 (clip.in) と、子の外の 1 点 (clip.out) が描けるかと、描ける範囲の形を、手順ごとに書く。
 */
#include "winlog.h"

typedef void *HDC;

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT BOOL WINAPI PtVisible(HDC dc, int x, int y);
IMPORT int WINAPI GetClipBox(HDC dc, RECT *rect);

#define SW_HIDE 0
#define SW_SHOW 5

static HINSTANCE module;
static HWND win;
static HWND child;
static HDC held;

/* 子は (20,10) から 50x30 か、(100,60) から 50x30 に置く。 */
static void seen(const char *name, HDC dc) {
    RECT box;
    int shape = GetClipBox(dc, &box);
    put_value(name, (DWORD)shape);
    put_rect(" box", &box);
    put_value(" first", (DWORD)PtVisible(dc, 30, 20));
    put_value(" second", (DWORD)PtVisible(dc, 110, 70));
    put_value(" outside", (DWORD)PtVisible(dc, 5, 5));
    put("\r\n");
}

static void step(const char *name) {
    HDC fresh;
    drain();
    seen(name, held);
    fresh = GetDC(win);
    seen(" fresh", fresh);
    ReleaseDC(win, fresh);
}

static void scenario(const char *class_name, UINT style) {
    WNDCLASSA wc;
    wc.style = style;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = (HBRUSH)6;
    wc.menu_name = NULL;
    wc.class_name = class_name;
    put_value(class_name, RegisterClassA(&wc) != 0);
    put("\r\n");
    win = CreateWindowExA(0, class_name, class_name, 0x02CF0000u, 100, 60, 400, 300, NULL, NULL, module, NULL);
    ShowWindow(win, SW_SHOW);
    drain();
    held = GetDC(win);
    step("alone");
    child = CreateWindowExA(0, class_name, NULL, 0x40000000u, 20, 10, 50, 30, win, (HMENU)7, module, NULL);
    step("hidden");
    ShowWindow(child, SW_SHOW);
    step("shown");
    MoveWindow(child, 100, 60, 50, 30, TRUE);
    step("moved");
    ShowWindow(child, SW_HIDE);
    step("hid");
    ShowWindow(child, SW_SHOW);
    step("again");
    DestroyWindow(child);
    step("destroyed");
    ReleaseDC(win, held);
    DestroyWindow(win);
    drain();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dcclip: start\r\n");
    module = GetModuleHandleA(NULL);
    scenario("SakeClipCommon", 0);
    scenario("SakeClipOwn", 0x20u);
    put("dcclip: end\r\n");
    ExitProcess(42);
}
