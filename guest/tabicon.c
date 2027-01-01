/*
 * SysTabControl32 (comctl32 5.82、テーマ無し) の、像の一覧を持つタブの描画と位置を問うゲスト。像の一覧は 16x16 で、見出しは像のあるもの
 * と無いもの。描き方と書き方は guest/tabpaint.c と同じ。
 */
#include "out.h"
#include "user.h"
#include "gdi.h"
#include "sakedlg.h"

typedef unsigned char BYTE;

IMPORT void WINAPI InitCommonControls(void);
IMPORT void *WINAPI ImageList_Create(int width, int height, UINT flags, int initial, int grow);
IMPORT int WINAPI ImageList_ReplaceIcon(void *list, int index, HICON icon);
IMPORT HICON WINAPI CreateIcon(HINSTANCE instance, int width, int height, BYTE planes, BYTE bits, const BYTE *and_bits, const BYTE *xor_bits);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int width, int height, BOOL repaint);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);
IMPORT HGDIOBJ WINAPI CreateFontA(int height, int width, int escapement, int orientation, int weight, DWORD italic,
                                  DWORD underline, DWORD strikeout, DWORD charset, DWORD out_precision,
                                  DWORD clip_precision, DWORD quality, DWORD pitch, LPCSTR face);

#define WS_CHILD 0x40000000u
#define WS_VISIBLE 0x10000000u
#define WIDTH 224
#define HEIGHT 40
#define TCM_SETIMAGELIST_ 0x1303u
#define WM_PAINT_ 0x000Fu
#define WM_SETFONT_ 0x0030u
#define TCM_GETITEMRECT_ 0x130Au
#define TCM_SETCURSEL_ 0x130Cu
#define TCM_ADJUSTRECT_ 0x1328u
#define TCM_INSERTITEMA_ 0x1307u

typedef struct {
    UINT mask;
    DWORD state;
    DWORD state_mask;
    const char *text;
    int text_max;
    int image;
    LPARAM param;
} TCITEM;

static DWORD *pixels;

static void number(const char *label, int value) {
    put(label);
    put_hex((DWORD)value);
}

static void rect(const char *label, const RECT *r) {
    put(label);
    number(" ", r->left);
    number(",", r->top);
    number(",", r->right);
    number(",", r->bottom);
    put("\r\n");
}

static void paint(const char *label, HWND tab, HDC dc) {
    int x;
    int y;
    HBRUSH back = CreateSolidBrush(0x00FF00FFu);
    RECT all;
    all.left = 0;
    all.top = 0;
    all.right = WIDTH;
    all.bottom = HEIGHT;
    FillRect(dc, &all, back);
    DeleteObject(back);
    SendMessageA(tab, WM_PAINT_, (WPARAM)dc, 0);
    GdiFlush();
    put(label);
    put(":\r\n");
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

void entry(void) {
    static const char *const names[] = {"General", "Ab", "Advanced"};
    BITMAPINFOHEADER header = {0};
    DWORD fonts = 0;
    HWND parent;
    HWND tab;
    HDC dc;
    HBITMAP bitmap;
    HGDIOBJ font;
    LPVOID bits;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("tabicon: start\r\n");
    InitCommonControls();
    line("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    font = CreateFontA(-12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, "SakeDlg Probe"); /* CLEARTYPE_QUALITY */
    {
        WNDCLASSA wc = {0};
        wc.proc = DefWindowProcA;
        wc.instance = GetModuleHandleA(NULL);
        wc.class_name = "SakeTabParent";
        line("class", (DWORD)(RegisterClassA(&wc) != 0));
    }
    parent = CreateWindowExA(0, "SakeTabParent", "parent", WS_POPUP, 0, 0, 200, 100, NULL, NULL, GetModuleHandleA(NULL), NULL);
    tab = CreateWindowExA(0, "SysTabControl32", "", WS_CHILD | WS_VISIBLE, 0, 0, WIDTH, HEIGHT, parent, NULL,
                          GetModuleHandleA(NULL), NULL);
    line("tab", (DWORD)(tab != NULL));
    SendMessageA(tab, WM_SETFONT_, (WPARAM)font, 0);
    {
        static BYTE and_bits[32], xor_bits[32];
        void *list = ImageList_Create(16, 16, 0x21u, 1, 1); /* ILC_COLOR32 | ILC_MASK */
        int row;
        /* 左半分は不透明の白、右上は黒、右下は透明 */
        for (row = 0; row < 16; row++) {
            xor_bits[row * 2] = 0xff;
            and_bits[row * 2 + 1] = row < 8 ? 0x00 : 0xff;
        }
        line("image", (DWORD)ImageList_ReplaceIcon(list, -1, CreateIcon(GetModuleHandleA(NULL), 16, 16, 1, 1, and_bits, xor_bits)));
        line("list", (DWORD)SendMessageA(tab, TCM_SETIMAGELIST_, 0, (LPARAM)list));
    }
    for (i = 0; i < 3; i++) {
        TCITEM item = {0};
        item.mask = 3;
        item.image = i == 1 ? -1 : 0;
        item.text = names[i];
        line("insert", (DWORD)SendMessageA(tab, TCM_INSERTITEMA_, (WPARAM)i, (LPARAM)&item));
    }
    for (i = 0; i < 3; i++) {
        RECT r;
        SendMessageA(tab, TCM_GETITEMRECT_, (WPARAM)i, (LPARAM)&r);
        rect("item", &r);
    }
    {
        RECT r;
        r.left = 0;
        r.top = 0;
        r.right = WIDTH;
        r.bottom = HEIGHT;
        SendMessageA(tab, TCM_ADJUSTRECT_, 0, (LPARAM)&r);
        rect("adjust", &r);
    }
    header.size = sizeof header;
    header.width = WIDTH;
    header.height = -HEIGHT;
    header.planes = 1;
    header.bit_count = 32;
    dc = CreateCompatibleDC(NULL);
    bitmap = CreateDIBSection(dc, &header, 0, &bits, NULL, 0);
    pixels = (DWORD *)bits;
    SelectObject(dc, bitmap);
    paint("first", tab, dc);
    SendMessageA(tab, TCM_SETCURSEL_, 1, 0);
    paint("second", tab, dc);
    SendMessageA(tab, TCM_SETCURSEL_, 2, 0);
    paint("third", tab, dc);
    /* 使えないタブ (ウィザードのシートのひな形のタブは WS_DISABLED を持つ) */
    EnableWindow(tab, FALSE);
    paint("disabled", tab, dc);
    /* 見出しより低いタブ (ウィザードのシートのタブは高さ 5) */
    EnableWindow(tab, TRUE);
    MoveWindow(tab, 0, 0, WIDTH, 5, FALSE);
    paint("short", tab, dc);
    put("tabicon: end\r\n");
    ExitProcess(42);
}
