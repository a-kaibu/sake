/*
 * 標準のフォント SYSTEM_FONT を選んだ DC の、寸法・文字の幅・文字列の長さ・描いた後の位置を、文字のコードページが 1252 のプロセスで読むゲスト。
 *
 * SYSTEM_FONT はコードページごとに別のフォントで、932 の答えは `gditext.c` が読む。
 */
#include "textout.h"

IMPORT BOOL WINAPI TextOutA(HDC dc, int x, int y, const char *text, int count);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, void *out);
IMPORT BOOL WINAPI GetTextMetricsW(HDC dc, void *out);
IMPORT BOOL WINAPI GetCharWidth32A(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetCharWidth32W(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetCharABCWidthsA(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetCharABCWidthsW(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, const char *text, int count, void *size);
IMPORT BOOL WINAPI GetTextExtentPoint32W(HDC dc, const WCHAR *text, int count, void *size);
IMPORT BOOL WINAPI GetTextExtentExPointA(HDC dc, const char *text, int count, int most, void *fit, void *steps, void *size);
IMPORT BOOL WINAPI GetTextExtentExPointW(HDC dc, const WCHAR *text, int count, int most, void *fit, void *steps, void *size);
IMPORT int WINAPI GetTextFaceW(HDC dc, int count, WCHAR *out);
IMPORT int WINAPI GetTextFaceA(HDC dc, int count, char *out);
IMPORT int WINAPI GetTextCharset(HDC dc);
IMPORT int WINAPI GetTextCharsetInfo(HDC dc, void *out, DWORD flags);

static const WCHAR LETTERS[] = {'A', 'b', 'i', ' ', 'W', 0xE9, 0};

/* 256 から 65535 までの文字の幅を、同じ幅の続く範囲ごとに書く。 */
static void beyond(void) {
    static DWORD room[256];
    DWORD run[3] = {256, 0, 0xEEEEEEEE};
    UINT page, i;
    for (page = 1; page < 256; page++) {
        const BOOL told = GetCharWidth32W(dc, page * 256, page * 256 + 255, room);
        for (i = 0; i < 256; i++) {
            const DWORD code = page * 256 + i, width = told ? room[i] : 0xFFFFFFFF;
            if (width != run[2] && code != 256) {
                words("beyond", run, 3);
                run[0] = code;
            }
            run[1] = code;
            run[2] = width;
        }
    }
    words("beyond", run, 3);
}

/* 文字の間隔 `extra` での、最大の幅ごとの収まる数と字ごとの幅。 */
static void spans(int extra) {
    static const int MOST[] = {-1, 0, 7, 20, 100};
    DWORD room[10];
    int i, k;
    words("# extra", &extra, 1);
    SetTextCharacterExtra(dc, extra);
    for (i = 0; i < 5; i++) {
        for (k = 0; k < 10; k++) room[k] = 0xEEEEEEEE;
        ANSWER("span.a", GetTextExtentExPointA(dc, "Abi W\xE9", 6, MOST[i], room, room + 1, room + 7));
        words(" out", room, 10);
        for (k = 0; k < 10; k++) room[k] = 0xEEEEEEEE;
        ANSWER("span.w", GetTextExtentExPointW(dc, LETTERS, 6, MOST[i], room, room + 1, room + 7));
        words(" out", room, 10);
    }
    room[0] = room[1] = 0xEEEEEEEE;
    ANSWER("extent.a", GetTextExtentPoint32A(dc, "Abi W\xE9", 6, room));
    words(" size", room, 2);
    room[0] = room[1] = 0xEEEEEEEE;
    ANSWER("extent.w", GetTextExtentPoint32W(dc, LETTERS, 6, room));
    words(" size", room, 2);
    SetTextCharacterExtra(dc, 0);
}

/* 文字の間隔 `extra` での、一文字ずつの長さと、つないだ文字列の長さ。間隔が 0 のとき、フォントに無い字は
 * 機械につないだ別のフォントの字で測られるので、間隔のあるときだけ全ての字を読む。 */
static void singles(int extra) {
    static DWORD row[16];
    static char all[256];
    DWORD size[2];
    int page, i;
    words("# single", &extra, 1);
    SetTextCharacterExtra(dc, extra);
    for (i = 0; i < 256; i++) all[i] = (char)i;
    for (page = 0; page < 16; page++) {
        if (extra == 0 && (page < 2 || page == 8 || page == 9)) {
            continue;
        }
        for (i = 0; i < 16; i++) {
            GetTextExtentPoint32A(dc, all + page * 16 + i, 1, size);
            row[i] = size[0];
        }
        words(" a", row, 16);
        for (i = 0; i < 16; i++) {
            const WCHAR letter = (WCHAR)(page * 16 + i);
            GetTextExtentPoint32W(dc, &letter, 1, size);
            row[i] = size[0];
        }
        words(" w", row, 16);
        GetTextExtentPoint32A(dc, all + page * 16, 16, size);
        words(" row", size, 2);
    }
    SetTextCharacterExtra(dc, 0);
}

static void widths(void) {
    static DWORD room[256];
    int i;
    for (i = 0; i < 256; i++) room[i] = 0xEEEEEEEE;
    ANSWER("widths.a", GetCharWidth32A(dc, 0, 255, room));
    for (i = 0; i < 256; i += 16) words(" row", room + i, 16);
    for (i = 0; i < 256; i++) room[i] = 0xEEEEEEEE;
    ANSWER("widths.w", GetCharWidth32W(dc, 0, 255, room));
    for (i = 0; i < 256; i += 16) words(" row", room + i, 16);
    for (i = 0; i < 6; i++) room[i] = 0xEEEEEEEE;
    ANSWER("abc.a", GetCharABCWidthsA(dc, 'A', 'B', room));
    words(" row", room, 6);
    for (i = 0; i < 6; i++) room[i] = 0xEEEEEEEE;
    ANSWER("abc.w", GetCharABCWidthsW(dc, 'A', 'B', room));
    words(" row", room, 6);
}

static void placed(const char *name, UINT align) {
    put(name);
    put("\r\n");
    SetTextAlign(dc, align);
    MoveToEx(dc, 40, 5, NULL);
    ANSWER("out.w", TextOutW(dc, 0, 0, LETTERS, 2));
    where();
    MoveToEx(dc, 40, 5, NULL);
    ANSWER("out.a", TextOutA(dc, 0, 0, "Ab", 2));
    where();
    SetTextAlign(dc, 0);
}

void entry(void) {
    static const int EXTRAS[] = {0, 1, -1, -3, -4, -5, -7, -8, -9, -13, -14, -15, -40};
    static DWORD room[32];
    char face[64];
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readied();
    for (i = 0; i < 32; i++) room[i] = 0xEEEEEEEE;
    ANSWER("metrics.a", GetTextMetricsA(dc, room));
    words(" out", room, 16);
    for (i = 0; i < 32; i++) room[i] = 0xEEEEEEEE;
    ANSWER("metrics.w", GetTextMetricsW(dc, room));
    words(" out", room, 16);
    ANSWER("face", GetTextFaceA(dc, 64, face));
    put(" ");
    put(face);
    put("\r\n");
    for (i = 0; i < 8; i++) room[i] = 0xEEEEEEEE;
    ANSWER("face.w", GetTextFaceW(dc, 16, (WCHAR *)room));
    words(" name", room, 8);
    ANSWER("face.long", GetTextFaceW(dc, 0, NULL));
    ANSWER("charset", GetTextCharset(dc));
    for (i = 0; i < 8; i++) room[i] = 0xEEEEEEEE;
    ANSWER("charset.info", GetTextCharsetInfo(dc, room, 0));
    words(" signature", room, 8);
    for (i = 0; i < 7; i++) {
        room[0] = room[1] = 0xEEEEEEEE;
        ANSWER("extent.a", GetTextExtentPoint32A(dc, "Abi W\xE9", i, room));
        words(" size", room, 2);
        room[0] = room[1] = 0xEEEEEEEE;
        ANSWER("extent.w", GetTextExtentPoint32W(dc, LETTERS, i, room));
        words(" size", room, 2);
    }
    spans(0);
    spans(3);
    spans(-2);
    spans(-20);
    for (i = 0; i < (int)(sizeof EXTRAS / sizeof EXTRAS[0]); i++) singles(EXTRAS[i]);
    widths();
    beyond();
    /* 描いた後の位置は、画素の残らない既定のビットマップの DC で読む。 */
    dc = CreateCompatibleDC(NULL);
    placed("# left", 1);
    placed("# right", 3);
    placed("# centre", 7);
    ExitProcess(42);
}
