/*
 * ToolbarWindow32 の描画を問うゲスト。
 *
 * 親のウィンドウの下に隠れたツールバーを 7-Zip File Manager の順で作り、試験の書体 (guest/sakedlg.h) を WM_SETFONT で渡し、
 * ImageList_AddMasked で足した画像と文字のボタンを足して、WM_PAINT の wParam にメモリの DC を渡して描いた画素を、行ごとに
 * (色:数) の並びで書く。guest/toolbarpaint.c は版 5.82、guest/toolbarpaint6.c は版 6 の manifest を持つ。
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
IMPORT void *WINAPI ImageList_Create(int cx, int cy, UINT flags, int initial, int grow);
IMPORT int WINAPI ImageList_AddMasked(void *list, HBITMAP bitmap, COLORREF mask);

#define WIDTH 160
#define HEIGHT 48
#define ICON 16
#define WM_PAINT_ 0x000Fu
#define WM_SETFONT_ 0x0030u
#define TB_BUTTONSTRUCTSIZE_ 0x41Eu
#define TB_SETIMAGELIST_ 0x430u
#define TB_ADDBUTTONSW_ 0x444u
#define TB_AUTOSIZE_ 0x421u
#define TB_GETITEMRECT_ 0x41Du

typedef unsigned char BYTE_;

typedef struct {
    int bitmap;
    int command;
    BYTE_ state;
    BYTE_ style;
    BYTE_ reserved[2];
    DWORD data;
    int string;
} TBBUTTON_;

IMPORT HWND WINAPI CreateWindowExW(DWORD ex_style, const unsigned short *class_name, const unsigned short *name, DWORD style,
                                   int x, int y, int cx, int cy, HWND parent, HMENU menu, HINSTANCE instance, LPVOID param);
IMPORT LRESULT WINAPI SendMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);

static const unsigned short BAR_CLASS[] = {'T', 'o', 'o', 'l', 'b', 'a', 'r', 'W', 'i', 'n', 'd', 'o', 'w', '3', '2', 0};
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

/* 二枚目を一列ごとに違う色にすると、無効のボタンがどの色を形に数えるかが分かる。 */
static const DWORD SHADES[12] = {0x00FFFFFFu, 0x00FEFEFEu, 0x00F0F0F0u, 0x00E3E3E3u, 0x00C0C0C0u, 0x00A0A0A0u,
                                 0x00808080u, 0x00000000u, 0x00FF0000u, 0x0000FF00u, 0x000000FFu, 0x00FFFF00u};

static HBITMAP strip(HDC dc, int shades) {
    BITMAPINFOHEADER header = {0};
    LPVOID bits;
    DWORD *at;
    HBITMAP bitmap;
    int x;
    int y;
    header.size = sizeof header;
    header.width = 2 * ICON;
    header.height = -ICON;
    header.planes = 1;
    header.bit_count = 32;
    bitmap = CreateDIBSection(dc, &header, 0, &bits, NULL, 0);
    at = (DWORD *)bits;
    for (y = 0; y < ICON; y++) {
        for (x = 0; x < 2 * ICON; x++) {
            int u = x % ICON;
            int inside = u >= 2 && u < 14 && y >= 2 && y < 14;
            DWORD color = x < ICON ? (y < 8 ? 0x00C03020u : 0x002060C0u) : (shades && inside ? SHADES[u - 2] : (u < 8 ? 0x00404040u : 0x00E0E0E0u));
            at[y * 2 * ICON + x] = inside ? color : 0x00FF00FFu;
        }
    }
    return bitmap;
}

static void scenario(const char *name, HWND parent, DWORD style, int labels, int shades, HGDIOBJ font, HDC dc) {
    HBITMAP images = strip(dc, shades);
    static const unsigned short first[] = {'A', 'd', 'd', 0};
    static const unsigned short second[] = {'T', 'e', 's', 't', 0};
    TBBUTTON_ buttons[4];
    void *list;
    HWND bar;
    int index;

    put("== ");
    put(name);
    put("\r\n");
    bar = CreateWindowExW(0, BAR_CLASS, 0, style, 0, 0, 0, 0, parent, NULL, GetModuleHandleA(NULL), NULL);
    SendMessageW(bar, WM_SETFONT_, (WPARAM)font, 0);
    SendMessageW(bar, TB_BUTTONSTRUCTSIZE_, sizeof(TBBUTTON_), 0);
    list = ImageList_Create(ICON, ICON, 0x21, 0, 1);
    line("images", (DWORD)ImageList_AddMasked(list, images, 0x00FF00FFu));
    SendMessageW(bar, TB_SETIMAGELIST_, 0, (LPARAM)list);
    for (index = 0; index < 4; index++) {
        buttons[index].bitmap = index == 1;
        buttons[index].command = 100 + index;
        buttons[index].state = index == 1 ? 0 : 4; /* 二つ目は無効 */
        buttons[index].style = index == 2;         /* 三つ目は BTNS_SEP */
        buttons[index].reserved[0] = 0;
        buttons[index].reserved[1] = 0;
        buttons[index].data = 0;
        buttons[index].string = labels && index != 2 ? (int)(index == 3 ? second : first) : 0;
    }
    line("add", (DWORD)SendMessageW(bar, TB_ADDBUTTONSW_, 4, (LPARAM)buttons));
    SendMessageW(bar, TB_AUTOSIZE_, 0, 0);
    for (index = 0; index < 4; index++) {
        RECT rect;
        SendMessageW(bar, TB_GETITEMRECT_, (WPARAM)index, (LPARAM)&rect);
        number("item ", rect.left);
        number(",", rect.top);
        number(",", rect.right);
        number(",", rect.bottom);
        put("\r\n");
    }
    paint(name, bar, dc);
    DestroyWindow(bar);
    DeleteObject(images);
}

static void run(void) {
    BITMAPINFOHEADER header = {0};
    DWORD fonts = 0;
    HWND parent;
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
        wc.class_name = "SakeBarPaint";
        line("class", (DWORD)(RegisterClassA(&wc) != 0));
    }
    parent = CreateWindowExA(0, "SakeBarPaint", "parent", WS_POPUP, 0, 0, WIDTH, 100, NULL, NULL, GetModuleHandleA(NULL), NULL);
    header.size = sizeof header;
    header.width = WIDTH;
    header.height = -HEIGHT;
    header.planes = 1;
    header.bit_count = 32;
    dc = CreateCompatibleDC(NULL);
    canvas = CreateDIBSection(dc, &header, 0, &bits, NULL, 0);
    pixels = (DWORD *)bits;
    SelectObject(dc, canvas);
    scenario("flat text", parent, 0x50000B00u, 1, 0, font, dc);
    scenario("flat", parent, 0x50000B00u, 0, 0, font, dc);
    scenario("shades", parent, 0x50000B00u, 0, 1, font, dc);
    scenario("plain", parent, 0x50000000u, 0, 0, font, dc);
}
