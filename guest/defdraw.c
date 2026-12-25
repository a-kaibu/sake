/*
 * 既定の 1x1 のビットマップを選んだままの DC へ描く関数の、答え・最後のエラー・後の画素・現在の位置を読むゲスト。
 *
 * 後の画素は、その DC の GetPixel と、32 ビットの面へ写した画素と、別の新しい DC の GetPixel で読む。
 */
#include "textout.h"

IMPORT BOOL WINAPI TextOutA(HDC dc, int x, int y, const char *text, int count);
IMPORT BOOL WINAPI BitBlt(HDC dc, int x, int y, int width, int height, HDC source, int sx, int sy, DWORD rop);
IMPORT BOOL WINAPI Rectangle(HDC dc, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI LineTo(HDC dc, int x, int y);
IMPORT int WINAPI GetClipBox(HDC dc, RECT *box);

static HDC plain_dc;

static void after(void) {
    HDC fresh = CreateCompatibleDC(NULL);
    DWORD seen_now[3];
    POINT at;
    seen_now[0] = GetPixel(plain_dc, 0, 0);
    seen_now[1] = GetPixel(plain_dc, 1, 0);
    seen_now[2] = GetPixel(fresh, 0, 0);
    words(" pixels", seen_now, 3);
    DeleteDC(fresh);
    GetCurrentPositionEx(plain_dc, &at);
    words(" at", &at, 2);
}

#define TRIED(name, call) do { ANSWER(name, call); after(); } while (0)

static void texts(void) {
    static const RECT rect = {0, 0, 9, 9};
    static const WCHAR letter[] = {'A', 'b', 0};
    static const WORD glyph[] = {1, 2};
    TRIED("text.w", ExtTextOutW(plain_dc, 0, 0, 0, NULL, letter, 2, NULL));
    TRIED("text.w.up", ExtTextOutW(plain_dc, -3, -8, 0, NULL, letter, 2, NULL));
    TRIED("text.a", ExtTextOutA(plain_dc, -3, -8, 0, NULL, "Ab", 2, NULL));
    TRIED("text.rect", ExtTextOutW(plain_dc, 0, 0, 2, &rect, letter, 2, NULL));
    TRIED("text.rect.only", ExtTextOutW(plain_dc, 0, 0, 2, &rect, letter, 0, NULL));
    TRIED("text.glyphs", ExtTextOutW(plain_dc, 0, 0, 0x10, NULL, (const WCHAR *)glyph, 2, NULL));
    TRIED("text.out.a", TextOutA(plain_dc, 0, 0, "Ab", 2));
    TRIED("text.out.w", TextOutW(plain_dc, 0, 0, letter, 2));
    SetTextAlign(plain_dc, 1);
    TRIED("text.updated", TextOutW(plain_dc, 0, 0, letter, 2));
    SetTextAlign(plain_dc, 0);
    MoveToEx(plain_dc, 0, 0, NULL);
}

void entry(void) {
    RECT box;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readied();
    plain_dc = CreateCompatibleDC(NULL);
    put("# fresh\r\n");
    after();
    ANSWER("box", GetClipBox(plain_dc, &box));
    words(" box", &box, 4);
    TRIED("white", PatBlt(plain_dc, 0, 0, 1, 1, 0x00FF0062));
    TRIED("black", PatBlt(plain_dc, 0, 0, 1, 1, 0x00000042));
    TRIED("pixel.white", SetPixel(plain_dc, 0, 0, 0xFFFFFF));
    TRIED("pixel.outside", SetPixel(plain_dc, 1, 0, 0xFFFFFF));
    TRIED("rectangle", Rectangle(plain_dc, -2, -2, 5, 5));
    TRIED("line", LineTo(plain_dc, 5, 0));
    MoveToEx(plain_dc, 0, 0, NULL);
    TRIED("blit.into", BitBlt(plain_dc, 0, 0, 1, 1, dc, 0, 0, 0x00CC0020));
    ground();
    TRIED("blit.from", BitBlt(dc, 0, 0, 1, 1, plain_dc, 0, 0, 0x00CC0020));
    words(" copied", bits, 1);
    put("# text\r\n");
    texts();
    SetBkMode(plain_dc, 1);
    put("# text.clear\r\n");
    texts();
    put("# memory\r\n");
    SetBkMode(plain_dc, 2);
    SelectObject(plain_dc, CreateFontA(-20, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, "Kikizake 7e471000"));
    texts();
    DeleteDC(plain_dc);
    ExitProcess(42);
}
