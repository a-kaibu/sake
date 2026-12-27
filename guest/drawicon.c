/*
 * DrawIcon と CopyIcon (user32)。
 *
 * 16x16 と 32x32 の白黒の面から CreateIcon で作ったアイコンと、LoadIconA の標準のアイコンを、CopyIcon して壊し、DrawIcon で
 * 40x40 のビットマップに描く。描いた後は、背景と違う画素の四隅の範囲・数・色の内訳を書く。
 */
#include "paint.h"
#include "out.h"

IMPORT BOOL WINAPI DrawIcon(HDC dc, int x, int y, HANDLE icon);
IMPORT HANDLE WINAPI CopyIcon(HANDLE icon);
IMPORT HANDLE WINAPI CreateIcon(HANDLE instance, int width, int height, BYTE planes, BYTE bits, const BYTE *and_bits, const BYTE *xor_bits);
IMPORT BOOL WINAPI DestroyIcon(HANDLE icon);
IMPORT HBITMAP WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);
IMPORT HANDLE WINAPI LoadIconA(HANDLE instance, LPCSTR name);

#define MARK 1234u
#define BACK 0x00808040u

static HDC memory;

static void row(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static void clear(void) {
    RECT all;
    HBRUSH brush = CreateSolidBrush(BACK);
    all.left = all.top = 0;
    all.right = all.bottom = 40;
    FillRect(memory, &all, brush);
    DeleteObject(brush);
    SetLastError(MARK);
}

static void look(void) {
    int x, y, left = 40, top = 40, right = 0, bottom = 0;
    DWORD white = 0, black = 0, other = 0;
    for (y = 0; y < 40; y++) {
        for (x = 0; x < 40; x++) {
            COLORREF color = GetPixel(memory, x, y);
            if (color == BACK) {
                continue;
            }
            if (x < left) left = x;
            if (y < top) top = y;
            if (x + 1 > right) right = x + 1;
            if (y + 1 > bottom) bottom = y + 1;
            if (color == 0x00FFFFFFu) {
                white++;
            } else if (color == 0) {
                black++;
            } else {
                other++;
            }
        }
    }
    line("  left", (DWORD)left);
    line("  top", (DWORD)top);
    line("  right", (DWORD)right);
    line("  bottom", (DWORD)bottom);
    line("  white", white);
    line("  black", black);
    line("  other", other);
    SetLastError(MARK);
}

static void draw(const char *name, HANDLE icon) {
    clear();
    row(name, (DWORD)DrawIcon(memory, 1, 2, icon));
    look();
}

void entry(void) {
    static BYTE and_small[32], xor_small[32], and_big[128], xor_big[128];
    HDC screen;
    HANDLE small, big, stock, copy;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("drawicon: start\r\n");
    for (i = 0; i < 16; i++) {
        /* 左半分は AND が 0 (塗る)、右半分は AND が 1。XOR は上半分の左を白にする。 */
        and_small[i * 2] = 0x00;
        and_small[i * 2 + 1] = 0xFF;
        xor_small[i * 2] = i < 8 ? 0xFF : 0x00;
        xor_small[i * 2 + 1] = 0x00;
    }
    for (i = 0; i < 32; i++) {
        and_big[i * 4] = and_big[i * 4 + 1] = 0x00;
        and_big[i * 4 + 2] = and_big[i * 4 + 3] = 0xFF;
        xor_big[i * 4] = xor_big[i * 4 + 1] = i < 16 ? 0xFF : 0x00;
    }
    screen = GetDC(NULL);
    memory = CreateCompatibleDC(NULL);
    SelectObject(memory, CreateCompatibleBitmap(screen, 40, 40));
    ReleaseDC(NULL, screen);
    small = CreateIcon(GetModuleHandleA(NULL), 16, 16, 1, 1, and_small, xor_small);
    big = CreateIcon(GetModuleHandleA(NULL), 32, 32, 1, 1, and_big, xor_big);
    stock = LoadIconA(NULL, (LPCSTR)32512);
    SetLastError(MARK);
    draw("big", big);
    draw("small", small);
    SetLastError(MARK);
    copy = CopyIcon(big);
    row("copy", copy != NULL);
    line("copy.same", copy == big);
    draw("copy.draw", copy);
    row("copy.destroy", (DWORD)DestroyIcon(copy));
    draw("copy.drawn_after_destroy", copy);
    draw("big.after_copy_destroy", big);
    SetLastError(MARK);
    copy = CopyIcon(stock);
    row("stock.copy", copy != NULL);
    line("stock.same", copy == stock);
    row("stock.destroy", (DWORD)DestroyIcon(copy));
    row("stock.destroy_again", (DWORD)DestroyIcon(copy));
    SetLastError(MARK);
    row("null.copy", CopyIcon(NULL) != NULL);
    row("destroyed.copy", CopyIcon(copy) != NULL);
    row("null.draw", (DWORD)DrawIcon(memory, 0, 0, NULL));
    row("null.dc", (DWORD)DrawIcon(NULL, 0, 0, big));
    put("drawicon: end\r\n");
    ExitProcess(42);
}
