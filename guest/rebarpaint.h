/*
 * ReBarWindow32 の描画を問うゲスト。帯の組み方は guest/rebar.h と同じ (RBBS_NOGRIPPER の帯にツールバーの子)。幅を替えて行の数を
 * 変え、WM_ERASEBKGND と WM_PAINT の wParam にメモリの DC を渡して描いた画素を、行ごとに (色:数) の並びで書く。
 * guest/rebarpaint.c は版 5.82、guest/rebarpaint6.c は版 6 の manifest を持つ。
 */
#include "gdi.h"
/* rebar.h の組み立てと報告を使い、場面はここで決める。 */
#define run __attribute__((unused)) rebar_run
#include "rebar.h"
#undef run

#define WIDTH 300
#define HEIGHT 80
#define WM_PAINT_ 0x000Fu
#define WM_ERASEBKGND_ 0x0014u

static DWORD *pixels;
static HDC dc;

static void number(const char *label, int value) {
    put(label);
    put_hex((DWORD)value);
}

static void sent(const char *label, HWND rebar, UINT message) {
    int x;
    int y;
    HBRUSH back = CreateSolidBrush(0x0000FF00u);
    RECT all;
    all.left = 0;
    all.top = 0;
    all.right = WIDTH;
    all.bottom = HEIGHT;
    FillRect(dc, &all, back);
    DeleteObject(back);
    put(label);
    put_value(" answer", (DWORD)SendMessageW(rebar, message, (WPARAM)dc, 0));
    put("\r\n");
    GdiFlush();
    put(label);
    put(" pixels:\r\n");
    for (y = 0; y < HEIGHT; y++) {
        x = 0;
        while (x < WIDTH) {
            DWORD color = pixels[y * WIDTH + x] & 0x00FFFFFFu;
            int count = 0;
            while (x + count < WIDTH && (pixels[y * WIDTH + x + count] & 0x00FFFFFFu) == color) {
                count++;
            }
            put(" ");
            put_hex(color);
            number(":", count);
            x += count;
        }
        put("\r\n");
    }
}

static void painted(const char *name, HWND rebar, int width, HWND *children) {
    MoveWindow(rebar, 0, 0, width, (int)SendMessageW(rebar, RB_GETBARHEIGHT_, 0, 0), 1);
    put("== ");
    put(name);
    put("\r\n");
    report(name, rebar, children);
    sent("erase", rebar, WM_ERASEBKGND_);
    sent("paint", rebar, WM_PAINT_);
}

static void bands(const char *name, int count, const int *buttons) {
    static const DWORD info[3] = {12, 0, 0};
    HWND rebar;
    HWND children[3];
    int index;

    rebar = CreateWindowExW(0x80u, REBAR_CLASS, 0, 0x56800649u, 0, 0, 0, 0, owner, 0, GetModuleHandleW(0), 0);
    SendMessageW(rebar, RB_SETBARINFO_, 0, (LPARAM)info);
    MoveWindow(rebar, 0, 0, WIDTH, 0, 1);
    for (index = 0; index < count; index++) {
        children[index] = toolbar(rebar, buttons[index]);
        insert(rebar, children[index]);
    }
    put("## ");
    put(name);
    put("\r\n");
    painted("wide", rebar, WIDTH, children);
    painted("narrow", rebar, 130, children);
    DestroyWindow(rebar);
}

static void run(void) {
    static const DWORD controls[2] = {8, 0x404};
    static const int one[1] = {3};
    static const int two[2] = {3, 4};
    static const int three_bands[3] = {3, 4, 5};
    static struct {
        UINT style;
        WNDPROC proc;
        int extra[2];
        HINSTANCE instance;
        void *icon;
        void *cursor;
        void *background;
        const unsigned short *menu;
        const unsigned short *name;
    } window_class;
    BITMAPINFOHEADER header = {0};
    HBITMAP canvas;
    LPVOID bits;

    put_value("init", (DWORD)InitCommonControlsEx(controls));
    put("\r\n");
    window_class.proc = proc;
    window_class.instance = GetModuleHandleW(0);
    window_class.name = PARENT_CLASS;
    RegisterClassW(&window_class);
    owner = CreateWindowExW(0, PARENT_CLASS, 0, 0x00CF0000u, 0, 0, 600, 400, 0, 0, window_class.instance, 0);
    header.size = sizeof header;
    header.width = WIDTH;
    header.height = -HEIGHT;
    header.planes = 1;
    header.bit_count = 32;
    dc = CreateCompatibleDC(NULL);
    canvas = CreateDIBSection(dc, &header, 0, &bits, NULL, 0);
    pixels = (DWORD *)bits;
    SelectObject(dc, canvas);
    bands("one", 1, one);
    bands("two", 2, two);
    bands("three", 3, three_bands);
    DestroyWindow(owner);
}
