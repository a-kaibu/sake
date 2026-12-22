/*
 * デコーダーが流れをいつどう読むかの測定: ゲストの作った IStream をデコーダーに渡し、作るとき・絵を得るとき・画素を写すときに呼ばれた
 * 方法と、読んだ場所と大きさを順に書く。ファイルの後ろに余りを置く。
 */
#include "wicfile.h"
#include "wicfiles.h"
#include "wicpngmade.h"
#include "wicbig.h"

#define E_FAIL ((HRESULT)0x80004005)
#define E_NOTIMPL ((HRESULT)0x80004001)

static const GUID IID_STREAM = {0x0000000c, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID IID_SEQUENTIAL = {0x0c733a30, 0x2a1c, 0x11ce, {0xad, 0xe5, 0x00, 0xaa, 0x00, 0x44, 0x77, 0x3d}};

static const void *table[14];
static struct {
    const void **vtable;
} mine = {table};
static const unsigned char *data;
static DWORD extent, at, refs, quiet, most;

static void say(const char *name, DWORD a, DWORD b, DWORD c) {
    if (quiet) {
        return;
    }
    put("    ");
    put(name);
    put(" ");
    put_hex(a);
    put(" ");
    put_hex(b);
    put(" ");
    put_hex(c);
    put("\r\n");
}

static HRESULT WINAPI my_query(void *this, const GUID *iid, void **got) {
    int known = same_guid(iid, &IID_UNKNOWN) || same_guid(iid, &IID_STREAM) || same_guid(iid, &IID_SEQUENTIAL);
    say("query", iid->data1, (DWORD)known, 0);
    *got = known ? this : NULL;
    if (known) {
        refs++;
    }
    return known ? 0 : (HRESULT)0x80004002;
}

static DWORD WINAPI my_add(void *this) {
    (void)this;
    return ++refs;
}

static DWORD WINAPI my_release(void *this) {
    (void)this;
    return --refs;
}

static HRESULT WINAPI my_read(void *this, unsigned char *to, DWORD count, DWORD *done) {
    DWORD i, left = at < extent ? extent - at : 0, take = count < left ? count : left;
    (void)this;
    if (most != 0 && take > most) {
        take = most;
    }
    say("read", at, count, done != NULL);
    for (i = 0; i < take; i++) {
        to[i] = data[at + i];
    }
    at += take;
    if (done != NULL) {
        *done = take;
    }
    return 0;
}

static HRESULT WINAPI my_write(void *this, const void *from, DWORD count, DWORD *done) {
    (void)this;
    (void)from;
    (void)done;
    say("write", at, count, 0);
    return E_FAIL;
}

static HRESULT WINAPI my_seek(void *this, DWORD low, DWORD high, DWORD origin, DWORD *answer) {
    (void)this;
    (void)high;
    say("seek", low, origin, answer != NULL);
    at = origin == 0 ? low : origin == 1 ? at + low : extent + low;
    if (answer != NULL) {
        answer[0] = at;
        answer[1] = 0;
    }
    return 0;
}

static HRESULT WINAPI my_set_size(void *this, DWORD low, DWORD high) {
    (void)this;
    say("set size", low, high, 0);
    return E_NOTIMPL;
}

static HRESULT WINAPI my_copy(void *this, void *to, DWORD low, DWORD high, void *got, void *wrote) {
    (void)this;
    (void)to;
    (void)got;
    (void)wrote;
    say("copy", low, high, 0);
    return E_NOTIMPL;
}

static HRESULT WINAPI my_commit(void *this, DWORD flags) {
    (void)this;
    say("commit", flags, 0, 0);
    return E_NOTIMPL;
}

static HRESULT WINAPI my_revert(void *this) {
    (void)this;
    say("revert", 0, 0, 0);
    return E_NOTIMPL;
}

static HRESULT WINAPI my_region(void *this, DWORD a, DWORD b, DWORD c, DWORD d, DWORD kind) {
    (void)this;
    (void)b;
    (void)d;
    say("region", a, c, kind);
    return E_NOTIMPL;
}

static HRESULT WINAPI my_stat(void *this, DWORD *info, DWORD flags) {
    DWORD i;
    (void)this;
    say("stat", flags, 0, 0);
    for (i = 0; i < 18; i++) {
        info[i] = 0;
    }
    info[1] = 2;
    info[2] = extent;
    return 0;
}

static HRESULT WINAPI my_clone(void *this, void **got) {
    (void)this;
    (void)got;
    say("clone", 0, 0, 0);
    return E_NOTIMPL;
}

static unsigned char joined[40000], pixels[40000];

static void copied(void *frame, const char *name, int x, int y, int w, int h, DWORD row) {
    WICRECT rect;
    rect.x = x;
    rect.y = y;
    rect.w = w;
    rect.h = h;
    put("   ");
    put(name);
    put("\r\n");
    show("   copy", CALL4(frame, COPY_PIXELS, &rect, row, row * (DWORD)h, pixels));
    line("    at", at);
}

static void reading(const char *name, const unsigned char *file, DWORD size, DWORD before, DWORD after, DWORD limit) {
    void *decoder = FILL, *frame = FILL;
    DWORD i, w = 0, h = 0;
    HRESULT hr;
    put(name);
    put("\r\n");
    line("  size", size);
    line("  before", before);
    line("  after", after);
    line("  most", limit);
    for (i = 0; i < before; i++) {
        joined[i] = 0x11;
    }
    for (i = 0; i < size; i++) {
        joined[before + i] = file[i];
    }
    for (i = 0; i < after; i++) {
        joined[before + size + i] = 0x22;
    }
    data = joined;
    extent = before + size + after;
    at = before;
    refs = 1;
    most = limit;
    SetLastError(MARK);
    hr = show("  create", CALL4(wic, DECODER_STREAM, &mine, NULL, 0, &decoder));
    line("    at", at);
    line("    refs", refs);
    if (hr != 0) {
        return;
    }
    show("  frame", CALL2(decoder, DECODER_FRAME, 0, &frame));
    line("    at", at);
    line("    refs", refs);
    show("  size", CALL2(frame, GET_SIZE, &w, &h));
    line("    at", at);
    copied(frame, "first row", 0, 0, (int)w, 1, w * 4);
    copied(frame, "third row", 0, 2, (int)w, 1, w * 4);
    copied(frame, "second pixel", 1, 1, 1, 1, 4);
    copied(frame, "rows 1 to 3", 0, 1, (int)w, 3, w * 4);
    copied(frame, "whole", 0, 0, (int)w, (int)h, w * 4);
    copied(frame, "whole again", 0, 0, (int)w, (int)h, w * 4);
    copied(frame, "last row", 0, (int)h - 1, (int)w, 1, w * 4);
    line("  release frame", RELEASE(frame));
    line("  refs", refs);
    line("  release decoder", RELEASE(decoder));
    line("  refs", refs);
}

/* 幅 w、高さ h の灰色の PNG を、圧縮しない区画で、split バイトごとの塊に分けて置く。見出しの高さは shown、並べ方は laced (1 なら画素は 0)。 */
static void plain(DWORD w, DWORD h, DWORD split, DWORD shown, unsigned char laced) {
    static unsigned char flow[20000];
    DWORD i, n = 0, a = 1, b = 0, total = (w + 1) * h;
    flow[n++] = 0x78;
    flow[n++] = 0x9c;
    flow[n++] = 1;
    flow[n++] = (unsigned char)total;
    flow[n++] = (unsigned char)(total >> 8);
    flow[n++] = (unsigned char)~total;
    flow[n++] = (unsigned char)(~total >> 8);
    for (i = 0; i < total; i++) {
        DWORD value = laced || i % (w + 1) == 0 ? 0 : i & 0xff;
        flow[n++] = (unsigned char)value;
        a = (a + value) % 65521;
        b = (b + a) % 65521;
    }
    flow[n++] = (unsigned char)(b >> 8);
    flow[n++] = (unsigned char)b;
    flow[n++] = (unsigned char)(a >> 8);
    flow[n++] = (unsigned char)a;
    header(w, shown, 8, 0);
    work[28] = laced;
    for (i = 0; i < n; i += split) {
        DWORD j;
        begin("IDAT");
        for (j = i; j < n && j < i + split; j++) {
            one(flow[j]);
        }
        end();
    }
    begin("IEND");
    end();
}

void entry(void) {
    DWORD i, from = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    table[0] = my_query;
    table[1] = my_add;
    table[2] = my_release;
    table[3] = my_read;
    table[4] = my_write;
    table[5] = my_seek;
    table[6] = my_set_size;
    table[7] = my_copy;
    table[8] = my_commit;
    table[9] = my_revert;
    table[10] = my_region;
    table[11] = my_region;
    table[12] = my_stat;
    table[13] = my_clone;
    wic = factory();
    for (i = 0; i < sizeof files / sizeof *files; i++) {
        reading(files[i].name, small + from, files[i].size, 0, 0, 0);
        reading(files[i].name, small + from, files[i].size, 0, 100, 0);
        reading(files[i].name, small + from, files[i].size, 0, 9000, 0);
        reading(files[i].name, small + from, files[i].size, 7, 100, 0);
        reading(files[i].name, small + from, files[i].size, 0, 0, 5);
        from += files[i].size;
    }
    plain(100, 120, 20000, 120, 0);
    reading("png large", work, used, 0, 0, 0);
    plain(100, 120, 3000, 120, 0);
    reading("png split 3000", work, used, 0, 0, 0);
    plain(100, 120, 700, 120, 0);
    reading("png split 700", work, used, 0, 50, 0);
    plain(100, 120, 3000, 150, 0);
    reading("png short", work, used, 0, 0, 0);
    plain(100, 120, 20000, 150, 0);
    reading("png short in one", work, used, 0, 0, 0);
    plain(100, 120, 3000, 60, 0);
    reading("png long", work, used, 0, 0, 0);
    plain(100, 120, 3000, 100, 1);
    reading("png laced", work, used, 0, 0, 0);
    plain(100, 120, 20000, 100, 1);
    reading("png laced in one", work, used, 0, 0, 0);
    from = 0;
    for (i = 0; i < sizeof bigs / sizeof *bigs; i++) {
        reading(bigs[i].name, big + from, bigs[i].size, 0, 0, 0);
        reading(bigs[i].name, big + from, bigs[i].size, 0, 6000, 0);
        from += bigs[i].size;
    }
    reading("no picture", (const unsigned char *)"nothing here at all, really", 27, 0, 0, 0);
    reading("empty", (const unsigned char *)"", 0, 0, 0, 0);
    RELEASE(wic);
    ExitProcess(42);
}
