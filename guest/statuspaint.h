/*
 * msctls_statusbar32 の描画を問うゲスト。
 *
 * つまみの付かない親 (WS_POPUP) とつまみの付く親 (WS_THICKFRAME のある WS_POPUP) の下に CreateStatusWindowW で帯を作り、試験の
 * 書体 (guest/sakedlg.h) を WM_SETFONT で渡して区画と文字を置き、WM_PAINT の wParam にメモリの DC を渡して描いた画素を、行ごとに
 * (色:数) の並びで書く。guest/statuspaint.c は版 5.82、guest/statuspaint6.c は版 6 の manifest を持つ。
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

#define WIDTH 160
#define HEIGHT 48
#define WM_PAINT_ 0x000Fu
#define WM_SIZE_ 0x0005u
#define WM_SETFONT_ 0x0030u
#define SB_SETPARTS_ 0x404u
#define SB_GETRECT_ 0x40Au
#define SB_SETTEXTW_ 0x40Bu

IMPORT HWND WINAPI CreateStatusWindowW(LONG style, const unsigned short *text, HWND parent, UINT id);
IMPORT LRESULT WINAPI SendMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);

IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, void *metrics);
#define WM_GETFONT_ 0x0031u

static DWORD *pixels;

static void number(const char *label, int value) {
    put(label);
    put_hex((DWORD)value);
}

static void paint(const char *label, HWND bar, HDC dc) {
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
    SendMessageW(bar, WM_PAINT_, (WPARAM)dc, 0);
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

static const unsigned short READY[] = {'R', 'e', 'a', 'd', 'y', 0};
static const unsigned short TEST[] = {'A', 'd', 'd', 0};
static const unsigned short LONG_TEXT[] = {'T', 'e', 's', 't', ' ', 'T', 'e', 's', 't', ' ', 'T', 'e', 's', 't', 0};

static void rect_line(const char *label, const RECT *rect) {
    number(label, rect->left);
    number(",", rect->top);
    number(",", rect->right);
    number(",", rect->bottom);
    put("\r\n");
}

static void report(HWND bar) {
    RECT rect;
    int index;
    GetClientRect(bar, &rect);
    rect_line("client ", &rect);
    for (index = 0; index < 3; index++) {
        rect.left = rect.top = rect.right = rect.bottom = 0;
        line("part", (DWORD)SendMessageW(bar, SB_GETRECT_, (WPARAM)index, (LPARAM)&rect));
        rect_line("rect ", &rect);
    }
}

static void scenario(const char *name, DWORD parent_style, int parts, HGDIOBJ font, HDC dc) {
    static const int ends[3] = {60, 110, -1};
    HWND parent;
    HWND bar;

    put("== ");
    put(name);
    put("\r\n");
    parent = CreateWindowExA(0, "SakeStatusPaint", "parent", parent_style, 0, 0, WIDTH, 100, NULL, NULL, GetModuleHandleA(NULL), NULL);
    bar = CreateStatusWindowW(0x50000000, READY, parent, 5);
    SendMessageW(bar, WM_SETFONT_, (WPARAM)font, 0);
    SendMessageW(bar, WM_SIZE_, 0, 0);
    if (parts) {
        line("setparts", (DWORD)SendMessageW(bar, SB_SETPARTS_, 3, (LPARAM)ends));
        SendMessageW(bar, SB_SETTEXTW_, 1, (LPARAM)TEST);
        SendMessageW(bar, SB_SETTEXTW_, 2, (LPARAM)LONG_TEXT);
    }
    report(bar);
    paint(name, bar, dc);
    DestroyWindow(parent);
}

/* 書体の tmHeight と tmInternalLeading。 */
static void metrics_of(HDC dc, HGDIOBJ font) {
    DWORD metrics[14];
    HGDIOBJ before = SelectObject(dc, font);

    GetTextMetricsA(dc, metrics);
    line("height", metrics[0]);
    line("leading", metrics[3]);
    SelectObject(dc, before);
}

/* 一つの帯の書体を大きさを変えながら替えていったときの高さ。 */
static void refont(void) {
    static const int sizes[] = {-24, -8, -32, -20, -18, -16, -14, -13, -12, -11, -10};
    HWND parent;
    HWND bar;
    RECT rect;
    HGDIOBJ font;
    int index;

    put("== refont\r\n");
    parent = CreateWindowExA(0, "SakeStatusPaint", "parent", 0x80000000u, 0, 0, WIDTH, 100, NULL, NULL, GetModuleHandleA(NULL), NULL);
    bar = CreateStatusWindowW(0x50000000, READY, parent, 5);
    put("made\r\n");
    line("getfont", SendMessageW(bar, WM_GETFONT_, 0, 0) != 0);
    metrics_of(CreateCompatibleDC(NULL), (HGDIOBJ)SendMessageW(bar, WM_GETFONT_, 0, 0));
    for (index = 0; index < (int)(sizeof sizes / sizeof sizes[0]); index++) {
        font = CreateFontA(sizes[index], 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, "SakeDlg Probe");
        SendMessageW(bar, WM_SETFONT_, (WPARAM)font, 0);
        metrics_of(CreateCompatibleDC(NULL), font);
        GetClientRect(bar, &rect);
        rect_line("set ", &rect);
    }
    DestroyWindow(parent);
}

static void run(void) {
    BITMAPINFOHEADER header = {0};
    DWORD fonts = 0;
    HDC dc;
    HBITMAP canvas;
    HGDIOBJ font;
    LPVOID bits;

    InitCommonControls();
    line("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    font = CreateFontA(-12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, "SakeDlg Probe"); /* CLEARTYPE_QUALITY */
    {
        WNDCLASSA wc = {0};
        wc.proc = DefWindowProcA;
        wc.instance = GetModuleHandleA(NULL);
        wc.class_name = "SakeStatusPaint";
        line("class", (DWORD)(RegisterClassA(&wc) != 0));
    }
    header.size = sizeof header;
    header.width = WIDTH;
    header.height = -HEIGHT;
    header.planes = 1;
    header.bit_count = 32;
    dc = CreateCompatibleDC(NULL);
    canvas = CreateDIBSection(dc, &header, 0, &bits, NULL, 0);
    pixels = (DWORD *)bits;
    SelectObject(dc, canvas);
    scenario("simple", 0x80000000u, 0, font, dc);
    scenario("parts", 0x80000000u, 1, font, dc);
    scenario("grip", 0x00CF0000u, 1, font, dc);
    {
        HGDIOBJ large = CreateFontA(-24, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, "SakeDlg Probe");
        HGDIOBJ small = CreateFontA(-8, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, "SakeDlg Probe");

        scenario("large", 0x80000000u, 1, large, dc);
        scenario("small", 0x80000000u, 1, small, dc);
        refont();
    }
}
