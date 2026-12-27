/* 向きを変えた写し (IWICBitmapSourceTransform) を持つ源と、呼び出しの記録。wicturned.c と wicturnedb.c と wicshrunk.h が使う。 */
#include "wicsource.h"

/* IWICBitmapSourceTransform を持つ源。 */
static DWORD can_turn, shrink, other_format, supports_answer, copy_answer, size_answer;
static FACE transform;

static void said(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    number(value);
}

static HRESULT WINAPI tr_query(void *this, const GUID *iid, void **got) {
    (void)this;
    say("t.query:");
    put_hex(iid->data1);
    *got = NULL;
    return (HRESULT)0x80004002u;
}

static DWORD WINAPI tr_add(void *this) {
    (void)this;
    say("t.addref");
    return ++refs;
}

static DWORD WINAPI tr_release(void *this) {
    (void)this;
    say("t.release");
    return --refs;
}

static HRESULT WINAPI tr_copy(void *this, const WICRECT *rect, UINT w, UINT h, GUID *format, DWORD turn, UINT stride, UINT size, unsigned char *to) {
    DWORD row, i, bits = formats[format_at].bits;
    (void)this;
    say("t.copy:");
    if (rect == NULL) put("null");
    else {
        number((DWORD)rect->x); put(","); number((DWORD)rect->y); put(","); number((DWORD)rect->w); put(","); number((DWORD)rect->h);
    }
    put(";");
    number(w); put(","); number(h); put(",");
    if (format == NULL) put("null"); else put_format(format);
    put(",");
    number(turn); put(","); number(stride); put(","); number(size);
    if (to == NULL) put(",null");
    else if (to >= pixels && to < pixels + sizeof pixels) { put(",+"); number((DWORD)(to - pixels)); }
    else {
        put(",temp");
        /* wicsource.h の my_copy と同じ印。 */
        if (rect != NULL && ((DWORD)rect->w * bits + 7) / 8 > stride) put(",overrun");
    }
    for (row = 0; to != NULL && rect != NULL && row < (DWORD)rect->h && row < 64 && (DWORD)rect->w < 256; row++) {
        for (i = 0; i < ((DWORD)rect->w * bits + 7) / 8; i++) {
            if (stride < 0x1000 && row * stride + i < 2048) {
                to[row * stride + i] = (unsigned char)(((DWORD)rect->x * bits / 8 + i) * 7 + ((DWORD)rect->y + row) * 13 + turn * 31 + w);
            }
        }
    }
    return (HRESULT)copy_answer;
}

static DWORD csize_fail, csize_over_w, csize_over_h;
static HRESULT WINAPI tr_size(void *this, UINT *w, UINT *h) {
    (void)this;
    say("t.closestsize:");
    number(*w);
    put(",");
    number(*h);
    if (shrink) {
        if (*w < (wide + 1) / 2) *w = (wide + 1) / 2; else if (*w > wide) *w = wide;
        if (*h < (high + 1) / 2) *h = (high + 1) / 2; else if (*h > high) *h = high;
    } else {
        *w = wide;
        *h = high;
    }
    if (csize_over_w != 0) {
        *w = csize_over_w;
        *h = csize_over_h;
    }
    return (HRESULT)csize_fail;
}

static HRESULT WINAPI tr_format(void *this, GUID *format) {
    (void)this;
    say("t.closestformat:");
    put_format(format);
    if (!other_format) *format = formats[format_at].guid;
    return 0;
}

static HRESULT WINAPI tr_supports(void *this, DWORD turn, BOOL *yes) {
    (void)this;
    say("t.supports:");
    number(turn);
    *yes = (can_turn >> turn) & 1;
    return (HRESULT)supports_answer;
}

static const void *const transform_table[] = {tr_query, tr_add, tr_release, tr_copy, tr_size, tr_format, tr_supports};

static HRESULT WINAPI my_query2(void *this, const GUID *iid, void **got) {
    if (iid->data1 == 0x3b16811b) {
        say("query:3b16811b");
        *got = &transform;
        refs++;
        return 0;
    }
    return my_query(this, iid, got);
}

static DWORD WINAPI my_add2(void *this) { say("s.addref"); return my_add(this); }
static DWORD WINAPI my_release2(void *this) { say("s.release"); return my_release(this); }

static const void *const source2_table[] = {my_query2, my_add2, my_release2, my_size, my_format, my_resolution, my_palette, my_copy};

static void start(DWORD format) {
    format_at = format;
    refs = 1;
    fail_at = NEVER;
    skipped = 0;
    wrote = 0;
    copies_left = 0;
    answer = ODD;
}


__attribute__((unused)) static void tried(void *made, const char *name, const WICRECT *rect, UINT stride, UINT size, unsigned char *to) {
    put(name);
    fill(pixels, 0xcc, sizeof pixels);
    told("copy", CALL4(made, COPY_PIXELS, rect, stride, size, to));
    hashed();
    ended();
}

__attribute__((unused)) static void *opened(DWORD turn) {
    void *made = NULL;
    CALL1(wic, NEW_FLIP, &made);
    told("in", CALL2(made, 8, &source, turn));
    said("refs", refs);
    ended();
    return made;
}

__attribute__((unused)) static void closed(void *made) {
    RELEASE(made);
    put(" freed");
    said("refs", refs);
    ended();
}

