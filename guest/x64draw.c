/*
 * x64 のアプリがメモリの DC へ呼ぶ GDI の描画と文字の関数の縦断シナリオ。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。描いた結果は画素の要約で、他は戻り値で書く。
 * 出力には、機械や実行で変わる値 (ハンドル、画面の大きさと色の深さ) を含めない。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef void *HDC, *HGDIOBJ, *HBITMAP, *HBRUSH, *HRGN, *HFONT;
typedef struct {
    LONG left, top, right, bottom;
} RECT;
typedef struct {
    LONG x, y;
} POINT;
typedef struct {
    LONG cx, cy;
} SIZE;
typedef struct {
    LONG height, width, escapement, orientation, weight;
    unsigned char italic, underline, strike_out, charset, out_precision, clip_precision, quality, pitch_and_family;
    WCHAR face[32];
} LOGFONTW;
typedef struct {
    LONG height, ascent, descent, internal_leading, external_leading, average_width, max_width, weight, overhang, aspect_x, aspect_y;
    WCHAR first_char, last_char, default_char, break_char;
    unsigned char italic, underlined, struck_out, pitch_and_family, charset;
} TEXTMETRICW;

IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT BOOL WINAPI DeleteDC(HDC dc);
IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, unsigned planes, unsigned bits, const void *data);
IMPORT HGDIOBJ WINAPI SelectObject(HDC dc, HGDIOBJ object);
IMPORT BOOL WINAPI DeleteObject(HGDIOBJ object);
IMPORT HGDIOBJ WINAPI GetStockObject(int which);
IMPORT HBRUSH WINAPI CreateSolidBrush(DWORD color);
IMPORT HBRUSH WINAPI CreateHatchBrush(int style, DWORD color);
IMPORT HBRUSH WINAPI CreatePatternBrush(HBITMAP bitmap);
IMPORT BOOL WINAPI SetBrushOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT DWORD WINAPI SetDCBrushColor(HDC dc, DWORD color);
IMPORT BOOL WINAPI PatBlt(HDC dc, int x, int y, int width, int height, DWORD rop);
IMPORT DWORD WINAPI GetPixel(HDC dc, int x, int y);
IMPORT BOOL WINAPI Ellipse(HDC dc, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI RoundRect(HDC dc, int left, int top, int right, int bottom, int width, int height);
IMPORT BOOL WINAPI Polygon(HDC dc, const POINT *points, int count);
IMPORT BOOL WINAPI Polyline(HDC dc, const POINT *points, int count);
IMPORT int WINAPI ExcludeClipRect(HDC dc, int left, int top, int right, int bottom);
IMPORT HRGN WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT int WINAPI GetClipRgn(HDC dc, HRGN region);
IMPORT int WINAPI SelectClipRgn(HDC dc, HRGN region);
IMPORT BOOL WINAPI BitBlt(HDC to, int x, int y, int width, int height, HDC from, int from_x, int from_y, DWORD rop);
IMPORT int WINAPI SetStretchBltMode(HDC dc, int mode);
IMPORT BOOL WINAPI StretchBlt(HDC to, int x, int y, int width, int height, HDC from, int from_x, int from_y, int from_width, int from_height, DWORD rop);
IMPORT BOOL WINAPI OffsetWindowOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT int WINAPI GetDeviceCaps(HDC dc, int index);
IMPORT HFONT WINAPI CreateFontW(int height, int width, int escapement, int orientation, int weight, DWORD italic, DWORD underline, DWORD strike_out, DWORD charset, DWORD out_precision, DWORD clip_precision, DWORD quality, DWORD pitch_and_family, const WCHAR *face);
IMPORT HFONT WINAPI CreateFontIndirectW(const LOGFONTW *font);
IMPORT DWORD WINAPI SetTextAlign(HDC dc, DWORD align);
IMPORT BOOL WINAPI ExtTextOutA(HDC dc, int x, int y, DWORD options, const RECT *rect, const char *text, DWORD length, const int *advances);
IMPORT BOOL WINAPI ExtTextOutW(HDC dc, int x, int y, DWORD options, const RECT *rect, const WCHAR *text, DWORD length, const int *advances);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, const char *text, int length, SIZE *size);
IMPORT BOOL WINAPI GetTextExtentPoint32W(HDC dc, const WCHAR *text, int length, SIZE *size);
IMPORT BOOL WINAPI GetTextExtentPointW(HDC dc, const WCHAR *text, int length, SIZE *size);
IMPORT BOOL WINAPI GetTextExtentExPointA(HDC dc, const char *text, int length, int max, int *fit, int *widths, SIZE *size);
IMPORT BOOL WINAPI GetTextExtentExPointW(HDC dc, const WCHAR *text, int length, int max, int *fit, int *widths, SIZE *size);
IMPORT BOOL WINAPI GetTextMetricsW(HDC dc, TEXTMETRICW *metrics);

#define SIDE 48
#define PATCOPY 0x00F00021u
#define SRCCOPY 0x00CC0020u
#define WHITE 0x00ffffffu

static HDC dc;

/* 全部の画素の要約を書いて、白に戻す。 */
static void picture(const char *name) {
    DWORD sum = 2166136261u;
    int x, y;
    for (y = 0; y < SIDE; y++) {
        for (x = 0; x < SIDE; x++) {
            sum = (sum ^ GetPixel(dc, x, y)) * 16777619u;
        }
    }
    line(name, sum);
    SelectObject(dc, GetStockObject(0));
    PatBlt(dc, 0, 0, SIDE, SIDE, PATCOPY);
}

static void brushes(void) {
    static const unsigned short rows[8] = {0x55, 0xaa, 0x55, 0xaa, 0x0f, 0x0f, 0xf0, 0xf0};
    HBRUSH hatch = CreateHatchBrush(5, 0x00336699u);
    HBITMAP tile = CreateBitmap(8, 8, 1, 1, rows);
    HBRUSH pattern = CreatePatternBrush(tile);
    POINT old = {-1, -1};
    SelectObject(dc, hatch);
    PatBlt(dc, 0, 0, SIDE, SIDE, PATCOPY);
    picture("hatch");
    line("origin", SetBrushOrgEx(dc, 3, 1, &old));
    line("origin_old", (DWORD)(old.x * 256 + old.y));
    SelectObject(dc, pattern);
    PatBlt(dc, 0, 0, SIDE, SIDE, PATCOPY);
    picture("pattern");
    SetBrushOrgEx(dc, 0, 0, NULL);
    line("dc_brush", SetDCBrushColor(dc, 0x00804020u));
    SelectObject(dc, GetStockObject(18));
    PatBlt(dc, 4, 4, 30, 30, PATCOPY);
    picture("dc_fill");
    DeleteObject(hatch);
    DeleteObject(pattern);
    DeleteObject(tile);
}

static void shapes(void) {
    static const POINT star[5] = {{24, 2}, {38, 44}, {2, 18}, {46, 18}, {10, 44}};
    HBRUSH brush = CreateSolidBrush(0x0000c0ffu);
    SelectObject(dc, brush);
    line("ellipse", Ellipse(dc, 3, 5, 45, 40));
    picture("ellipse_pixels");
    SelectObject(dc, brush);
    line("round", RoundRect(dc, 2, 2, 46, 40, 16, 12));
    picture("round_pixels");
    SelectObject(dc, brush);
    line("polygon", Polygon(dc, star, 5));
    picture("polygon_pixels");
    line("polyline", Polyline(dc, star, 5));
    picture("polyline_pixels");
    DeleteObject(brush);
}

static void clipping(void) {
    HRGN region = CreateRectRgn(0, 0, 1, 1);
    line("unclipped", (DWORD)GetClipRgn(dc, region));
    line("exclude", (DWORD)ExcludeClipRect(dc, 10, 10, 30, 30));
    line("clipped", (DWORD)GetClipRgn(dc, region));
    SelectObject(dc, GetStockObject(4));
    PatBlt(dc, 0, 0, SIDE, SIDE, PATCOPY);
    SelectClipRgn(dc, NULL);
    picture("clip_pixels");
    DeleteObject(region);
}

static void copies(void) {
    HDC from = CreateCompatibleDC(NULL);
    HBITMAP bitmap = CreateBitmap(SIDE, SIDE, 1, 32, NULL);
    HGDIOBJ before = SelectObject(from, bitmap);
    POINT old = {-1, -1};
    PatBlt(from, 0, 0, SIDE, SIDE, 0x00FF0062u);
    SelectObject(from, GetStockObject(4));
    PatBlt(from, 0, 0, 8, 8, PATCOPY);
    line("blt", BitBlt(dc, 5, 7, 20, 20, from, 0, 0, SRCCOPY));
    picture("blt_pixels");
    line("stretch_mode", (DWORD)SetStretchBltMode(dc, 3));
    line("stretch", StretchBlt(dc, 1, 1, 46, 30, from, 0, 0, 16, 16, SRCCOPY));
    picture("stretch_pixels");
    line("offset", OffsetWindowOrgEx(dc, -6, -9, &old));
    line("offset_old", (DWORD)(old.x * 256 + old.y));
    SelectObject(dc, GetStockObject(4));
    PatBlt(dc, 0, 0, 5, 5, PATCOPY);
    OffsetWindowOrgEx(dc, 6, 9, NULL);
    picture("offset_pixels");
    SelectObject(from, before);
    DeleteObject(bitmap);
    DeleteDC(from);
}

static void size_line(const char *name, BOOL result, SIZE size) {
    line(name, ((DWORD)result << 28) | ((DWORD)size.cx << 8) | (DWORD)size.cy);
}

static void text(void) {
    static const WCHAR wide[5] = {'s', 'a', 'k', 'e', '!'};
    static const int advances[4] = {9, 9, 9, 9};
    static const WCHAR gothic[10] = {'M', 'S', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0};
    LOGFONTW described = {0};
    TEXTMETRICW metrics = {0};
    SIZE size = {0, 0};
    int widths[5] = {0};
    int fit = 0;
    HFONT made, copied;
    described.height = -12;
    described.weight = 700;
    made = CreateFontW(-14, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, gothic);
    copied = CreateFontIndirectW(&described);
    line("fonts", (made != NULL) + (copied != NULL));
    line("dpi", (DWORD)GetDeviceCaps(dc, 88));
    line("planes", (DWORD)GetDeviceCaps(dc, 14));
    line("metrics", GetTextMetricsW(dc, &metrics));
    line("heights", ((DWORD)metrics.height << 16) | ((DWORD)metrics.ascent << 8) | (DWORD)metrics.descent);
    line("widths", ((DWORD)metrics.average_width << 8) | (DWORD)metrics.max_width);
    size_line("extent_a", GetTextExtentPoint32A(dc, "sake!", 5, &size), size);
    size_line("extent_w", GetTextExtentPoint32W(dc, wide, 5, &size), size);
    size_line("extent_old", GetTextExtentPointW(dc, wide, 3, &size), size);
    size_line("fit_a", GetTextExtentExPointA(dc, "sake!", 5, 20, &fit, widths, &size), size);
    line("fit_a_count", ((DWORD)fit << 8) | (DWORD)widths[1]);
    fit = 0;
    size_line("fit_w", GetTextExtentExPointW(dc, wide, 5, 20, &fit, widths, &size), size);
    line("fit_w_count", ((DWORD)fit << 8) | (DWORD)widths[2]);
    SelectObject(dc, made);
    line("out_a", ExtTextOutA(dc, 2, 2, 0, NULL, "sake!", 5, NULL));
    line("out_w", ExtTextOutW(dc, 2, 20, 0, NULL, wide, 4, advances));
    line("align", SetTextAlign(dc, 2));
    ExtTextOutA(dc, 46, 36, 0, NULL, "end", 3, NULL);
    SetTextAlign(dc, 0);
    picture("text_pixels");
    DeleteObject(made);
    DeleteObject(copied);
}

void entry(void) {
    HBITMAP canvas;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    canvas = CreateBitmap(SIDE, SIDE, 1, 32, NULL);
    SelectObject(dc, canvas);
    PatBlt(dc, 0, 0, SIDE, SIDE, PATCOPY);
    brushes();
    shapes();
    clipping();
    copies();
    text();
    DeleteDC(dc);
    DeleteObject(canvas);
    ExitProcess(42);
}
