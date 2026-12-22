/*
 * 中空のブラシ (NULL_BRUSH) で塗る縦断シナリオ (user32 の FillRect と gdi32 の PatBlt・BitBlt)。体験版 9ecf の VCL は、塗らない形の
 * ブラシ (bsClear) でクライアントを FillRect する。
 *
 * 32 ビットの DIB に中空のブラシで、FillRect と、三項の ROP の 256 個の番号の BitBlt と、転送元の無い PatBlt を行い、答えと最後のエラーと
 * 先頭の画素を書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "gdi.h"

#define NULL_BRUSH 5
#define MARK 1234u
#define TARGET 0x00336699u
#define SOURCE 0x000F55AAu

static BITMAPINFO256 info;

static DWORD *dib(HDC dc) {
    DWORD *bits = NULL;
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = 4;
    info.header.height = -2;
    info.header.planes = 1;
    info.header.bit_count = 32;
    SelectObject(dc, CreateDIBSection(NULL, &info, 0, (void **)&bits, NULL, 0));
    return bits;
}

static void fill(DWORD *bits, DWORD value) {
    int i;
    for (i = 0; i < 8; i++) {
        bits[i] = value;
    }
}

static void answer(const char *name, DWORD result, const DWORD *bits) {
    DWORD error = GetLastError();
    put(name);
    put(" result=");
    put_hex(result);
    put(" error=");
    put_hex(error);
    put(" pixel=");
    put_hex(bits[0]);
    put("\r\n");
}

void entry(void) {
    HDC dc;
    HDC source_dc;
    DWORD *bits;
    DWORD *source;
    HBRUSH hollow;
    RECT rect = {0, 0, 4, 2};
    RECT nothing = {2, 1, 2, 1};
    DWORD code;
    BOOL result;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("hollowfill: start\r\n");
    dc = CreateCompatibleDC(NULL);
    source_dc = CreateCompatibleDC(NULL);
    bits = dib(dc);
    source = dib(source_dc);
    fill(source, SOURCE);
    hollow = (HBRUSH)GetStockObject(NULL_BRUSH);
    fill(bits, TARGET);
    SetLastError(MARK);
    result = FillRect(dc, &rect, hollow);
    answer("fill", (DWORD)result, bits);
    SetLastError(MARK);
    result = FillRect(dc, &nothing, hollow);
    answer("fill.empty", (DWORD)result, bits);
    SelectObject(dc, hollow);
    for (code = 0; code < 256; code++) {
        fill(bits, TARGET);
        SetLastError(MARK);
        result = BitBlt(dc, 0, 0, 4, 2, source_dc, 0, 0, code << 16);
        put_hex(code);
        answer(" blt", (DWORD)result, bits);
        if (((code ^ (code >> 2)) & 0x33) == 0) {
            fill(bits, TARGET);
            SetLastError(MARK);
            result = PatBlt(dc, 0, 0, 4, 2, code << 16);
            put_hex(code);
            answer(" pat", (DWORD)result, bits);
        }
    }
    put("hollowfill: end\r\n");
    ExitProcess(42);
}
