/*
 * メモリ DC の長さ 0 の TextOutA。Windows 実機の計測は CI run 50461926584 (windows job
 * 155703246329) の scope 1–3。新しい DC/DIB を各回に使い、画素・現在の位置・フォント・最後の
 * エラーを照合する。空でない文字列のクリップや描画は含めない。
 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI GetCurrentObject(HDC dc, UINT type);
IMPORT HGDIOBJ WINAPI CreateFontA(int height, int width, int esc, int orientation,
    int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset,
    DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT BOOL WINAPI TextOutA(HDC dc, int x, int y, const char *s, int count);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI GetCurrentPositionEx(HDC dc, POINT *pos);
IMPORT UINT WINAPI SetTextAlign(HDC dc, UINT align);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);

enum { W = 8, H = 6, SYSTEM_FONT = 13, DEFAULT_GUI_FONT = 17, OBJ_FONT = 6 };
#define MARK 1234u

static const BITMAPINFOHEADER info = {
    sizeof(BITMAPINFOHEADER), W, -H, 1, 32, BI_RGB, W * H * 4, 0, 0, 0, 0
};
static const char sample[] = "ABab";

static DWORD pattern(unsigned i) {
    return (0x00081420u + 0x00000101u * i) & 0x00FFFFFFu;
}

static void seed(volatile DWORD *p) {
    unsigned i;
    for (i = 0; i < W * H; ++i) p[i] = pattern(i);
}

static DWORD changed(const volatile DWORD *p) {
    unsigned i;
    DWORD n = 0;
    for (i = 0; i < W * H; ++i) if (p[i] != pattern(i)) ++n;
    return n;
}

static void row(const char *prefix, const char *key, DWORD value) {
    put(prefix);
    put(".");
    line(key, value);
}

static int check_zero(DWORD scope, const char *prefix) {
    int is_gui = scope == 2;
    int stock = is_gui ? DEFAULT_GUI_FONT : SYSTEM_FONT;
    HDC dc = CreateCompatibleDC(NULL);
    LPVOID bits = NULL;
    HBITMAP bitmap = CreateDIBSection(NULL, &info, DIB_RGB_COLORS, &bits, NULL, 0);
    HGDIOBJ saved_bitmap, saved_brush, system, chosen;
    volatile DWORD *pixels = bits;
    POINT before = {0, 0}, after = {0, 0};
    BOOL ret;
    DWORD error, touched, same_font;

    if (!dc || !bitmap || !pixels) return 1;
    saved_bitmap = SelectObject(dc, bitmap);
    if (!saved_bitmap) return 2;
    // 読んでいる DIB へ実際に 2 画素を書けることを確かめ、元の値へ戻す。
    saved_brush = SelectObject(dc, GetStockObject(WHITE_BRUSH));
    if (!saved_brush || !GdiFlush()) return 3;
    seed(pixels);
    if (!PatBlt(dc, 0, 0, 2, 1, PATCOPY) || !GdiFlush()) return 4;
    touched = changed(pixels);
    if (touched != 2 || (pixels[0] & 0x00FFFFFFu) != 0x00FFFFFFu ||
        (pixels[1] & 0x00FFFFFFu) != 0x00FFFFFFu) return 5;
    if (!SelectObject(dc, saved_brush) || !GdiFlush()) return 6;
    seed(pixels);
    row(prefix, "control.pixels", touched);

    system = GetStockObject(SYSTEM_FONT);
    chosen = GetStockObject(stock);
    if (!system || !chosen || GetCurrentObject(dc, OBJ_FONT) != system ||
        SelectObject(dc, chosen) != system) return 7;
    row(prefix, "font.stock", (DWORD)stock);

    if (scope == 3) {
        HGDIOBJ dead = CreateFontA(-16, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, "Arial");
        HGDIOBJ previous;
        if (!dead) return 8;
        SetLastError(MARK);
        ret = DeleteObject(dead);
        error = GetLastError();
        row(prefix, "delete.ret", (DWORD)ret);
        row(prefix, "delete.error", error);
        if (!ret) return 9;
        SetLastError(MARK);
        previous = SelectObject(dc, dead);
        error = GetLastError();
        row(prefix, "select_null", (DWORD)(previous == NULL));
        row(prefix, "select_error", error);
        if (previous) return 10;
    }
    if (!SetBkMode(dc, is_gui ? 1 : 2) ||
        SetTextAlign(dc, is_gui ? 1u : 0u) == 0xFFFFFFFFu ||
        !MoveToEx(dc, 2, 4, NULL) || !GetCurrentPositionEx(dc, &before) ||
        before.x != 2 || before.y != 4) return 11;

    SetLastError(MARK);
    ret = TextOutA(NULL, 3, 2, sample, 4);
    error = GetLastError();
    row(prefix, "null.ret", (DWORD)ret);
    row(prefix, "null.error", error);
    if (ret != 0 || GetCurrentObject(dc, OBJ_FONT) != chosen ||
        !GdiFlush() || changed(pixels) != 0) return 12;

    SetLastError(MARK);
    ret = TextOutA(dc, 3, 2, is_gui ? NULL : sample, 0);
    error = GetLastError();
    if (!GdiFlush()) return 13;
    touched = changed(pixels);
    if (!GetCurrentPositionEx(dc, &after)) return 14;
    same_font = (DWORD)(GetCurrentObject(dc, OBJ_FONT) == chosen);
    row(prefix, "text.ret", (DWORD)ret);
    row(prefix, "text.error", error);
    row(prefix, "text.changed_pixels", touched);
    row(prefix, "text.same_position", (DWORD)(after.x == before.x && after.y == before.y));
    row(prefix, "text.same_font", same_font);

    if (SelectObject(dc, saved_bitmap) != bitmap || !DeleteDC(dc) || !DeleteObject(bitmap)) return 15;
    return 0;
}

void entry(void) {
    static const char *const names[] = {"system", "gui", "deleted"};
    unsigned i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof names / sizeof names[0]; ++i) {
        int step = check_zero(i + 1, names[i]);
        if (step != 0) {
            row(names[i], "fixture.error", (DWORD)step);
            ExitProcess(70);
            return;
        }
    }
    line("done", 1);
    ExitProcess(42);
}
