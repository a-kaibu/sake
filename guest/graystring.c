/*
 * GrayStringA の画素と戻り値と LastError と、描画の関数へ渡る DC の状態。画像は 40x20 の DIB で、下地はマゼンタ。
 * '.' は下地、'#' は黒、'w' は白、'g' は 0x808080、'r' は赤、'?' はその他の色。
 */

#include "out.h"
#include "user.h"
#include "gdi.h"
#include "winlog.h"

typedef BOOL(CALLBACK *GRAYPROC)(HDC dc, LPARAM data, int count);
IMPORT BOOL WINAPI GrayStringA(HDC dc, HBRUSH brush, GRAYPROC func, LPARAM data, int count, int x, int y, int cx, int cy);
IMPORT BOOL WINAPI TextOutA(HDC dc, int x, int y, const char *text, int count);
IMPORT COLORREF WINAPI SetTextColor(HDC dc, COLORREF color);
IMPORT COLORREF WINAPI SetBkColor(HDC dc, COLORREF color);
IMPORT COLORREF WINAPI GetTextColor(HDC dc);
IMPORT COLORREF WINAPI GetBkColor(HDC dc);
IMPORT int WINAPI GetBkMode(HDC dc);
IMPORT int WINAPI GetClipBox(HDC dc, RECT *rect);
IMPORT HGDIOBJ WINAPI GetCurrentObject(HDC dc, UINT type);
IMPORT int WINAPI GetSystemMetrics(int index);

#define WIDE 40
#define HIGH 20

static DWORD *surface;
static HDC target;
static HGDIOBJ chosen_font;
static BOOL answer;
static int shape;
static const struct {
    DWORD size;
    int width, height;
    WORD planes, bits;
    DWORD rest[6];
} INFO = {40, WIDE, -HIGH, 1, 32, {0, 0, 0, 0, 0, 0}};

static const char TEXT[] = "Ag";

static BOOL CALLBACK draw(HDC dc, LPARAM data, int count) {
    BITMAP bitmap;
    RECT clip;
    int kind;
    put_value("  call same_dc", (DWORD)(dc == target));
    put_value(" data_is_text", (DWORD)(data == (LPARAM)TEXT));
    put_value(" count", (DWORD)count);
    put_value(" text", GetTextColor(dc));
    put_value(" bk", GetBkColor(dc));
    put_value(" mode", (DWORD)GetBkMode(dc));
    put_value(" same_font", (DWORD)(GetCurrentObject(dc, 6) == chosen_font));
    bitmap.width = bitmap.height = 0;
    bitmap.bits_pixel = 0;
    GetObjectA(GetCurrentObject(dc, 7), (int)sizeof(bitmap), &bitmap);
    put_value(" bitmap_w", (DWORD)bitmap.width);
    put_value(" h", (DWORD)bitmap.height);
    put_value(" bpp", (DWORD)bitmap.bits_pixel);
    kind = GetClipBox(dc, &clip);
    put_value(" region", (DWORD)kind);
    put_rect("", &clip);
    put("\r\n");
    if (shape == 0) {
        TextOutA(dc, 0, 0, TEXT, 2);
    } else if (shape == 1) {
        PatBlt(dc, 0, 0, 7, 5, 0x00000042u);
    }
    return answer;
}

static char letter(DWORD pixel) {
    switch (pixel & 0xFFFFFFu) {
    case 0xFF00FFu:
        return '.';
    case 0x000000u:
        return '#';
    case 0xFFFFFFu:
        return 'w';
    case 0x808080u:
        return 'g';
    case 0xFF0000u:
        return 'r';
    default:
        return '?';
    }
}

static void one(const char *name, HBRUSH brush, GRAYPROC func, int count, int x, int y, int cx, int cy) {
    char line[WIDE + 1];
    BOOL got;
    DWORD error;
    int column, row;
    for (row = 0; row < WIDE * HIGH; row++) {
        surface[row] = 0x00FF00FFu;
    }
    put(name);
    put("\r\n");
    SetLastError(1234);
    got = GrayStringA(target, brush, func, (LPARAM)TEXT, count, x, y, cx, cy);
    error = GetLastError();
    put_value("  r", (DWORD)got);
    put_value(" e", error);
    put_value(" text", GetTextColor(target));
    put_value(" bk", GetBkColor(target));
    put("\r\n");
    line[WIDE] = 0;
    for (row = 0; row < HIGH; row++) {
        for (column = 0; column < WIDE; column++) {
            line[column] = letter(surface[row * WIDE + column]);
        }
        put("  ");
        put(line);
        put("\r\n");
    }
}

void entry(void) {
    HBRUSH black, grey, red;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GetSystemMetrics(0);
    target = CreateCompatibleDC(NULL);
    SelectObject(target, CreateDIBSection(target, &INFO, 0, (LPVOID *)&surface, NULL, 0));
    chosen_font = GetCurrentObject(target, 6);
    black = (HBRUSH)GetStockObject(4);
    grey = CreateSolidBrush(0x00808080u);
    red = CreateSolidBrush(0x000000FFu);
    answer = TRUE;

    /* 最初の呼び出しで、何も描かない関数の下地と、描く面の大きさを見る。 */
    shape = 2;
    one("first-nothing", black, draw, 2, 2, 2, 5, 5);
    one("then-larger", black, draw, 2, 1, 1, 38, 19);
    one("then-smaller", black, draw, 2, 2, 2, 12, 10);
    shape = 0;

    one("null-brush", NULL, NULL, 0, 2, 2, 0, 0);
    one("black", black, NULL, 0, 2, 2, 0, 0);
    one("grey", grey, NULL, 0, 2, 2, 0, 0);
    one("red", red, NULL, 0, 3, 3, 0, 0);
    one("small", black, NULL, 0, 2, 2, 7, 6);
    one("wide", grey, NULL, 0, 1, 1, 30, 18);
    one("negative", black, NULL, 0, -3, -2, 0, 0);
    one("count1", black, NULL, 1, 2, 2, 0, 0);
    one("count-1", black, NULL, -1, 2, 2, 0, 0);
    SetTextColor(target, 0x000000FFu);
    SetBkColor(target, 0x00FF0000u);
    one("colors", grey, NULL, 0, 2, 2, 0, 0);
    one("call", black, draw, 2, 2, 2, 20, 16);
    one("call-zero", black, draw, 0, 2, 2, 20, 16);
    one("call-size0", black, draw, 2, 2, 2, 0, 0);
    one("call-count-1", black, draw, -1, 2, 2, 20, 16);
    shape = 1;
    answer = FALSE;
    one("call-false", black, draw, 2, 2, 2, 12, 10);
    one("call-false-1", black, draw, -1, 2, 2, 12, 10);
    one("call-false-1-red", red, draw, -1, 3, 2, 12, 10);
    answer = TRUE;
    one("call-true-1", grey, draw, -1, 2, 2, 12, 10);
    one("call-pat", grey, draw, 2, 3, 2, 12, 10);
    shape = 2;
    one("call-nothing", black, draw, 2, 2, 2, 12, 10);
    answer = FALSE;
    one("call-nothing-false-1", black, draw, -1, 2, 2, 12, 10);
    answer = TRUE;
    shape = 0;
    one("after-wide", grey, NULL, 0, 1, 1, 24, 18);
    one("after-small", grey, NULL, 0, 2, 2, 7, 6);
    one("after-again", grey, NULL, 0, 2, 2, 0, 0);
    one("odd-origin", black, NULL, 0, 3, 2, 0, 0);
    chosen_font = GetStockObject(12);
    SelectObject(target, chosen_font);
    one("ansi-var", black, NULL, 0, 2, 2, 0, 0);
    one("ansi-var-call", black, draw, 2, 2, 2, 0, 0);
    ExitProcess(42);
}
