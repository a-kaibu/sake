/*
 * ゲストの作った源 (IWICBitmapSource) の色からパレットを作る測定 (IWICPalette::InitializeFromBitmap): 形式ごとの呼ぶ順と
 * 読み方、選ぶ色、途中の失敗の答え。
 */
#include "wicsource.h"

static DWORD size_calls, format_calls, wide2, high2, format2;
/* 大きさと形式が変わるのは何度目の呼び出しからか。 */
static DWORD size_from, format_from;
/* 0 でなければ、三度目からの形式。 */
static DWORD format3;
/* 0 でなければ、このインターフェイスを尋ねると、何も渡さず成功の答えを返す。 */
static DWORD empty_iid;

static HRESULT WINAPI empty_query(void *this, const GUID *iid, void **got) {
    HRESULT hr = my_query(this, iid, got);
    return empty_iid != 0 && iid->data1 == empty_iid ? 1 : hr;
}

/* 二度目からの大きさと形式が変わる源の方法。 */
static HRESULT WINAPI changing_size(void *this, UINT *w, UINT *h) {
    HRESULT hr = my_size(this, w, h);
    if (++size_calls >= size_from && wide2) {
        *w = wide2;
        *h = high2;
    }
    return hr;
}

static HRESULT WINAPI changing_format(void *this, GUID *format) {
    HRESULT hr = my_format(this, format);
    if (++format_calls >= format_from && format2) {
        *format = formats[format2 - 1].guid;
    }
    if (format_calls >= 3 && format3) {
        *format = formats[format3 - 1].guid;
    }
    return hr;
}

/* 画素は二度目に答えた形式の幅で書く (書かない所は記録できる値にならない)。 */
static HRESULT WINAPI changing_copy(void *this, const WICRECT *rect, UINT stride, UINT size, unsigned char *to) {
    DWORD first = format_at;
    HRESULT hr;
    if (format2 && format_calls >= format_from) {
        format_at = format2 - 1;
    }
    if (format3 && format_calls >= 3) {
        format_at = format3 - 1;
    }
    hr = my_copy(this, rect, stride, size, to);
    format_at = first;
    return hr;
}

static const void *const changing_table[] = {empty_query, my_add, my_release, changing_size, changing_format, my_resolution, my_palette, changing_copy};


/* パレットを作って、答えと色の数と色の要約と源の参照の数を書く。 */
static void made(DWORD count, int transparent) {
    void *palette = NULL;
    static DWORD colors[256];
    DWORD got = 0, hash = 2166136261u, k;
    HRESULT hr;
    CALL1(wic, NEW_PALETTE, &palette);
    SetLastError(MARK);
    hr = CALL3(palette, PALETTE_BITMAP, &source, count, transparent);
    told("made", hr);
    CALL1(palette, PALETTE_COUNT, &got);
    fill(colors, 0xcc, sizeof colors);
    CALL3(palette, PALETTE_COLORS, 256, colors, &got);
    for (k = 0; k < sizeof colors; k++) {
        hash = (hash ^ ((unsigned char *)colors)[k]) * 16777619u;
    }
    put(" colors=");
    number(got);
    put(" ");
    put_hex(hash);
    RELEASE(palette);
    refed();
}

static void reset(DWORD format) {
    format_at = format;
    fail_at = NEVER;
    skipped = 0;
    wrote = 0;
    answer = ODD;
    copies_left = 0;
    wide = WIDE;
    high = HIGH;
    refs = 1;
    wide2 = high2 = format2 = size_calls = format_calls = 0;
    size_from = format_from = 2;
    format3 = 0;
    empty_iid = 0;
}

static void started(const char *name, DWORD format) {
    put(name);
    put(" ");
    put(formats[format].name);
    reset(format);
}

void entry(void) {
    static const DWORD kinds[] = {F_GRAY8, F_BGR24, F_BGRA, F_IDX4};
    static const DWORD counts[] = {2, 3, 16, 256};
    static const DWORD odd[][2] = {{0, 0}, {0, 5}, {5, 0}, {1, 1}, {0x7fffffff, 1}, {0x80000000u, 1}, {1, 0x80000000u}};
    DWORD i, k, stage;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    source.table = changing_table;
    wic = factory();
    for (i = 0; i < FORMATS; i++) {
        started("format", i);
        made(16, 0);
    }
    for (k = 0; k < 4; k++) {
        started("count", F_BGR24);
        put(" ");
        number(counts[k]);
        made(counts[k], 0);
        started("clear", F_GRAY8);
        put(" ");
        number(counts[k]);
        made(counts[k], 1);
    }
    for (k = 0; k < sizeof odd / sizeof *odd; k++) {
        for (i = 0; i < 2; i++) {
            started("odd", kinds[i]);
            put(" ");
            put_hex(odd[k][0]);
            put(" ");
            put_hex(odd[k][1]);
            wide = odd[k][0];
            high = odd[k][1];
            made(16, 0);
        }
    }
    for (stage = QUERIED; stage <= COPIED; stage++) {
        for (i = 0; i < 4; i++) {
            for (k = 0; k < 2; k++) {
                /* 尋ねたインターフェイスを渡さずに成功の答えを返す源では、Windows は落ちる。 */
                if (stage == QUERIED && k) {
                    continue;
                }
                started("fail", kinds[i]);
                put(" ");
                number(stage);
                fail_at = stage;
                answer = k ? 1 : ODD;
                /* 成功の答えの写しは画素を書く (書かなければ残っていた値が色になる)。 */
                wrote = k;
                made(16, 0);
            }
        }
    }
    for (i = 0; i < 4; i++) {
        started("second", kinds[i]);
        put(" format");
        fail_at = FORMATTED;
        skipped = 1;
        made(16, 0);
        started("second", kinds[i]);
        put(" size");
        fail_at = SIZED;
        skipped = 1;
        made(16, 0);
        started("third", kinds[i]);
        put(" copy");
        fail_at = COPIED;
        copies_left = 2;
        made(16, 0);
    }
    {
        static const DWORD pairs[][2] = {{F_GRAY8, F_BGR24}, {F_BGR24, F_GRAY8}, {F_GRAY8, F_IDX8}, {F_IDX8, F_GRAY8}, {F_BGR24, F_IDX8}, {F_IDX8, F_BGR24},
            {F_GRAY8, F_CMYK}, {F_CMYK, F_GRAY8}, {F_BGR24, F_BGRA}, {F_BGRA, F_BGR24}};
        static const DWORD sizes[][4] = {{13, 19, 5, 4}, {5, 4, 13, 19}, {13, 19, 0, 0}, {0, 0, 5, 4}};
        for (k = 0; k < sizeof pairs / sizeof *pairs; k++) {
            started("change", pairs[k][0]);
            put(" ");
            put(formats[pairs[k][1]].name);
            format2 = pairs[k][1] + 1;
            made(16, 0);
        }
        for (k = 0; k < sizeof sizes / sizeof *sizes; k++) {
            /* 二度目の大きさが小さくなる組 (0 と 2) は載せない。Windows の WIC は小さい方で場所を取り、大きい矩形を写させて
             * 自分のヒープを壊し、時々 0xc0000374 で落ちる (docs/measured/windowscodecs.md)。 */
            if (k == 0 || k == 2) {
                continue;
            }
            for (i = 0; i < 2; i++) {
                started("resize", kinds[i]);
                put(" ");
                number(sizes[k][0]);
                put(" ");
                number(sizes[k][2]);
                wide = sizes[k][0];
                high = sizes[k][1];
                wide2 = sizes[k][2];
                high2 = sizes[k][3];
                if (wide2 == 0) {
                    wide2 = 1;
                    high2 = 0;
                }
                made(16, 0);
            }
        }
        for (stage = SIZED; stage <= COPIED; stage++) {
            started("cmyk", F_CMYK);
            put(" ");
            number(stage);
            fail_at = stage;
            made(16, 0);
        }
    }
    {
        static const DWORD firsts[] = {F_GRAY8, F_BGR24, F_IDX8, F_CMYK};
        static const DWORD thirds[] = {F_GRAY8, F_BGR24, F_IDX8, F_CMYK, F_BGRA};
        static const DWORD spans[][4] = {{13, 19, 0x7fffffffu, 1}, {0x7fffffffu, 1, 13, 19}, {13, 19, 0, 0}, {13, 19, 20, 19}, {13, 19, 13, 18}};
        /* 三度目の形式だけが違う。 */
        for (i = 0; i < 4; i++) {
            for (k = 0; k < 5; k++) {
                /* 一度目か二度目に 24bppBGR と答えた後で CMYK と答える源は載せない (下の through も)。 */
                if (firsts[i] == thirds[k] || (firsts[i] == F_BGR24 && thirds[k] == F_CMYK)) {
                    continue;
                }
                started("later", firsts[i]);
                put(" ");
                put(formats[thirds[k]].name);
                format2 = thirds[k] + 1;
                format_from = 3;
                made(16, 0);
            }
        }
        for (k = 0; k < FORMATS; k++) {
            started("cmyks", F_CMYK);
            put(" ");
            put(formats[k].name);
            format2 = k + 1;
            format_from = 3;
            made(16, 0);
        }
        /* 二度目が索引で三度目が違う。 */
        for (k = 0; k < 2; k++) {
            started("indexed", k ? F_GRAY8 : F_BGR24);
            format2 = F_IDX8 + 1;
            format3 = F_GRAY8 + 1;
            made(16, 0);
        }
        for (k = 0; k < sizeof spans / sizeof *spans; k++) {
            /* 二度目が 0 の組 (2) も同じで Windows が落ちる。 */
            if (k == 2) {
                continue;
            }
            for (i = 0; i < 2; i++) {
                started("span", kinds[i]);
                put(" ");
                number(k);
                wide = spans[k][0];
                high = spans[k][1];
                wide2 = spans[k][2];
                high2 = spans[k][3];
                if (wide2 == 0) {
                    wide2 = 1;
                    high2 = 0;
                }
                made(16, 0);
            }
        }
        for (k = 0; k < 2; k++) {
            /* 二度目のパレットだけを断る。 */
            started("again", F_BGR24);
            put(" palette ");
            number(k);
            format2 = F_IDX8 + 1;
            fail_at = COLORED;
            skipped = 1;
            answer = k ? 1 : ODD;
            made(16, 0);
        }
        /* 二度目だけ bgr24 と答える源 (変換器がそのまま通す)。 */
        {
            static const DWORD later[] = {F_GRAY8, F_IDX8, F_BGRA};
            for (k = 0; k < 3; k++) {
                started("through", F_GRAY8);
                put(" ");
                put(formats[later[k]].name);
                format2 = F_BGR24 + 1;
                format3 = later[k] + 1;
                made(16, 0);
            }
            for (k = 0; k < sizeof spans / sizeof *spans; k++) {
                started("throughspan", F_GRAY8);
                put(" ");
                number(k);
                format2 = F_BGR24 + 1;
                wide = spans[k][0];
                high = spans[k][1];
                wide2 = spans[k][2];
                high2 = spans[k][3];
                if (wide2 == 0) {
                    wide2 = 1;
                    high2 = 0;
                }
                made(16, 0);
            }
            for (stage = SIZED; stage <= COPIED; stage++) {
                started("throughfail", F_GRAY8);
                put(" ");
                number(stage);
                format2 = F_BGR24 + 1;
                fail_at = stage;
                made(16, 0);
            }
        }
        for (i = 0; i < 2; i++) {
            started("empty", i ? F_GRAY8 : F_BGR24);
            empty_iid = 0x7543696a;
            made(16, 0);
        }
    }
    RELEASE(wic);
    ExitProcess(42);
}
