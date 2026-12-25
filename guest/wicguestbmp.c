/*
 * ゲストの作った源 (IWICBitmapSource) からのビットマップの測定 (CreateBitmapFromSource の今すぐ写す作り方と CreateBitmapFromSourceRect):
 * 呼ぶ順、失敗の答え、聞くたびに形式と大きさが変わる源、矩形の切り方。
 */
#include "wicsource.h"

static DWORD size_calls, format_calls, wide2, high2, format2;

/* 二度目からの大きさと形式が変わる源の方法。 */
static HRESULT WINAPI changing_size(void *this, UINT *w, UINT *h) {
    HRESULT hr = my_size(this, w, h);
    if (++size_calls > 1 && wide2) {
        *w = wide2;
        *h = high2;
    }
    return hr;
}

static HRESULT WINAPI changing_format(void *this, GUID *format) {
    HRESULT hr = my_format(this, format);
    if (++format_calls > 1 && format2) {
        *format = formats[format2 - 1].guid;
    }
    return hr;
}

/* 画素は二度目に答えた形式の幅で書く (書かない所は記録できる値にならない)。 */
static HRESULT WINAPI changing_copy(void *this, const WICRECT *rect, UINT stride, UINT size, unsigned char *to) {
    DWORD first = format_at;
    HRESULT hr;
    if (format2) {
        format_at = format2 - 1;
    }
    hr = my_copy(this, rect, stride, size, to);
    format_at = first;
    return hr;
}

static const void *const changing_table[] = {my_query, my_add, my_release, changing_size, changing_format, my_resolution, my_palette, changing_copy};

static void reset(DWORD format) {
    format_at = format;
    fail_at = NEVER;
    skipped = 0;
    wrote = 0;
    answer = ODD;
    copies_left = 0;
    wide = WIDE;
    high = HIGH;
    wide2 = high2 = format2 = 0;
    refs = 1;
}

static void shown(HRESULT hr, void *made) {
    UINT w = 0, h = 0;
    DWORD x[2] = {0, 0}, y[2] = {0, 0}, i;
    GUID format;
    DWORD error = GetLastError();
    told("made", hr);
    if (error != MARK) {
        put(" error=");
        put_hex(error);
    }
    refed();
    if (hr >= 0 && made != NULL) {
        size_calls = format_calls = 0;
        CALL2(made, GET_SIZE, &w, &h);
        CALL1(made, GET_FORMAT, &format);
        CALL2(made, GET_RESOLUTION, x, y);
        put(" size ");
        number(w);
        put("x");
        number(h);
        put(" format ");
        put_hex(format.data1);
        put("-");
        put_hex(((unsigned char *)&format)[15]);
        put(" res ");
        put_hex(x[1]);
        put(" ");
        put_hex(y[1]);
        ended();
        copied(made, NULL, 64, 2048);
        for (i = 0; i < 1; i++) freed(made);
    }
}

static void bitmap(DWORD option, void *src, void *out) {
    void *made = NULL;
    HRESULT hr;
    put("bitmap");
    number(option);
    size_calls = format_calls = 0;
    SetLastError(MARK);
    hr = CALL3(wic, NEW_BITMAP_SOURCE, src, option, out ? &made : NULL);
    shown(hr, made);
}

static void rect(int x, int y, int w, int h, void *out) {
    void *made = NULL;
    HRESULT hr;
    put("rect ");
    number((DWORD)x);
    put(",");
    number((DWORD)y);
    put(",");
    number((DWORD)w);
    put(",");
    number((DWORD)h);
    size_calls = format_calls = 0;
    SetLastError(MARK);
    hr = CALL6(wic, NEW_BITMAP_RECT, &source, x, y, w, h, out ? &made : NULL);
    shown(hr, made);
}

static void both(void) {
    DWORD f = format_at, fa = fail_at, s = skipped, a = answer, c = copies_left, wr = wrote, w = wide, h = high, w2 = wide2, h2 = high2, f2 = format2;
#define AGAIN format_at = f, fail_at = fa, skipped = s, answer = a, copies_left = c, wrote = wr, wide = w, high = h, wide2 = w2, high2 = h2, format2 = f2, refs = 1
    bitmap(2, &source, &source);
    AGAIN;
    rect(1, 2, 5, 6, &source);
}

static void over(void *src, int x, int y, int w, int h) {
    void *made = NULL;
    HRESULT hr;
    UINT mw = 0, mh = 0;
    put("rect ");
    put_hex((DWORD)x);
    put(",");
    put_hex((DWORD)y);
    put(",");
    put_hex((DWORD)w);
    put(",");
    put_hex((DWORD)h);
    hr = CALL6(wic, NEW_BITMAP_RECT, src, x, y, w, h, &made);
    told("made", hr);
    if (hr >= 0) {
        CALL2(made, GET_SIZE, &mw, &mh);
        put(" size ");
        number(mw);
        put("x");
        number(mh);
        copied(made, NULL, 64, 2048);
        RELEASE(made);
    } else {
        ended();
    }
}

void entry(void) {
    static const DWORD kinds[] = {F_GRAY8, F_BGR24, F_IDX4, F_IDX8, F_BW, F_BGRA};
    DWORD i;
    static const int rects[][4] = {{-1, 0, 5, 5}, {-5, 0, 5, 5}, {0, -2, 3, 3}, {-1, -1, 100, 100}, {(int)0x80000000u, 0, 5, 5}, {-13, 0, 20, 5},
        {-1, 0, 1, 1}, {0x7fffffff, 0, 1, 1}, {1, 0, 0x7fffffff, 1}, {0, 1, 1, 0x7fffffff}, {-1, 0, 0x7fffffff, 1}, {0, 0, (int)0x80000000u, 1}, {-1, 0, 0, 1}};
    static const DWORD odd[][2] = {{0, 0}, {0, 5}, {1, 1}, {0x7fffffff, 1}, {0x80000000u, 1}, {1, 0x80000000u}};
    static unsigned char data[13 * 19];
    void *own = NULL;
    DWORD k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    source.table = changing_table;
    wic = factory();
    for (i = 0; i < 6; i++) {
        reset(kinds[i]);
        put(formats[kinds[i]].name);
        ended();
        both();
    }
    put("args\r\n");
    reset(F_GRAY8);
    bitmap(3, &source, &source);
    reset(F_GRAY8);
    bitmap(0xffffffffu, &source, &source);
    reset(F_GRAY8);
    bitmap(2, &source, NULL);
    reset(F_GRAY8);
    bitmap(2, NULL, &source);
    reset(F_GRAY8);
    rect(1, 2, 5, 6, NULL);
    reset(F_GRAY8);
    rect(0, 0, 13, 19, &source);
    reset(F_GRAY8);
    rect(0, 0, 100, 100, &source);
    reset(F_GRAY8);
    rect(-1, 0, 5, 5, &source);
    reset(F_GRAY8);
    rect(0, 0, 0, 5, &source);
    reset(F_GRAY8);
    rect(0, 0, -1, 5, &source);
    reset(F_GRAY8);
    rect(12, 18, 5, 5, &source);
    reset(F_GRAY8);
    rect(13, 0, 1, 1, &source);
    for (i = 0; i < 2; i++) {
        put("answer ");
        put_hex(i ? 1 : ODD);
        ended();
        put("second format\r\n");
        reset(F_IDX8), fail_at = FORMATTED, skipped = 1, answer = i ? 1 : ODD;
        both();
        put("copy\r\n");
        reset(F_GRAY8), fail_at = COPIED, copies_left = 0, answer = i ? 1 : ODD, wrote = i;
        both();
    }
    put("second size\r\n");
    reset(F_GRAY8), fail_at = SIZED, skipped = 1;
    both();
    put("format changes\r\n");
    reset(F_GRAY8), format2 = F_BGR24 + 1;
    both();
    reset(F_BGR24), format2 = F_GRAY8 + 1;
    both();
    reset(F_GRAY8), format2 = F_IDX8 + 1;
    both();
    reset(F_IDX8), format2 = F_GRAY8 + 1;
    both();
    put("size changes\r\n");
    reset(F_GRAY8), wide2 = 5, high2 = 4;
    both();
    reset(F_GRAY8), wide = 5, high = 4, wide2 = 13, high2 = 19;
    both();
    reset(F_GRAY8), wide = 5, high = 4, wide2 = 13, high2 = 19;
    rect(1, 2, 8, 8, &source);
    put("rects\r\n");
    for (k = 0; k < sizeof data; k++) {
        data[k] = (unsigned char)(k + 1);
    }
    CALL7(wic, NEW_BITMAP_MEMORY, 13, 19, &formats[F_GRAY8].guid, 13, sizeof data, data, &own);
    for (k = 0; k < sizeof rects / sizeof *rects; k++) {
        reset(F_GRAY8);
        put("guest ");
        over(&source, rects[k][0], rects[k][1], rects[k][2], rects[k][3]);
        put("own ");
        over(own, rects[k][0], rects[k][1], rects[k][2], rects[k][3]);
    }
    RELEASE(own);
    for (k = 0; k < 6; k++) {
        put("odd ");
        put_hex(odd[k][0]);
        put(" ");
        put_hex(odd[k][1]);
        ended();
        reset(F_GRAY8), wide = odd[k][0], high = odd[k][1];
        both();
    }
    for (k = QUERIED; k <= COLORED; k++) {
        put("fail ");
        number(k);
        ended();
        reset(k == COLORED ? F_IDX4 : F_GRAY8), fail_at = k;
        both();
        answer = 1;
        put("success code\r\n");
        reset(k == COLORED ? F_IDX4 : F_GRAY8), fail_at = k, answer = 1;
        both();
    }
    put("no colors\r\n");
    reset(F_IDX8), fail_at = COLORED, answer = 0;
    both();
    RELEASE(wic);
    ExitProcess(42);
}
