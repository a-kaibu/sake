/*
 * 画面に出した msctls_statusbar32 の絵を問うゲスト。緑のクラスのブラシを持つ見える親の下に帯を作り、UpdateWindow の後に帯の
 * ウィンドウの DC の画素をメモリの DC へ写して、行ごとに (色:数) の並びで書く。親は 7-Zip File Manager と同じ大きさを変えられる
 * 重なるウィンドウで、作った直後と、文字と区画を替えた後を問う。guest/statusshow.c は版 5.82、
 * guest/statusshow6.c は版 6 の manifest を持つ。
 */
#include "out.h"
#include "user.h"
#include "paint.h"
#include "sakedlg.h"

IMPORT void WINAPI InitCommonControls(void);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);
IMPORT HGDIOBJ WINAPI CreateFontA(int height, int width, int escapement, int orientation, int weight, DWORD italic,
                                  DWORD underline, DWORD strikeout, DWORD charset, DWORD out_precision,
                                  DWORD clip_precision, DWORD quality, DWORD pitch, LPCSTR face);
IMPORT HWND WINAPI CreateStatusWindowW(LONG style, const unsigned short *text, HWND parent, UINT id);
IMPORT LRESULT WINAPI SendMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);

#define WIDTH 200
#define HEIGHT 32
#define WM_SETFONT_ 0x0030u
#define SB_SETPARTS_ 0x404u
#define SB_SETTEXTW_ 0x40Bu

static DWORD *pixels;
static HDC canvas_dc;

static void number(const char *label, DWORD value) {
    put(label);
    put_hex(value);
}

static const unsigned short READY[] = {'R', 'e', 'a', 'd', 'y', 0};
static const unsigned short TEST[] = {'A', 'd', 'd', 0};

static void shown(const char *label, HWND bar) {
    HBRUSH back = CreateSolidBrush(0x00FF00FFu);
    RECT all;
    RECT client;
    HDC dc;
    int x;
    int y;
    all.left = 0;
    all.top = 0;
    all.right = WIDTH;
    all.bottom = HEIGHT;
    FillRect(canvas_dc, &all, back);
    DeleteObject(back);
    UpdateWindow(bar);
    GetClientRect(bar, &client);
    put(label);
    number(" client.right=", (DWORD)client.right);
    number(" client.bottom=", (DWORD)client.bottom);
    put("\r\n");
    dc = GetDC(bar);
    BitBlt(canvas_dc, 0, 0, client.right, client.bottom, dc, 0, 0, 0x00CC0020u);
    ReleaseDC(bar, dc);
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
            number(":", (DWORD)count);
            x += count;
        }
        put("\r\n");
    }
}

static void scenario(const char *name, DWORD parent_style, HGDIOBJ font) {
    static const int ends[2] = {60, -1};
    HWND parent;
    HWND bar;

    put("== ");
    put(name);
    put("\r\n");
    parent = CreateWindowExA(0, "SakeStatusShow", "parent", parent_style, 100, 100, 180, 100, NULL, NULL,
                             GetModuleHandleA(NULL), NULL);
    ShowWindow(parent, 5);
    UpdateWindow(parent);
    bar = CreateStatusWindowW(0x50000000, READY, parent, 5);
    /* 版 5.82 は書体で高さが変わるので、帯を隠して書体を渡してから見せる。 */
    ShowWindow(bar, 0);
    SendMessageW(bar, WM_SETFONT_, (WPARAM)font, 1);
    ShowWindow(bar, 5);
    UpdateWindow(parent);
    UpdateWindow(bar);
    shown("created", bar);
    SendMessageW(bar, SB_SETPARTS_, 2, (LPARAM)ends);
    SendMessageW(bar, SB_SETTEXTW_, 1, (LPARAM)TEST);
    shown("parts", bar);
    DestroyWindow(parent);
}

static void run(void) {
    BITMAPINFOHEADER header = {0};
    DWORD fonts = 0;
    HBITMAP canvas;
    LPVOID bits;
    WNDCLASSA wc = {0};

    InitCommonControls();
    AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts);
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeStatusShow";
    wc.background = CreateSolidBrush(0x0000FF00u);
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
    /* CLEARTYPE_QUALITY の試験の書体。 */
    scenario("grip", 0x00CF0000u, CreateFontA(-12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, "SakeDlg Probe"));
}
