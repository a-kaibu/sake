/*
 * ウィンドウの DC の論理パレット (gdi32 の SelectPalette・RealizePalette と PALETTEINDEX の色):
 *
 * - 見せた重なるウィンドウの GetDC と GetWindowDC で、4 色のパレットを選び、返る前のパレットが標準のパレットかと、
 *   RealizePalette の答えを書く。二度目の選びは選んだパレットを返すかを書く。
 * - PALETTEINDEX の色のブラシと SetPixel で塗り、GetPixel の色を書く。
 * - DC を返して得直した DC の前のパレットが標準かを書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "input.h"
#include "paint.h"
#include "gdi.h"

typedef void *HPALETTE;
IMPORT HPALETTE WINAPI CreatePalette(const void *palette);
IMPORT HPALETTE WINAPI SelectPalette(HDC dc, HPALETTE palette, BOOL background);
IMPORT UINT WINAPI RealizePalette(HDC dc);
IMPORT HDC WINAPI GetWindowDC(HWND hwnd);

#define PALETTEINDEX(i) (0x01000000u | (i))
#define DEFAULT_PALETTE 15

static struct {
    unsigned short version;
    unsigned short count;
    DWORD entries[4];
} logical = { 0x300, 4, { 0x00000000u, 0x00332211u, 0x00605040u, 0x00ffffffu } };

static LRESULT WINAPI proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* dc に選んで塗り、client の DC から読む。(x, y) は塗る所の dc の座標、(cx, cy) は同じ所のクライアントの座標。 */
static void one(const char *name, HDC dc, HDC client, HPALETTE palette, int x, int y, int cx, int cy) {
    HGDIOBJ stock;
    HBRUSH brush;
    HGDIOBJ old;
    stock = GetStockObject(DEFAULT_PALETTE);
    put(name);
    put(":\r\n");
    line("select.stock", SelectPalette(dc, palette, FALSE) == stock);
    line("realize", RealizePalette(dc));
    line("select.again", SelectPalette(dc, palette, FALSE) == palette);
    brush = CreateSolidBrush(PALETTEINDEX(1));
    old = SelectObject(dc, brush);
    PatBlt(dc, x, y, 4, 4, PATCOPY);
    SelectObject(dc, old);
    DeleteObject(brush);
    line("brush", GetPixel(client, cx, cy));
    line("set", SetPixel(dc, x + 1, y + 1, PALETTEINDEX(2)));
    line("set.read", GetPixel(client, cx + 1, cy + 1));
    line("set.outside", SetPixel(dc, x + 2, y + 2, PALETTEINDEX(9)));
}

void entry(void) {
    WNDCLASSA wc;
    HWND window;
    HDC client;
    HDC dc;
    HPALETTE palette;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("winpal: start\r\n");
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeWinPal";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeWinPal", "winpal", 0x00cf0000u, 40, 50, 320, 200, NULL, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(window, 5);
    palette = CreatePalette(&logical);
    client = GetDC(window);
    one("client", client, client, palette, 10, 10, 10, 10);
    /* ウィンドウの DC の (8, 31) はクライアントの (0, 0) (guest/windc.golden)。 */
    dc = GetWindowDC(window);
    one("window", dc, client, palette, 8 + 30, 31 + 10, 30, 10);
    ReleaseDC(window, dc);
    dc = GetWindowDC(window);
    line("released.stock", SelectPalette(dc, palette, FALSE) == GetStockObject(DEFAULT_PALETTE));
    ReleaseDC(window, dc);
    ReleaseDC(window, client);
    DestroyWindow(window);
    DeleteObject(palette);
    put("winpal: exit\r\n");
    ExitProcess(42);
}
