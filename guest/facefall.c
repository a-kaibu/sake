/*
 * 機械に無い書体の名前の代わりの面 (gdi32 の CreateFontIndirectA・GetTextFaceA・GetTextMetricsA・GetTextExtentPoint32A)。
 * 体験版 b502b06fe9f1 (QLIE) は、元のソースで壊れた名前「MS ????」 (文字集合 SHIFTJIS_CHARSET、高さ -12) を選び、
 * "0" の大きさでフォームの寸法を決める。名前・ピッチと家族・文字集合・高さの組で、選ばれた面の名前と寸法を書く。
 */
#include "out.h"
#include "gdi.h"

typedef struct {
    LONG height;
    LONG width;
    LONG escapement;
    LONG orientation;
    LONG weight;
    unsigned char italic;
    unsigned char underline;
    unsigned char strike;
    unsigned char charset;
    unsigned char out_precision;
    unsigned char clip_precision;
    unsigned char quality;
    unsigned char pitch_and_family;
    char face[32];
} LOGFONTA;

IMPORT HGDIOBJ WINAPI CreateFontIndirectA(const LOGFONTA *font);
IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT HGDIOBJ WINAPI SelectObject(HDC dc, HGDIOBJ obj);
IMPORT int WINAPI GetTextFaceA(HDC dc, int size, char *face);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, void *metrics);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, const char *text, int len, void *size);
IMPORT BOOL WINAPI DeleteObject(HGDIOBJ obj);

static void measure(HDC dc, const char *name, unsigned charset, unsigned pitch, int height) {
    LOGFONTA want = {0};
    HGDIOBJ font;
    HGDIOBJ old;
    char got[64];
    unsigned char tm[56];
    DWORD size[2];
    int i;
    want.height = height;
    want.weight = 400;
    want.charset = (unsigned char)charset;
    want.pitch_and_family = (unsigned char)pitch;
    for (i = 0; name[i] != 0; i++) {
        want.face[i] = name[i];
    }
    font = CreateFontIndirectA(&want);
    old = SelectObject(dc, font);
    put("name=");
    put(name);
    put(" charset=");
    put_hex(charset);
    put(" pitch=");
    put_hex(pitch);
    put(" height=");
    put_hex((DWORD)height);
    put("\r\n  face=");
    for (i = 0; i < 64; i++) {
        got[i] = 0;
    }
    i = GetTextFaceA(dc, 64, got);
    put(got);
    put(" ");
    put_hex((DWORD)i);
    GetTextMetricsA(dc, tm);
    put(" tm=");
    for (i = 0; i < 8; i++) {
        put_hex(((const DWORD *)(const void *)tm)[i]);
        put(" ");
    }
    for (i = 44; i < 53; i++) {
        put_hex(tm[i]);
        put(" ");
    }
    GetTextExtentPoint32A(dc, "0", 1, size);
    put("zero=");
    put_hex(size[0]);
    put(",");
    put_hex(size[1]);
    GetTextExtentPoint32A(dc, "MillWg", 6, size);
    put(" letters=");
    put_hex(size[0]);
    put("\r\n");
    SelectObject(dc, old);
    DeleteObject(font);
}

void entry(void) {
    static const char *const names[] = {"MS ????", "Sake No Such Face", ""};
    static const unsigned char pitches[] = {0x00, 0x01, 0x02, 0x20, 0x21, 0x22, 0x30, 0x31, 0x32, 0x40, 0x41, 0x42, 0x50, 0x51, 0x52};
    /* 機械に有る面を、英語・日本語の綴りと大文字と小文字の違う綴りで選ぶ。 */
    static const char *const known[] = {
        "MS PGothic", "MS Gothic", "MS UI Gothic", "\x82\x6c\x82\x72\x20\x82\x6f\x83\x53\x83\x56\x83\x62\x83\x4e",
        "\x82\x6c\x82\x72\x20\x83\x53\x83\x56\x83\x62\x83\x4e", "ms pgothic",
    };
    static const unsigned char charsets[] = {0x00, 0x01, 0x80};
    static const int heights[] = {-9, -11, -12, -13, -16, -24, 12, 16};
    HDC dc;
    int n;
    int p;
    int h;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("facefall: start\r\n");
    dc = CreateCompatibleDC(NULL);
    for (n = 0; n < 3; n++) {
        for (p = 0; p < 15; p++) {
            measure(dc, names[n], 0x80, pitches[p], -12);
        }
    }
    for (h = 0; h < 8; h++) {
        measure(dc, names[0], 0x80, 0, heights[h]);
    }
    for (n = 0; n < 6; n++) {
        for (p = 0; p < 3; p++) {
            measure(dc, known[n], charsets[p], 0, -12);
        }
    }
    put("facefall: exit\r\n");
    ExitProcess(42);
}
