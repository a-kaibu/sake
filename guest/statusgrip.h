/*
 * 見えない様式と SBARS_SIZEGRIP の msctls_statusbar32 を問うゲスト。x64 の Notepad++ は様式 0x40000100 (WS_CHILD と
 * SBARS_SIZEGRIP) で帯を作り、区画と文字を置いてから見せる。親の枠の有無と帯の様式を変え、窓とクライアントの長方形、区画、
 * 見せた後の様式、WM_NCHITTEST、WM_PAINT で描いた画素を、行ごとに (色:数) の並びで書く。guest/statusgrip.c は版 5.82、
 * guest/statusgrip6.c は版 6 の manifest を持つ。
 */
#include "out.h"
#include "user.h"
#include "gdi.h"
#include "sakedlg.h"

IMPORT void WINAPI InitCommonControls(void);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);
IMPORT HGDIOBJ WINAPI CreateFontA(int height, int width, int escapement, int orientation, int weight, DWORD italic,
                                  DWORD underline, DWORD strikeout, DWORD charset, DWORD out_precision,
                                  DWORD clip_precision, DWORD quality, DWORD pitch, LPCSTR face);
IMPORT LRESULT WINAPI SendMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);
IMPORT LONG WINAPI GetWindowLongW(HWND hwnd, int index);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT HWND WINAPI CreateStatusWindowW(LONG style, const unsigned short *text, HWND parent, UINT id);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex_style, const unsigned short *class_name, const unsigned short *name, DWORD style,
                                   int x, int y, int cx, int cy, HWND parent, HMENU menu, HINSTANCE instance, LPVOID param);

#define WIDTH 200
#define HEIGHT 40
#define WM_PAINT_ 0x000Fu
#define WM_SIZE_ 0x0005u
#define WM_SETFONT_ 0x0030u
#define WM_NCHITTEST_ 0x0084u
#define SB_SETPARTS_ 0x404u
#define SB_GETRECT_ 0x40Au
#define SB_SETTEXTW_ 0x40Bu
#define SB_GETBORDERS_ 0x407u

static DWORD *pixels;
static HDC canvas_dc;

static const unsigned short CLASS_NAME[] = {'m', 's', 'c', 't', 'l', 's', '_', 's', 't', 'a', 't', 'u', 's', 'b', 'a', 'r', '3', '2', 0};
static const unsigned short READY[] = {'R', 'e', 'a', 'd', 'y', 0};
static const unsigned short TEST[] = {'A', 'd', 'd', 0};
static const unsigned short LONG_TEXT[] = {'T', 'e', 's', 't', ' ', 'T', 'e', 's', 't', 0};

static void number(const char *label, int value) {
    put(label);
    put_hex((DWORD)value);
}

static void rect_line(const char *label, const RECT *rect) {
    number(label, rect->left);
    number(",", rect->top);
    number(",", rect->right);
    number(",", rect->bottom);
    put("\r\n");
}

static void report(const char *label, HWND bar, HWND parent) {
    RECT window;
    RECT client;
    RECT part;
    POINT origin;
    int index;

    origin.x = 0;
    origin.y = 0;
    ClientToScreen(parent, &origin);
    GetWindowRect(bar, &window);
    window.left -= origin.x;
    window.right -= origin.x;
    window.top -= origin.y;
    window.bottom -= origin.y;
    GetClientRect(bar, &client);
    put(label);
    number(" style=", GetWindowLongW(bar, -16));
    number(" exstyle=", GetWindowLongW(bar, -20));
    put("\r\n");
    rect_line(" window ", &window);
    rect_line(" client ", &client);
    for (index = 0; index < 3; index++) {
        part.left = part.top = part.right = part.bottom = 0;
        number(" part=", (int)SendMessageW(bar, SB_GETRECT_, (WPARAM)index, (LPARAM)&part));
        rect_line(" ", &part);
    }
}

/* 画面の座標の点を WM_NCHITTEST に渡した答え。 */
static void hit(const char *label, HWND bar, int dx, int dy) {
    RECT window;
    int x;
    int y;

    GetWindowRect(bar, &window);
    x = dx < 0 ? window.right + dx : window.left + dx;
    y = dy < 0 ? window.bottom + dy : window.top + dy;
    put(label);
    number(" hit=", (int)SendMessageW(bar, WM_NCHITTEST_, 0, (LPARAM)((DWORD)(WORD)x | ((DWORD)(WORD)y << 16))));
    put("\r\n");
}

static void hits(HWND bar) {
    hit(" corner", bar, -1, -1);
    hit(" grip", bar, -10, -5);
    hit(" outer", bar, -17, -5);
    hit(" past", bar, -20, -5);
    hit(" top", bar, -3, 0);
    hit(" middle", bar, 30, 10);
}

static void paint(const char *label, HWND bar) {
    int x;
    int y;
    HBRUSH back = CreateSolidBrush(0x0000FF00u);
    RECT all;

    all.left = 0;
    all.top = 0;
    all.right = WIDTH;
    all.bottom = HEIGHT;
    FillRect(canvas_dc, &all, back);
    DeleteObject(back);
    SendMessageW(bar, WM_PAINT_, (WPARAM)canvas_dc, 0);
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

static void scenario(const char *name, DWORD parent_style, DWORD style, int by_window, HGDIOBJ font) {
    static const int ends[3] = {60, 110, -1};
    HWND parent;
    HWND bar;

    put("== ");
    put(name);
    put("\r\n");
    parent = CreateWindowExA(0, "SakeStatusGrip", "parent", parent_style, 0, 0, WIDTH, 100, NULL, NULL,
                             GetModuleHandleA(NULL), NULL);
    bar = by_window ? CreateWindowExW(0, CLASS_NAME, READY, style, 0, 0, 0, 0, parent, (HMENU)5, GetModuleHandleA(NULL), NULL)
                    : CreateStatusWindowW((LONG)style, READY, parent, 5);
    put(bar ? "made\r\n" : "failed\r\n");
    report("created", bar, parent);
    SendMessageW(bar, WM_SETFONT_, (WPARAM)font, 0);
    SendMessageW(bar, SB_SETPARTS_, 3, (LPARAM)ends);
    SendMessageW(bar, SB_SETTEXTW_, 1, (LPARAM)TEST);
    SendMessageW(bar, SB_SETTEXTW_, 2, (LPARAM)LONG_TEXT);
    report("parts", bar, parent);
    ShowWindow(bar, 5);
    report("shown", bar, parent);
    SendMessageW(bar, WM_SIZE_, 0, 0);
    report("sized", bar, parent);
    hits(bar);
    paint(name, bar);
    DestroyWindow(parent);
}

static void run(void) {
    BITMAPINFOHEADER header = {0};
    DWORD fonts = 0;
    HBITMAP canvas;
    HGDIOBJ font;
    LPVOID bits;
    WNDCLASSA wc = {0};

    InitCommonControls();
    AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts);
    font = CreateFontA(-12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, "SakeDlg Probe"); /* CLEARTYPE_QUALITY */
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeStatusGrip";
    RegisterClassA(&wc);
    header.size = sizeof header;
    header.width = WIDTH;
    header.height = -HEIGHT;
    header.planes = 1;
    header.bit_count = 32;
    canvas_dc = CreateCompatibleDC(NULL);
    canvas = CreateDIBSection(canvas_dc, &header, 0, &bits, NULL, 0);
    pixels = (DWORD *)bits;
    SelectObject(canvas_dc, canvas);
    /* Notepad++ の呼び方: WS_POPUP の親 (つまみの付かない枠) と、大きさを変えられる枠の親。 */
    scenario("popup grip", 0x80000000u, 0x40000100u, 1, font);
    scenario("thick grip", 0x80040000u, 0x40000100u, 1, font);
    scenario("overlapped grip", 0x00CF0000u, 0x40000100u, 1, font);
    scenario("overlapped visible grip", 0x00CF0000u, 0x50000100u, 0, font);
    scenario("overlapped hidden", 0x00CF0000u, 0x40000000u, 1, font);
    scenario("popup hidden", 0x80000000u, 0x40000000u, 0, font);
}
