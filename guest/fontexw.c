/*
 * ENUMLOGFONTEXDVW から論理フォントを作る CreateFontIndirectExW の答えと、作ったフォントで選んだ面を読むゲスト。
 */
#include "answer.h"
#include "gdi.h"

typedef unsigned short WCHAR;

/* ENUMLOGFONTEXDVW: LOGFONTW、全体の名前、形の名前、文字集合の名前、DESIGNVECTOR (印、軸の数、軸)。 */
typedef struct {
    LONG lead[7];
    WCHAR face[32];
    WCHAR full[64];
    WCHAR style[32];
    WCHAR script[32];
    DWORD reserved;
    DWORD axes;
    LONG values[16];
} FONT;

IMPORT HGDIOBJ WINAPI CreateFontIndirectExW(const FONT *font);
IMPORT int WINAPI GetTextFaceW(HDC dc, int size, WCHAR *face);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, void *out);
IMPORT DWORD WINAPI GetObjectType(HGDIOBJ object);

static FONT font;
static HDC dc;

static void name(WCHAR *to, const char *from) {
    int i;
    for (i = 0; from[i] != 0; i++) {
        to[i] = (WCHAR)from[i];
    }
    to[i] = 0;
}

static void made(const char *title) {
    static WCHAR face[32];
    static DWORD metrics[15];
    HGDIOBJ made, old;
    int i;
    put("# ");
    put(title);
    put("\r\n");
    SetLastError(MARK);
    made = CreateFontIndirectExW(&font);
    answered("made", made != NULL);
    if (made == NULL) {
        return;
    }
    ANSWER("type", GetObjectType(made));
    old = SelectObject(dc, made);
    for (i = 0; i < 32; i++) {
        face[i] = 0;
    }
    ANSWER("face", GetTextFaceW(dc, 32, face));
    words(" name", face, 8);
    for (i = 0; i < 15; i++) {
        metrics[i] = 0;
    }
    ANSWER("metrics", GetTextMetricsA(dc, metrics));
    words(" metrics", metrics, 14);
    SelectObject(dc, old);
    ANSWER("deleted", DeleteObject(made));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    font.lead[0] = -16;
    font.lead[4] = 400;
    font.lead[5] = (LONG)0x80000000;
    name(font.face, "MS Gothic");
    font.reserved = 0x08007664;
    made("gothic");
    name(font.full, "MS PGothic");
    name(font.style, "Bold");
    name(font.script, "Hebrew");
    made("other names");
    font.reserved = 0;
    made("no mark");
    font.reserved = 0x08007664;
    font.axes = 2;
    font.values[0] = 700;
    font.values[1] = 100;
    made("two axes");
    font.axes = 16;
    made("sixteen axes");
    font.axes = 17;
    made("too many axes");
    font.axes = 0;
    name(font.face, "MS PGothic");
    font.lead[0] = 24;
    font.lead[4] = 700;
    made("bold");
    ExitProcess(42);
}
