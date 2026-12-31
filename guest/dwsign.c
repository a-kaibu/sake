/*
 * DirectWrite の切り詰めの「…」の印 (IDWriteFactory::CreateEllipsisTrimmingSign) のゲスト。
 *
 * - sign・com・measure・gone: 形式ごとの印の参照・照会・寸法・はみ出し・折り返せる条件・描画。
 * - dots・flipped: 同じ字だけのレイアウトの描画と、形式の向きを後で変えた印の描画。
 * - laid・snapped: 画素の数と変形ごとの、レイアウトと印の描画の位置。
 * - trim・vpos: 印で切り詰めたレイアウトの寸法と描画と当たり判定。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwrender.h"

typedef HRESULT(WINAPI *SIGNFN)(void *self, void *format, void **got);
typedef HRESULT(WINAPI *QUERYFN)(void *self, const GUID *iid, void **got);
typedef DWORD(WINAPI *COUNTFN)(void *self);
typedef HRESULT(WINAPI *MEASUREFN)(void *self, DWORD *words);
typedef HRESULT(WINAPI *BREAKFN)(void *self, DWORD *before, DWORD *after);
typedef HRESULT(WINAPI *OBJDRAWFN)(void *self, void *context, void *renderer, DWORD x, DWORD y, BOOL sideways, BOOL rtl, void *effect);
typedef HRESULT(WINAPI *TRIMFN)(void *self, const DWORD *trimming, void *sign);
typedef HRESULT(WINAPI *POSITIONFN)(void *self, DWORD position, DWORD trailing, DWORD *x, DWORD *y, DWORD *metrics);

static const WCHAR MINCHO[] = {'M', 'S', ' ', 'M', 'i', 'n', 'c', 'h', 'o', 0};
static const WCHAR PGOTHIC[] = {'M', 'S', ' ', 'P', 'G', 'o', 't', 'h', 'i', 'c', 0};
static const WCHAR UIGOTHIC[] = {'M', 'S', ' ', 'U', 'I', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0};
static const WCHAR SEGOE[] = {'S', 'e', 'g', 'o', 'e', ' ', 'U', 'I', 0};
static const WCHAR VERDANA[] = {'V', 'e', 'r', 'd', 'a', 'n', 'a', 0};
static const WCHAR MSSANS[] = {'M', 'i', 'c', 'r', 'o', 's', 'o', 'f', 't', ' ', 'S', 'a', 'n', 's', ' ', 'S', 'e', 'r', 'i', 'f', 0};
static const WCHAR SYMBOL[] = {'S', 'y', 'm', 'b', 'o', 'l', 0};
static const WCHAR ABSENT[] = {'N', 'o', ' ', 'S', 'u', 'c', 'h', ' ', 'F', 'a', 'c', 'e', 0};
static const WCHAR JAPANESE[] = {'j', 'a', '-', 'J', 'P', 0};

typedef struct {
    const WCHAR *family;
    DWORD weight, style, size;
    const WCHAR *locale;
    DWORD reading, flow;
} Kind;
static const Kind KINDS[] = {
    {GOTHIC, 400, 0, 0x41800000u, ENGLISH, 0, 0},   {GOTHIC, 700, 2, 0x42000000u, ENGLISH, 0, 0},  {MINCHO, 400, 0, 0x41400000u, ENGLISH, 0, 0},   {PGOTHIC, 400, 0, 0x41800000u, JAPANESE, 0, 0}, {UIGOTHIC, 400, 0, 0x41600000u, ENGLISH, 0, 0},
    {SEGOE, 400, 0, 0x41800000u, ENGLISH, 0, 0},    {SEGOE, 700, 0, 0x41f00000u, ENGLISH, 0, 0},   {VERDANA, 400, 0, 0x41800000u, ENGLISH, 0, 0},  {MSSANS, 400, 0, 0x41800000u, ENGLISH, 0, 0},   {SYMBOL, 400, 0, 0x41800000u, ENGLISH, 0, 0},
    {ABSENT, 400, 0, 0x41800000u, ENGLISH, 0, 0},   {SEGOE, 400, 0, 0x41800000u, JAPANESE, 0, 0},  {GOTHIC, 400, 0, 0x41800000u, ENGLISH, 1, 0},   {GOTHIC, 400, 0, 0x41880000u, ENGLISH, 0, 0},   {SEGOE, 400, 0, 0x41280000u, ENGLISH, 0, 0},
};

/*
 * 代わりの機械に書体の無い形式 (Segoe UI の太字も) は、レイアウトを組めないので使わない。Verdana は、レイアウトの描画でグリフごとの
 * ずらしを渡すかの決まりを別に測るので使わない。
 */
static BOOL skipped(DWORD kind) {
    const WCHAR *family = KINDS[kind].family;
    return family == ABSENT || family == MINCHO || family == SYMBOL || family == VERDANA || (family == SEGOE && KINDS[kind].weight == 700);
}

static void *format_of(const Kind *kind) {
    void *got = NULL;
    SLOT(factory, 15, FORMATFN)(factory, kind->family, NULL, kind->weight, kind->style, 5, kind->size, kind->locale, &got);
    SLOT(got, 6, SETFN)(got, kind->reading);
    return got;
}

static void label(const char *what, DWORD kind) {
    add(what);
    add_field(" ", kind);
}

static void four(void *object, DWORD slot) {
    DWORD words[4] = {MARK, MARK, MARK, MARK};
    add_field(" ", (DWORD)SLOT(object, slot, MEASUREFN)(object, words));
    add(" ");
    add_words(words, 4);
}

static void drawn(void *sign, DWORD x, DWORD y, BOOL sideways, BOOL rtl, void *effect) {
    HRESULT hr;
    calls = 0;
    SetLastError(MARK);
    hr = SLOT(sign, 3, OBJDRAWFN)(sign, (void *)7, (void *)&renderer, x, y, sideways, rtl, effect);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    add_field(" calls=", calls);
    flush();
}

static void alone(DWORD k) {
    const Kind *kind = &KINDS[k];
    void *format = format_of(kind), *sign = NULL, *got = NULL;
    DWORD before = MARK, after = MARK, i;
    static const GUID INLINE_OBJECT = {0x8339fde3u, 0x106f, 0x47ab, {0x83, 0x73, 0x1c, 0x62, 0x95, 0xeb, 0x10, 0xb3}};
    HRESULT hr = SLOT(factory, 20, SIGNFN)(factory, format, &sign);
    label("sign", k);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    add_field(" got=", sign != NULL);
    flush();
    if (sign == NULL) {
        release(format);
        return;
    }
    label("com", k);
    add_field(" add=", SLOT(sign, 1, COUNTFN)(sign));
    add_field(" release=", SLOT(sign, 2, COUNTFN)(sign));
    hr = SLOT(sign, 0, QUERYFN)(sign, &INLINE_OBJECT, &got);
    add_field(" object=", (DWORD)hr);
    add_field(" same=", got == sign);
    if (got != NULL) {
        add_field(" left=", release(got));
    }
    got = NULL;
    hr = SLOT(sign, 0, QUERYFN)(sign, &IID_UNKNOWN, &got);
    add_field(" unknown=", (DWORD)hr);
    add_field(" same=", got == sign);
    if (got != NULL) {
        release(got);
    }
    add_field(" format=", SLOT(format, 1, COUNTFN)(format));
    release(format);
    flush();
    label("measure", k);
    four(sign, 4);
    add(" over");
    four(sign, 5);
    hr = SLOT(sign, 6, BREAKFN)(sign, &before, &after);
    add_field(" breaks=", (DWORD)hr);
    add_field(" ", before);
    add_field("/", after);
    flush();
    drawn(sign, 0, 0, FALSE, FALSE, NULL);
    drawn(sign, 0x41280000u, 0x41a20000u, FALSE, FALSE, (void *)9);
    drawn(sign, 0x41200000u, 0x41a00000u, TRUE, FALSE, NULL);
    drawn(sign, 0x41200000u, 0x41a00000u, FALSE, TRUE, NULL);
    for (i = 0; i < 3; i++) {
        failing = i + 1;
        drawn(sign, 0, 0, FALSE, FALSE, NULL);
    }
    failing = 0;
    label("gone", k);
    add_field(" ", release(sign));
    flush();
}

static const WCHAR S_TEXT[] = {'a', 'b', 'c', 'd', 'e', ' ', 'f', 'g', 'h', 'i', 'j', 'k', 'l', ' ', 'm', 'n', 'o', 'p'};
static const Sample TEXT = SAMPLE("text", S_TEXT);

static void trimmed(DWORD own, DWORD other, DWORD width, DWORD granularity) {
    void *format = format_of(&KINDS[own]), *from = format_of(&KINDS[other]), *sign = NULL, *layout = NULL;
    DWORD trim[3] = {0, 0, 0}, position, i;
    trim[0] = granularity;
    SLOT(factory, 20, SIGNFN)(factory, from, &sign);
    release(from);
    SLOT(factory, 18, LAYOUTFN)(factory, TEXT.units, TEXT.length, format, width, 0x42c80000u, &layout);
    release(format);
    SLOT(layout, 5, SETFN)(layout, 1);
    label("trim", own);
    add_field(" ", other);
    add(" ");
    add_hex(width, 8);
    add_field(" ", granularity);
    add_field(" set=", (DWORD)SLOT(layout, 9, TRIMFN)(layout, trim, sign));
    flush();
    metrics_and_lines("trimmed", layout);
    clusters("trimmed", layout);
    draw("trimmed", layout, 0, 0);
    for (position = 0; position <= TEXT.length; position += 3) {
        label("vpos", position);
        for (i = 0; i < 2; i++) {
            DWORD x = MARK, y = MARK, m[9] = {MARK, MARK, MARK, MARK, MARK, MARK, MARK, MARK, MARK};
            SLOT(layout, 65, POSITIONFN)(layout, position, i, &x, &y, m);
            add(" ");
            add_hex(x, 8);
            add(",");
            add_hex(y, 8);
            add(" ");
            add_words(m, 9);
        }
        flush();
    }
    release(layout);
    release(sign);
}

static const WCHAR S_DOTS[] = {0x2026};
static const Sample DOTS = SAMPLE("dots", S_DOTS);

/* 同じ字だけのレイアウトの描画と、印の描画を並べる。 */
static void beside(DWORD k) {
    void *format = format_of(&KINDS[k]), *layout = NULL, *sign = NULL;
    SLOT(factory, 18, LAYOUTFN)(factory, DOTS.units, DOTS.length, format, 0x447a0000u, 0x42c80000u, &layout);
    label("dots", k);
    flush();
    metrics_and_lines("dots", layout);
    draw("dots", layout, 0x41280000u, 0x41a50000u);
    SLOT(factory, 20, SIGNFN)(factory, format, &sign);
    SLOT(format, 6, SETFN)(format, KINDS[k].reading ^ 1);
    label("flipped", k);
    drawn(sign, 0x41280000u, 0x41a50000u, FALSE, FALSE, NULL);
    release(sign);
    release(layout);
    release(format);
}

/* 画素の格子と変形を変えた描画。 */
static void snapped(DWORD k) {
    static const DWORD PPD[] = {0x3f800000u, 0x3fc00000u, 0x40000000u};
    static const DWORD MATRIX[][6] = {{F_ONE, 0, 0, F_ONE, 0, 0}, {0x40000000u, 0, 0, 0x40400000u, 0x3e800000u, 0x3f000000u}, {0, F_ONE, 0xbf800000u, 0, 0, 0}, {F_ONE, 0x3f000000u, 0, F_ONE, 0, 0}};
    static const DWORD AT[][2] = {{0x41233333u, 0x41a5999au}, {0xc1233333u, 0xc1a5999au}, {0x3f000000u, 0x3f000000u}};
    void *format = format_of(&KINDS[k]), *sign = NULL;
    DWORD p, m, a, i;
    SLOT(factory, 20, SIGNFN)(factory, format, &sign);
    release(format);
    for (p = 0; p < COUNT(PPD); p++) {
        for (m = 0; m < COUNT(MATRIX); m++) {
            for (a = 0; a < COUNT(AT); a++) {
                pixels_per_dip = PPD[p];
                for (i = 0; i < 6; i++) {
                    transform[i] = MATRIX[m][i];
                }
                label("snapped", k);
                add_field(" ", p);
                add_field(",", m);
                add_field(",", a);
                drawn(sign, AT[a][0], AT[a][1], FALSE, FALSE, NULL);
            }
        }
    }
    snapping_disabled = TRUE;
    label("unsnapped", k);
    drawn(sign, AT[0][0], AT[0][1], FALSE, FALSE, NULL);
    snapping_disabled = FALSE;
    pixels_per_dip = F_ONE;
    for (i = 0; i < 6; i++) {
        transform[i] = MATRIX[0][i];
    }
    release(sign);
}

static const WCHAR S_A[] = {'a'};

/* 画素の数と変形を変えた、レイアウトの描画。 */
static void laid_snapped(void) {
    static const DWORD PPD[] = {0x3f800000u, 0x3fc00000u, 0x40000000u};
    static const DWORD MATRIX[][6] = {{F_ONE, 0, 0, F_ONE, 0x3f000000u, 0x3f000000u}, {0x40000000u, 0, 0, 0x40400000u, 0x3e800000u, 0x3f000000u}, {0, F_ONE, 0xbf800000u, 0, 0x3e800000u, 0x3f000000u}, {F_ONE, 0, 0, 0xbf800000u, 0, 0x3e99999au}};
    static const DWORD AT[][2] = {{0x41233333u, 0x41a5999au}, {0xc1233333u, 0xc1a5999au}, {0x3f000000u, 0x3f000000u}};
    void *format = format_of(&KINDS[0]), *layout = NULL;
    DWORD p, m, a, i;
    SLOT(factory, 18, LAYOUTFN)(factory, S_A, 1, format, 0x447a0000u, 0x42c80000u, &layout);
    release(format);
    for (p = 0; p < COUNT(PPD); p++) {
        for (m = 0; m < COUNT(MATRIX); m++) {
            for (a = 0; a < COUNT(AT); a++) {
                pixels_per_dip = PPD[p];
                for (i = 0; i < 6; i++) {
                    transform[i] = MATRIX[m][i];
                }
                label("laid", p);
                add_field(" ", m);
                add_field(",", a);
                draw("laid", layout, AT[a][0], AT[a][1]);
            }
        }
    }
    pixels_per_dip = F_ONE;
    for (i = 0; i < 6; i++) {
        transform[i] = i == 0 || i == 3 ? F_ONE : 0;
    }
    release(layout);
}

void entry(void) {
    DWORD k, i;
    static const DWORD WIDTHS[] = {0x42480000u, 0x42c80000u, 0x41200000u};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwsign");
    for (k = 0; k < COUNT(KINDS); k++) {
        if (!skipped(k)) {
            alone(k);
        }
    }
    for (k = COUNT(KINDS); k > 0; k--) {
        if (!skipped(k - 1)) {
            beside(k - 1);
        }
    }
    laid_snapped();
    snapped(0);
    snapped(12);
    for (k = 0; k < COUNT(KINDS); k++) {
        for (i = 0; i < 2; i++) {
            /* 右から読むレイアウトと、模した太字の空白のあるレイアウトの切り詰めは、別に測る。 */
            if (!skipped(k) && KINDS[k].reading == 0 && KINDS[k].weight == 400) {
                trimmed(k, k, WIDTHS[1], i + 1);
            }
        }
    }
    for (i = 0; i < COUNT(WIDTHS); i++) {
        trimmed(5, 1, WIDTHS[i], 1);
        trimmed(0, 0, WIDTHS[i], 0);
    }
    {
        void *sign = (void *)1;
        label("null", 0);
        add_field(" ", (DWORD)SLOT(factory, 20, SIGNFN)(factory, NULL, &sign));
        add_field(" got=", sign != NULL);
        flush();
    }
    put("dwsign: done\r\n");
    ExitProcess(42);
}
