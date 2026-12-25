/*
 * DirectWrite のレイアウトの描画 (IDWriteTextLayout::Draw) の、字の並びの分かれ目。
 *
 * 単純な文 (字ごとに一つのグリフで、位置のずらしの無い文) は、書体と書式の境と行の後ろの空白だけで分かれる。改行などで複雑になった文は、
 * 用字系と、字を描かない文字の境でも分かれる。並びごとに位置・字の数・ずらしの有無・文字列の中の範囲・字との対応を書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwrender.h"

static BOOL detailed;
static HRESULT WINAPI brief_run(void *self, void *context, DWORD x, DWORD y, DWORD measuring, const GlyphRun *run, const RunDescription *about, void *effect) {
    DWORD i;
    (void)self;
    (void)context;
    (void)measuring;
    (void)effect;
    add(" ");
    add_hex(x, 8);
    add(",");
    add_hex(y, 8);
    add_field("/", run->level);
    add_field("/", run->offsets != NULL);
    add_field("/", about->position);
    add_field("+", about->length);
    for (i = 0; i < run->count; i++) {
        add_field(i == 0 ? "[" : ",", run->glyphs[i]);
        if (detailed) {
            add("/");
            add_hex(run->advances[i], 8);
            if (run->offsets != NULL) {
                add("/");
                add_words(&run->offsets[2 * i], 2);
            }
        }
    }
    add(run->count == 0 ? "[]" : "]");
    for (i = 0; i < about->length; i++) {
        add_field(i == 0 ? "" : ",", about->clusters[i]);
    }
    return 0;
}
static HRESULT WINAPI brief_query(void *self, const GUID *iid, void **got) {
    (void)self;
    (void)iid;
    *got = NULL;
    return (HRESULT)0x80004002u;
}
static HRESULT WINAPI brief_snapping(void *self, void *context, BOOL *disabled) {
    (void)self;
    (void)context;
    *disabled = 1;
    return 0;
}
static HRESULT WINAPI brief_transform(void *self, void *context, DWORD *matrix) {
    DWORD i;
    (void)self;
    (void)context;
    for (i = 0; i < 6; i++) {
        matrix[i] = transform[i];
    }
    return 0;
}
static const void *const BRIEF[] = {(const void *)brief_query, (const void *)on_add_ref, (const void *)on_release, (const void *)brief_snapping, (const void *)brief_transform, (const void *)on_pixels, (const void *)brief_run, (const void *)on_underline, (const void *)on_strike, (const void *)on_inline};
static const void *const *brief = BRIEF;

/* `\x` で始まる 4 桁は文字の番号、他はそのまま。 */
static DWORD spelled(WCHAR *units, const char *text) {
    DWORD count = 0;
    while (*text) {
        if (*text == '#') {
            DWORD value = 0, k;
            for (k = 1; k <= 4; k++) {
                char c = text[k];
                value = value * 16 + (DWORD)(c <= '9' ? c - '0' : c - 'a' + 10);
            }
            units[count++] = (WCHAR)value;
            text += 5;
        } else {
            units[count++] = (WCHAR)*text++;
        }
    }
    return count;
}
static void one(void *format, const char *text, DWORD width, DWORD reading) {
    WCHAR units[64];
    void *layout = NULL;
    DWORD length = spelled(units, text);
    SLOT(factory, 18, LAYOUTFN)(factory, units, length, format, width, 0x42c80000u, &layout);
    SLOT(layout, 6, SETFN)(layout, reading);
    add(text);
    add_field(" ", reading);
    add(":");
    SLOT(layout, 58, DRAWFN)(layout, NULL, (void *)&brief, 0, 0);
    flush();
    release(layout);
}

/* 初めの複雑な文だけが最後のエラーを 0 にするか。寸法を求めるときと、描くとき。 */
static void firsts(void *format) {
    static const char *const FIRST[] = {"a", "a#000a", "b#000a"};
    DWORD i;
    for (i = 0; i < COUNT(FIRST); i++) {
        WCHAR units[8];
        DWORD metrics[9];
        void *layout = NULL;
        DWORD length = spelled(units, FIRST[i]);
        SLOT(factory, 18, LAYOUTFN)(factory, units, length, format, 0x42c80000u, 0x42c80000u, &layout);
        add(FIRST[i]);
        SetLastError(MARK);
        SLOT(layout, 60, OUTFN)(layout, metrics);
        add_field(" metrics error=", GetLastError());
        SetLastError(MARK);
        add(":");
        SLOT(layout, 58, DRAWFN)(layout, NULL, (void *)&brief, 0, 0);
        add_field(" draw error=", GetLastError());
        flush();
        release(layout);
    }
}
/* 字の間隔と両端揃えの、グリフごとの送り幅とずらし。 */
static void shifted(void *format) {
    static const char *const SHIFTED[] = {"x#200dy z", "e#0301#304b#3099 #d842#df9f a", "a b#3042 cde fgh#3044#3046", "ab#00adcd", "a\tb c d e f"};
    static const DWORD GAPS[][3] = {{F_ONE, 0x40000000u, 0x41200000u}, {F_NEG_ONE, 0, 0}, {0, 0, 0x41a00000u}, {0, 0, 0}};
    DWORD i, k, reading;
    detailed = 1;
    for (i = 0; i < COUNT(SHIFTED); i++) {
        for (k = 0; k < COUNT(GAPS); k++) {
            for (reading = 0; reading < 2; reading++) {
                WCHAR units[32];
                void *layout = NULL;
                DWORD length = spelled(units, SHIFTED[i]);
                if (reading == 1 && i != 2) {
                    continue;
                }
                SLOT(factory, 18, LAYOUTFN)(factory, units, length, format, k == 3 ? 0x42640000u : 0x447a0000u, 0x42c80000u, &layout);
                SLOT(layout, 6, SETFN)(layout, reading);
                SLOT(layout, 69, SPACEDFN)(layout, GAPS[k][0], GAPS[k][1], GAPS[k][2], 0, length);
                SLOT(layout, 3, SETFN)(layout, k == 3 ? 3 : 0);
                add(SHIFTED[i]);
                add_field(" gaps=", k);
                add_field(" ", reading);
                add(":");
                SLOT(layout, 58, DRAWFN)(layout, NULL, (void *)&brief, 0, 0);
                flush();
                release(layout);
            }
        }
    }
    detailed = 0;
}

static const char *const TEXTS[] = {
    "a", " ", "a b", "ab#3042#3044", "ab#3042#3044#000a", "#3042#30a2#6f22#000a", "#3042#30a2#6f22", "#30a2#30fc#3042#30fc#000a", "#6f22#3005#3007#000a",
    "a1,b.#000a", "1a#000a", "(a)#000a", "#ff08#3042#ff09#000a", "#3042#3001a#3002#000a", "a#3001#3042#000a", "1#3042#000a", "#3042 1 a#000a", "#0391a#0411#000a", "#ff71#3042#000a", "#ff76#ff9ea#000a",
    "#5b571#3042#000a", "#2460#3042a#000a", "a\t#000ab", "a \tb", "a\t b", "a #00ad\tb", "#00ad\t", "#200b#000a", "a #200b", "a #200b#200bb", "  \t  b", "\t \t", "a  #000a#000ab", "a#000d#000a#000a", "#0009#000d",
    "a#200d#3042", "e#0301#3042", "#d842#df9f#3042a", "#d842#df9f#d842#df9f", "#3000#3042#3000#000a", "a#00a0b#000a", "a#00a0", "#3042#3099 ", "-#3042-#000a", "#3042#2026#6f22#000a", "#4e00#30fc#4e8c#000a",
    "a#000a1#3042", "a#20281#3042", "a\t1#3042", "1#000a#3042", "#000a1a", "a#000a#000a1#3042", "#3042#000a1a", "a#00851#3042", "a#000c1#3042", "a#200b1#3042", "a#00ad1#3042", "a#200d1#3042",
};

void entry(void) {
    void *format;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwseams");
    format = gothic(0x41800000u);
    firsts(format);
    for (i = 0; i < COUNT(TEXTS); i++) {
        one(format, TEXTS[i], 0x447a0000u, 0);
    }
    for (i = 0; i < COUNT(TEXTS); i++) {
        one(format, TEXTS[i], 0x41900000u, 0);
    }
    shifted(format);
    release(format);
    put("dwseams: done\r\n");
    ExitProcess(42);
}
