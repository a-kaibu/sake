/* 一つの文字列をまとめて測る ScriptStringAnalyse と、その結果を読む関数の答えと、断る引数のゲスト。 */
#include "uspface.h"

#define GLYPHS 0x80
#define TEXTS 5
static const WCHAR LATIN[TEXTS][10] = {
    {'A', 'b', ' ', 'B', '-', 'C', 0}, {'A', 'A', ' ', ' ', 'B', ' ', 'A', 0}, {'A', 'B', 'b', 0}, {'A', '\n', 'B', '(', 'A', 0}, {'b', 0},
};
static const WCHAR KANA[TEXTS][10] = {
    {'A', 'b', ' ', 'B', '-', 'C', 0}, {'A', '1', ' ', 0x3042, 0xFF71, 0x4E9C, 0x3001, 'b', 0}, {0x3042, 0x3044, 0x3002, 0}, {'f', 'j', ' ', '2', '\n', 'V', 0}, {' ', 'i', ' ', 0},
};

static int measured(const WCHAR *text) {
    int len = 0;
    while (text[len]) {
        len++;
    }
    return len;
}

static void told(void *string, int len) {
    const DWORD *size = ScriptString_pSize(string);
    const DWORD *chars = ScriptString_pcOutChars(string);
    const BYTE *attributes = ScriptString_pLogAttr(string);
    int widths[12], i;
    for (i = 0; i < 12; i++) {
        widths[i] = -777;
    }
    if (size) {
        row((const int *)size, 2);
    }
    if (chars) {
        row((const int *)chars, 1);
    }
    ScriptStringGetLogicalWidths(string, widths);
    for (i = 0; i < 12 && widths[i] != -777; i++) {
        number(widths[i]);
        put(",");
    }
    for (i = 0; attributes && i < len; i++) {
        put(i ? "" : " ");
        digits(attributes[i], 1);
    }
    put("\r\n");
}

static void positions(void *string, int len) {
    int i;
    for (i = -1; i <= len + 1; i++) {
        int trailing;
        for (trailing = 0; trailing < 2; trailing++) {
            int x = -77;
            put(ScriptStringCPtoX(string, i, trailing, &x) == 0 ? "" : "!");
            number(x);
            put(trailing ? "," : "/");
        }
    }
    put(" ");
    for (i = -9; i < 150; i += 5) {
        int at = -77, trailing = -77;
        put(ScriptStringXtoCP(string, i, &at, &trailing) == 0 ? "" : "!");
        number(at);
        put(trailing ? "+" : ",");
    }
    put("\r\n");
}

static void strings(const struct shown *font) {
    static const DWORD FLAGS[] = {0, 0x4, 0x8, 0xC, 0x40, 0x4000000, 0x4000004, 0x4000008, 0x400000C, 0x1, 0x20, 0x1000, 0x10};
    const WCHAR(*texts)[10] = font->face[0] == 'M' ? KANA : LATIN;
    DWORD k;
    int t, w;
    for (t = 0; t < TEXTS; t++) {
        const int len = measured(texts[t]);
        for (k = 0; k < sizeof FLAGS / sizeof FLAGS[0]; k++) {
            for (w = 0; w < 200; w += w < 40 ? 19 : 61) {
                void *string = NULL;
                LONG hr;
                /* Kikizake に無い字 (LATIN の 4 番目) は、別の書体で描く頼みでは読まない。 */
                if (t == 3 && texts == LATIN && (FLAGS[k] == 0x20 || FLAGS[k] == 0x1000)) {
                    continue;
                }
                if ((FLAGS[k] & 0x400000C) == 0 && w != 19) {
                    continue;
                }
                hr = ScriptStringAnalyse(dc, texts[t], len, ROOM, -1, FLAGS[k] | GLYPHS, w, NULL, NULL, NULL, NULL, NULL, &string);
                number(t);
                put(" ");
                put_hex(FLAGS[k]);
                put(" ");
                number(w);
                put(" ");
                put_hex((DWORD)hr);
                put(" ");
                if (string) {
                    told(string, len);
                    if ((w == 38 || w == 0) && (FLAGS[k] == 4 || FLAGS[k] == 8 || FLAGS[k] == 0xC)) {
                        positions(string, len);
                    }
                    ScriptStringFree(&string);
                } else {
                    put("\r\n");
                }
            }
        }
    }
}

static void edges(void) {
    void *string = NULL;
    int x = -7, at = -7, trailing = -7;
    static const WCHAR *const text = LATIN[0];
    ANSWER("no.dc", ScriptStringAnalyse(NULL, text, 6, ROOM, -1, GLYPHS, 0, NULL, NULL, NULL, NULL, NULL, &string));
    put(string ? "made\r\n" : "none\r\n");
    ANSWER("no.text", ScriptStringAnalyse(dc, NULL, 6, ROOM, -1, GLYPHS, 0, NULL, NULL, NULL, NULL, NULL, &string));
    ANSWER("no.chars", ScriptStringAnalyse(dc, text, 0, ROOM, -1, GLYPHS, 0, NULL, NULL, NULL, NULL, NULL, &string));
    ANSWER("negative", ScriptStringAnalyse(dc, text, -1, ROOM, -1, GLYPHS, 0, NULL, NULL, NULL, NULL, NULL, &string));
    ANSWER("no.out", ScriptStringAnalyse(dc, text, 6, ROOM, -1, GLYPHS, 0, NULL, NULL, NULL, NULL, NULL, NULL));
    ANSWER("few.glyphs", ScriptStringAnalyse(dc, text, 6, 3, -1, GLYPHS, 0, NULL, NULL, NULL, NULL, NULL, &string));
    put(string ? "made\r\n" : "none\r\n");
    string = &string;
    ANSWER("no.dc.again", ScriptStringAnalyse(NULL, text, 6, ROOM, -1, GLYPHS, 0, NULL, NULL, NULL, NULL, NULL, &string));
    put(string ? "kept\r\n" : "none\r\n");
    string = &string;
    ANSWER("no.text.again", ScriptStringAnalyse(dc, NULL, 6, ROOM, -1, GLYPHS, 0, NULL, NULL, NULL, NULL, NULL, &string));
    put(string ? "kept\r\n" : "none\r\n");
    ANSWER("just.glyphs", ScriptStringAnalyse(dc, text, 6, 6, -1, GLYPHS, 0, NULL, NULL, NULL, NULL, NULL, &string));
    put(string ? "made\r\n" : "none\r\n");
    ANSWER("free", ScriptStringFree(&string));
    put(string ? "kept\r\n" : "gone\r\n");
    ANSWER("no.dc.break", ScriptStringAnalyse(NULL, text, 6, 0, -1, 0x40, 0, NULL, NULL, NULL, NULL, NULL, &string));
    if (string) {
        const DWORD *size;
        SetLastError(MARK);
        size = ScriptString_pSize(string);
        put(size ? "size " : "no size ");
        row((const int *)size, size ? 2 : 0);
        row((const int *)ScriptString_pcOutChars(string), 1);
        put("\r\n");
        ANSWER("break.free", ScriptStringFree(&string));
    }
    string = NULL;
    ANSWER("clipped.none", ScriptStringAnalyse(dc, text, 6, ROOM, -1, GLYPHS | 4, 0, NULL, NULL, NULL, NULL, NULL, &string));
    ANSWER("clipped.none.xtocp", ScriptStringXtoCP(string, 4, &at, &trailing));
    ANSWER("clipped.none.cptox", ScriptStringCPtoX(string, 0, 0, &x));
    ANSWER("clipped.none.free", ScriptStringFree(&string));
    string = NULL;
    ANSWER("analyse", ScriptStringAnalyse(dc, text, 6, ROOM, -1, GLYPHS, 0, NULL, NULL, NULL, NULL, NULL, &string));
    {
        int widths[8];
        ANSWER("widths", ScriptStringGetLogicalWidths(string, widths));
    }
    ANSWER("widths.no.out", ScriptStringGetLogicalWidths(string, NULL));
    ANSWER("cptox.no.out", ScriptStringCPtoX(string, 0, 0, NULL));
    ANSWER("xtocp.no.at", ScriptStringXtoCP(string, 4, NULL, &trailing));
    ANSWER("xtocp.no.trailing", ScriptStringXtoCP(string, 4, &at, NULL));
    ANSWER("cptox", ScriptStringCPtoX(string, 1, 0, &x));
    ANSWER("xtocp", ScriptStringXtoCP(string, 4, &at, &trailing));
    ANSWER("cptox.past", ScriptStringCPtoX(string, 6, 0, &x));
    ANSWER("size", ScriptString_pSize(string) != NULL);
    ANSWER("chars", ScriptString_pcOutChars(string) != NULL);
    ANSWER("attributes", ScriptString_pLogAttr(string) != NULL);
    ANSWER("free", ScriptStringFree(&string));
    ANSWER("free.empty", ScriptStringFree(&string));
    ANSWER("free.null", ScriptStringFree(NULL));
    ANSWER("size.null", ScriptString_pSize(NULL));
    ANSWER("chars.null", ScriptString_pcOutChars(NULL));
    ANSWER("attributes.null", ScriptString_pLogAttr(NULL));
    ANSWER("widths.null", ScriptStringGetLogicalWidths(NULL, &x));
    ANSWER("cptox.null", ScriptStringCPtoX(NULL, 0, 0, &x));
    ANSWER("xtocp.null", ScriptStringXtoCP(NULL, 4, &at, &trailing));
    {
        static const char bytes[] = "Ab B-C";
        ANSWER("ansi", ScriptStringAnalyse(dc, bytes, 6, ROOM, 0, GLYPHS, 0, NULL, NULL, NULL, NULL, NULL, &string));
        told(string, 6);
        ScriptStringFree(&string);
    }
}

/* 数字の置き換えを頼んだときの寸法。 */
static void replaced(void) {
    static const DWORD control[2] = {0x00010011, 0};
    static const WORD state[2] = {0x0100, 0};
    static const WCHAR text[] = {'A', 'b', ' ', '1', '2', ' ', 0x3042, '$', '3', ' '};
    HGDIOBJ old = SelectObject(dc, CreateFontA(-26, 0, 0, 0, 400, 0, 0, 0, 128, 0, 0, 0, 0, "MS PGothic"));
    int k, w;
    for (k = 0; k < 2; k++) {
        for (w = 0; w < 300; w += 97) {
            void *string = NULL;
            put_hex((DWORD)ScriptStringAnalyse(dc, text, 10, ROOM, -1, GLYPHS | (w ? 8 : 0), w, k ? control : NULL, k ? state : NULL, NULL, NULL, NULL, &string));
            put(" ");
            told(string, 10);
            positions(string, 10);
            ScriptStringFree(&string);
        }
    }
    DeleteObject(SelectObject(dc, old));
}

/* 一つの関数を呼んだ後に手放したときの答え。 */
static void freed_after(void) {
    int k;
    for (k = 0; k < 12; k++) {
        void *string = NULL;
        int x = -7, at = -7, trailing = -7, widths[8];
        LONG hr = 0;
        ScriptStringAnalyse(dc, LATIN[0], 6, ROOM, -1, GLYPHS, 0, NULL, NULL, NULL, NULL, NULL, &string);
        hr = k == 1 ? ScriptStringGetLogicalWidths(string, widths)
           : k == 2 ? ScriptStringGetLogicalWidths(string, NULL)
           : k == 3 ? ScriptStringCPtoX(string, 0, 0, NULL)
           : k == 4 ? ScriptStringCPtoX(string, 1, 0, &x)
           : k == 5 ? ScriptStringCPtoX(string, 6, 0, &x)
           : k == 6 ? ScriptStringCPtoX(string, -5, 1, &x)
           : k == 7 ? ScriptStringXtoCP(string, 4, NULL, &trailing)
           : k == 8 ? ScriptStringXtoCP(string, 4, &at, NULL)
           : k == 9 ? ScriptStringXtoCP(string, 4, &at, &trailing)
           : k == 10 ? ScriptStringXtoCP(string, -50, &at, &trailing)
           : k == 11 ? (LONG)(ScriptString_pLogAttr(string) != NULL)
           : 0;
        put_hex((DWORD)hr);
        put(" ");
        number(x);
        put(" ");
        number(at);
        put(" ");
        ANSWER("after.free", ScriptStringFree(&string));
        put(string ? "kept\r\n" : "gone\r\n");
    }
}

/* 部分の境目でちょうど幅に収まる切り詰め。後ろの部分は、幅の無い字 (改行) か、幅のある字で始まる。 */
static void exact(const struct shown *font) {
    static const WCHAR ENDS[4][6] = {{'A', 'b', '\n', 'B', 0}, {'A', 'b', '-', 'B', 0}, {'A', 'b', '\n', '-', 'B', 0}, {'\n', '\n', 'A', 0}};
    static const DWORD FLAGS[] = {4, 12, 0x4000000};
    int t, w, k;
    for (t = 0; t < 4; t++) {
        for (w = 14; w < 19; w++) {
            for (k = 0; k < 3; k++) {
                void *string = NULL;
                const int len = measured(ENDS[t]);
                ScriptStringAnalyse(dc, ENDS[t], len, ROOM, -1, FLAGS[k] | GLYPHS, w, NULL, NULL, NULL, NULL, NULL, &string);
                put(font->face);
                put(" exact ");
                number(t);
                put(" ");
                number(w);
                put(" ");
                put_hex(FLAGS[k]);
                put(" ");
                told(string, len);
                positions(string, len);
                ScriptStringFree(&string);
            }
        }
    }
}

void entry(void) {
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readied();
    {
        HGDIOBJ old = SelectObject(dc, CreateFontA(-20, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, FACES[0].face));
        edges();
        freed_after();
        replaced();
        DeleteObject(SelectObject(dc, old));
    }
    for (i = 0; i < 4; i++) {
        chosen(&FACES[i], strings);
    }
    chosen(&FACES[1], exact);
    ExitProcess(42);
}
