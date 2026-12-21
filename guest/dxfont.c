/*
 * D3DX の書体 (D3DXCreateFont) が使う gdi32 と usp10 の縦断シナリオ。体験版 4907 は記憶の装置の文脈に Arial (高さ 14・太さ 400 と
 * 高さ 15・太さ 700) と「ＭＳ 明朝」を選び、GetFontLanguageInfo・GetTextMetricsW・ScriptGetFontProperties を問い、
 * ScriptGetProperties と ScriptRecordDigitSubstitution を一度ずつ呼ぶ。
 *
 * 書かれた構造体を全て書く。ScriptGetProperties の表は数と各欄を書く。
 */
#include "out.h"
#include "user.h"
#include "gdi.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT HGDIOBJ WINAPI CreateFontIndirectA(const void *font);
IMPORT int WINAPI SetMapMode(HDC dc, int mode);
IMPORT DWORD WINAPI GetFontLanguageInfo(HDC dc);
IMPORT BOOL WINAPI GetTextMetricsW(HDC dc, void *metrics);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, void *metrics);
IMPORT int WINAPI GetTextFaceA(HDC dc, int max, char *face);

typedef DWORD(WINAPI *PROPERTIES)(const DWORD ***table, int *count);
typedef DWORD(WINAPI *RECORDDIGITS)(DWORD locale, DWORD *digits);
typedef DWORD(WINAPI *FONTPROPERTIES)(HDC dc, void **cache, DWORD *properties);
typedef DWORD(WINAPI *FREECACHE)(void **cache);

#define MARK 1234u

static HANDLE usp10;

static void words(const char *name, DWORD answer, const DWORD *got, DWORD count) {
    DWORD i;
    put(name);
    put("=");
    put_hex(answer);
    put(" error=");
    put_hex(GetLastError());
    for (i = 0; i < count; i++) {
        put(i == 0 ? " " : ",");
        put_hex(got[i]);
    }
    put("\r\n");
}

static void font(const char *name, const char *face, LONG height, LONG weight, DWORD charset, DWORD quality, DWORD pitch) {
    unsigned char record[60];
    DWORD got[16];
    char chosen[40];
    void *cache = NULL;
    HDC dc = CreateCompatibleDC(NULL);
    HGDIOBJ made;
    int i;
    for (i = 0; i < 60; i++) {
        record[i] = 0;
    }
    *(LONG *)&record[0] = height;
    *(LONG *)&record[16] = weight;
    record[23] = (unsigned char)charset;
    record[26] = (unsigned char)quality;
    record[27] = (unsigned char)pitch;
    for (i = 0; face[i] != 0; i++) {
        record[28 + i] = (unsigned char)face[i];
    }
    put(name);
    put("\r\n");
    line(" map", (DWORD)SetMapMode(dc, 1));
    made = CreateFontIndirectA(record);
    SelectObject(dc, made);
    SetLastError(MARK);
    line(" language", GetFontLanguageInfo(dc));
    line(" language.error", GetLastError());
    for (i = 0; i < 16; i++) {
        got[i] = 0xCCCCCCCCu;
    }
    SetLastError(MARK);
    words(" metrics.w", (DWORD)GetTextMetricsW(dc, got), got, 15);
    for (i = 0; i < 16; i++) {
        got[i] = 0xCCCCCCCCu;
    }
    SetLastError(MARK);
    words(" metrics.a", (DWORD)GetTextMetricsA(dc, got), got, 14);
    line(" face", (DWORD)GetTextFaceA(dc, sizeof chosen, chosen));
    got[0] = 16;
    got[1] = got[2] = got[3] = 0xCCCCCCCCu;
    SetLastError(MARK);
    {
        DWORD answer = ((FONTPROPERTIES)GetProcAddress(usp10, "ScriptGetFontProperties"))(dc, &cache, got);
        words(" properties", answer, got, 4);
    }
    line(" cache", (DWORD)(cache != NULL));
    got[0] = 12;
    SetLastError(MARK);
    {
        DWORD answer = ((FONTPROPERTIES)GetProcAddress(usp10, "ScriptGetFontProperties"))(dc, &cache, got);
        words(" properties.short", answer, got, 4);
    }
    got[0] = 16;
    got[1] = got[2] = got[3] = 0xCCCCCCCCu;
    SetLastError(MARK);
    {
        DWORD answer = ((FONTPROPERTIES)GetProcAddress(usp10, "ScriptGetFontProperties"))(NULL, &cache, got);
        words(" properties.nodc", answer, got, 4);
    }
    SetLastError(MARK);
    line(" free", ((FREECACHE)GetProcAddress(usp10, "ScriptFreeCache"))(&cache));
    line(" free.cache", (DWORD)(cache != NULL));
    line(" free.again", ((FREECACHE)GetProcAddress(usp10, "ScriptFreeCache"))(&cache));
    line(" free.error", GetLastError());
    DeleteDC(dc);
    DeleteObject(made);
}

void entry(void) {
    const DWORD **table = NULL;
    const DWORD **again = NULL;
    DWORD digits[2];
    DWORD answer;
    int count = 0, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dxfont: start\r\n");
    line("import", (DWORD)(GetModuleHandleA("user32.dll") != NULL && DefWindowProcA(NULL, 0, 0, 0) == 0));
    usp10 = LoadLibraryA("usp10.dll");
    line("usp10", (DWORD)(usp10 != NULL));
    SetLastError(MARK);
    answer = ((PROPERTIES)GetProcAddress(usp10, "ScriptGetProperties"))(&table, &count);
    line("scripts", answer);
    line("scripts.error", GetLastError());
    line("scripts.count", (DWORD)count);
    for (i = 0; i < count; i++) {
        put(" ");
        put_hex(table[i][0]);
        put(",");
        put_hex(table[i][1]);
        put("\r\n");
    }
    line("scripts.again", ((PROPERTIES)GetProcAddress(usp10, "ScriptGetProperties"))(&again, NULL));
    line("scripts.same", (DWORD)(again == table));
    line("scripts.null", ((PROPERTIES)GetProcAddress(usp10, "ScriptGetProperties"))(NULL, NULL));
    for (i = 0; i < 3; i++) {
        static const DWORD locales[] = {0x400, 0x409, 0x411};
        digits[0] = digits[1] = 0xCCCCCCCCu;
        SetLastError(MARK);
        answer = ((RECORDDIGITS)GetProcAddress(usp10, "ScriptRecordDigitSubstitution"))(locales[i], digits);
        words("digits", answer, digits, 2);
    }
    SetLastError(MARK);
    line("digits.null", ((RECORDDIGITS)GetProcAddress(usp10, "ScriptRecordDigitSubstitution"))(0x400, NULL));
    font("arial14", "Arial", 14, 400, 1, 4, 0);
    font("arial15b", "Arial", 15, 700, 1, 4, 0);
    font("gothic", "MS Gothic", 16, 400, 1, 4, 0);
    font("missing", "Nosuch Sake Font", 16, 400, 1, 4, 0);
    put("dxfont: end\r\n");
    ExitProcess(42);
}
