/*
 * Owned synthetic TextOutA observation, not a compatibility golden.
 * One process per SCOPE: SYSTEM_FONT zero, DEFAULT_GUI_FONT zero,
 * rejected deleted-font selection followed by zero, or nonempty SYSTEM_FONT
 * with an empty clip. All pixels are in a private top-down DIB.
 */
#include "out.h"
#include "gdi.h"

#ifndef SCOPE
#error SCOPE must be 1, 2, 3, or 4
#endif
#if SCOPE < 1 || SCOPE > 4
#error Unsupported SCOPE
#endif

IMPORT HGDIOBJ WINAPI GetCurrentObject(HDC dc, UINT type);
IMPORT HGDIOBJ WINAPI CreateFontA(int height, int width, int esc, int orientation,
    int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset,
    DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT BOOL WINAPI TextOutA(HDC dc, int x, int y, const char *s, int count);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI GetCurrentPositionEx(HDC dc, POINT *pos);
IMPORT UINT WINAPI SetTextAlign(HDC dc, UINT align);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);

enum { W = 8, H = 6, STOCK_SYSTEM_FONT = 13, STOCK_DEFAULT_GUI_FONT = 17, OBJ_FONT = 6 };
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

static void fail(DWORD step) {
    line("fixture.error", step);
    ExitProcess(70);
}

void entry(void) {
    const DWORD scope = SCOPE;
    const int stock = SCOPE == 2 ? STOCK_DEFAULT_GUI_FONT : STOCK_SYSTEM_FONT;
    const int count = SCOPE == 4 ? 1 : 0;
    const char *arg = SCOPE == 2 ? NULL : sample;
    HDC dc;
    HBITMAP bitmap;
    HGDIOBJ saved_bitmap, saved_brush, system_font, chosen;
    LPVOID bits = NULL;
    volatile DWORD *pixels;
    POINT before = {0, 0}, after = {0, 0};
    BOOL ret, flushed, got_after, dc_deleted, bitmap_deleted;
    DWORD error, changed_count, selected_after;
    int restored;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("probe", 1);
    line("scope", scope);

    dc = CreateCompatibleDC(NULL);
    bitmap = CreateDIBSection(NULL, &info, DIB_RGB_COLORS, &bits, NULL, 0);
    if (dc == NULL || bitmap == NULL || bits == NULL) { fail(1); return; }
    saved_bitmap = SelectObject(dc, bitmap);
    if (saved_bitmap == NULL) { fail(2); return; }
    pixels = bits;

    // Positive control: actually render two known pixels in this DIB, then restore the pattern.
    saved_brush = SelectObject(dc, GetStockObject(WHITE_BRUSH));
    if (saved_brush == NULL || !GdiFlush()) { fail(3); return; }
    seed(pixels);
    if (!PatBlt(dc, 0, 0, 2, 1, PATCOPY) || !GdiFlush()) { fail(4); return; }
    if ((pixels[0] & 0x00FFFFFFu) != 0x00FFFFFFu ||
        (pixels[1] & 0x00FFFFFFu) != 0x00FFFFFFu || changed(pixels) != 2) { fail(5); return; }
    if (SelectObject(dc, saved_brush) == NULL || !GdiFlush()) { fail(6); return; }
    seed(pixels);
    line("control.pixels", 2);

    system_font = GetStockObject(STOCK_SYSTEM_FONT);
    chosen = GetStockObject(stock);
    if (system_font == NULL || chosen == NULL ||
        GetCurrentObject(dc, OBJ_FONT) != system_font ||
        SelectObject(dc, chosen) != system_font) { fail(7); return; }
    line("font.stock", (DWORD)stock);

    if (scope == 3) {
        // Create and delete an ordinary logical font without selecting it or drawing its glyphs.
        HGDIOBJ dead = CreateFontA(-16, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, "Arial");
        if (dead == NULL) { fail(8); return; }
        SetLastError(MARK);
        ret = DeleteObject(dead);
        error = GetLastError();
        line("delete.ret", (DWORD)ret);
        line("delete.error", error);
        if (!ret) { fail(9); return; }
        SetLastError(MARK);
        HGDIOBJ prev = SelectObject(dc, dead);
        error = GetLastError();
        line("deleted.select_null", (DWORD)(prev == NULL));
        line("deleted.select_error", error);
        if (prev != NULL) { fail(10); return; }
    }

    if (!SetBkMode(dc, scope == 2 ? 1 : 2) ||
        SetTextAlign(dc, scope == 2 ? 1u : 0u) == 0xFFFFFFFFu ||
        !MoveToEx(dc, 2, 4, NULL) || !GetCurrentPositionEx(dc, &before) ||
        before.x != 2 || before.y != 4) { fail(11); return; }
    if (scope == 4) {
        int first = IntersectClipRect(dc, 0, 0, W, H);
        line("clip.seed", (DWORD)first);
        if (first != SIMPLEREGION && first != COMPLEXREGION) { fail(12); return; }
        int clip = IntersectClipRect(dc, 0, 0, 0, 0);
        line("clip.ret", (DWORD)clip);
        if (clip != NULLREGION) { fail(12); return; }
    }

    SetLastError(MARK);
    ret = TextOutA(NULL, 3, 2, sample, 4);
    error = GetLastError();
    line("null.ret", (DWORD)ret);
    line("null.error", error);
    if (ret != 0 || GetCurrentObject(dc, OBJ_FONT) != chosen ||
        !GdiFlush() || changed(pixels) != 0) { fail(13); return; }
    line("ready", 1);

    SetLastError(MARK);
    ret = TextOutA(dc, 3, 2, arg, count);
    error = GetLastError(); // Capture before any subsequent Win32 call or report output.
    flushed = GdiFlush();
    if (!flushed) { fail(14); return; }
    changed_count = changed(pixels);
    got_after = GetCurrentPositionEx(dc, &after);
    if (!got_after) { fail(15); return; }
    selected_after = (DWORD)(GetCurrentObject(dc, OBJ_FONT) == chosen);
    line("text.ret", (DWORD)ret);
    line("text.error", error);
    line("text.changed_pixels", changed_count);
    line("text.same_position", (DWORD)(after.x == before.x && after.y == before.y));
    line("text.same_font", selected_after);

    restored = SelectObject(dc, saved_bitmap) == bitmap;
    dc_deleted = DeleteDC(dc);
    bitmap_deleted = DeleteObject(bitmap);
    if (!restored || !dc_deleted || !bitmap_deleted) { fail(16); return; }
    line("done", 1);
    ExitProcess(42);
}
