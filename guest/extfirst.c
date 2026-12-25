/*
 * 字の並びの大きさを測る関数が最後のエラーを 0 にするのはいつか (gdi32 の GetTextExtentPointA・GetTextExtentPoint32A と、user32 の
 * DrawTextW)。体験版 c02c の Inno Setup の子 trial.tmp が使う "MS Sans Serif" と "ＭＳ Ｐゴシック" を比べる。
 *
 * 日本語版 Windows の "MS Sans Serif" は、ASCII だけの並びをプロセスで初めて測ると 0 にし、後は変えない。各呼び出しの前に最後の
 * エラーを 1234 にし、答え・幅・高さ・エラーを書く。
 */
#include "paint.h"
#include "out.h"

typedef struct {
    LONG cx;
    LONG cy;
} SIZE;

IMPORT HGDIOBJ WINAPI CreateFontIndirectA(const void *font);
IMPORT BOOL WINAPI GetTextExtentPointA(HDC dc, LPCSTR text, int count, SIZE *size);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, LPCSTR text, int count, SIZE *size);
IMPORT int WINAPI DrawTextW(HDC dc, const unsigned short *text, int count, RECT *rect, UINT flags);

#define MARK 1234u

static void result(const char *name, DWORD got, const SIZE *size) {
    DWORD error = GetLastError();
    put(name);
    put_hex(got);
    put(" ");
    put_hex((DWORD)size->cx);
    put(" ");
    put_hex((DWORD)size->cy);
    put(" ");
    put_hex(error);
    put("\r\n");
}

static void extent(HDC dc, const char *name, const char *text, int count) {
    SIZE size = {-1, -1};
    DWORD got;
    SetLastError(MARK);
    got = (DWORD)GetTextExtentPointA(dc, text, count, &size);
    result(name, got, &size);
}

static void extent32(HDC dc, const char *name, const char *text, int count) {
    SIZE size = {-1, -1};
    DWORD got;
    SetLastError(MARK);
    got = (DWORD)GetTextExtentPoint32A(dc, text, count, &size);
    result(name, got, &size);
}

static void draw(HDC dc, const char *name, const unsigned short *text, int count) {
    RECT rect = {0, 0, 0, 0};
    SIZE size;
    DWORD got;
    DWORD error;
    SetLastError(MARK);
    got = (DWORD)DrawTextW(dc, text, count, &rect, 0x540u);
    error = GetLastError();
    size.cx = rect.right;
    size.cy = rect.bottom;
    SetLastError(error);
    result(name, got, &size);
}

static HGDIOBJ font(const char *face, int height) {
    unsigned char logfont[60];
    int i;
    for (i = 0; i < 60; i++) {
        logfont[i] = 0;
    }
    *(LONG *)&logfont[0] = height;
    logfont[23] = 1;
    for (i = 0; face[i] != 0; i++) {
        logfont[28 + i] = (unsigned char)face[i];
    }
    return CreateFontIndirectA(logfont);
}

void entry(void) {
    static const char GOTHIC[] = "\x82\x6C\x82\x72 \x82\x6F\x83\x53\x83\x56\x83\x62\x83\x4E";
    static const char KANA[] = "\x83\x41";
    static const unsigned short WIDE[] = {'a'};
    HDC dc;
    HGDIOBJ sans;
    HGDIOBJ other;
    HGDIOBJ gothic;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = GetDC(NULL);
    sans = font("MS Sans Serif", -11);
    other = font("MS Sans Serif", -12);
    gothic = font(GOTHIC, -12);
    SelectObject(dc, sans);
    extent(dc, "a ", "a", 1);
    extent(dc, "b ", "b", 1);
    extent32(dc, "ab32 ", "ab", 2);
    extent(dc, "kana ", KANA, 2);
    extent(dc, "a ", "a", 1);
    draw(dc, "draw ", WIDE, 1);
    extent(dc, "a ", "a", 1);
    SelectObject(dc, other);
    extent32(dc, "other ", "a", 1);
    SelectObject(dc, gothic);
    extent(dc, "gothic ", "a", 1);
    SelectObject(dc, sans);
    extent(dc, "a ", "a", 1);
    ReleaseDC(NULL, dc);
    ExitProcess(42);
}
