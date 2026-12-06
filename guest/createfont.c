/*
 * CreateFontA の縦断シナリオ (gdi32)。NScripter の体験版は文字を描く前に CreateFontA でフォントを作る。
 *
 * 引数から作ったフォントを GetObjectA (大きさ 60) で読み戻し、名前の前の 28 バイトを 4 バイトずつと、名前を NUL まで
 * 16 進で書く。各行の前に最後のエラーを 1234 にし、答えと最後のエラーを書く:
 * - NScripter と同じ形 (高さ負、SHIFTJIS_CHARSET、CP932 の名前「ＭＳ ゴシック」)、ASCII の名前。
 * - BYTE の欄 (斜体・下線・取り消し線・文字集合・精度・品質・形) に 255 を超える値、高さ・幅・傾き・太さの大きな値と負の値。
 * - NULL の名前、空の名前、31・32・40 バイトの名前。
 * - 同じ引数から二度作ると別のハンドルか。
 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreateFontA(int height, int width, int escapement, int orientation, int weight, DWORD italic, DWORD underline, DWORD strike_out, DWORD char_set, DWORD out_precision, DWORD clip_precision, DWORD quality, DWORD pitch_and_family, LPCSTR face);

#define MARK 1234u

static unsigned char buffer[64];

static HGDIOBJ make(const char *name, int height, int width, int escapement, int orientation, int weight, DWORD italic, DWORD underline, DWORD strike_out, DWORD char_set, DWORD out_precision, DWORD clip_precision, DWORD quality, DWORD pitch_and_family, LPCSTR face) {
    HGDIOBJ font;
    DWORD error;
    int got;
    int i;
    SetLastError(MARK);
    font = CreateFontA(height, width, escapement, orientation, weight, italic, underline, strike_out, char_set, out_precision, clip_precision, quality, pitch_and_family, face);
    error = GetLastError();
    put(name);
    put(" ok=");
    put_hex(font != NULL);
    put(" error=");
    put_hex(error);
    put("\r\n");
    if (font == NULL) {
        return font;
    }
    for (i = 0; i < 64; i++) {
        buffer[i] = 0xEE;
    }
    got = GetObjectA(font, 60, buffer);
    put("  got=");
    put_hex((DWORD)got);
    put(" words:");
    for (i = 0; i < 28; i += 4) {
        put(" ");
        put_hex((DWORD)buffer[i] | (DWORD)buffer[i + 1] << 8 | (DWORD)buffer[i + 2] << 16 | (DWORD)buffer[i + 3] << 24);
    }
    put("\r\n  face:");
    for (i = 28; i < 60 && buffer[i] != 0; i++) {
        put(" ");
        put_hex((DWORD)buffer[i]);
    }
    put(i < 60 ? " nul" : " cut");
    put("\r\n");
    return font;
}

void entry(void) {
    HGDIOBJ one;
    HGDIOBJ two;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    make("nscripter", -16, 0, 0, 0, 400, 0, 0, 0, 128, 0, 0, 0, 0x31, "\x82\x6c\x82\x72\x20\x83\x53\x83\x56\x83\x62\x83\x4e");
    make("ascii", 20, 8, 0, 0, 700, 1, 1, 1, 0, 3, 2, 4, 0x22, "Courier New");
    make("wide", 0x7FFFFFFF, -5, 3600, -1, 1001, 0x1FF, 0x102, 0xFFFFFFFFu, 0x180, 0x1234, 0x1FF, 0x105, 0x2FF, "Arial");
    make("negative", -0x7FFFFFFF, 0x7FFFFFFF, -900, 900, -1, 2, 0x80, 0xFF, 255, 0xFF, 0xFF, 0xFF, 0xFF, "Arial");
    make("nullface", 12, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, NULL);
    make("emptyface", 12, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, "");
    make("face31", 12, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, "ABCDEFGHIJKLMNOPQRSTUVWXYZabcde");
    make("face32", 12, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdef");
    make("face40", 12, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmn");
    one = make("same.one", -16, 0, 0, 0, 400, 0, 0, 0, 128, 0, 0, 0, 0x31, "Arial");
    two = make("same.two", -16, 0, 0, 0, 400, 0, 0, 0, 128, 0, 0, 0, 0x31, "Arial");
    line("same.distinct", one != two);
    line("delete.one", (DWORD)DeleteObject(one));
    line("delete.two", (DWORD)DeleteObject(two));
    put("createfont: exit\r\n");
    ExitProcess(42);
}
