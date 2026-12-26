/*
 * ゲームの作った流れ (IStream) の、メタデータの塊を持つ PNG から WICDecodeMetadataCacheOnLoad でデコーダーを作るときの測定:
 * 流れへの呼び出しの順と大きさ、答え、流れの参照の数と位置、できた絵と画素の写しを書く。読みと移動の失敗も書く。
 */
#include "wic.h"

static const unsigned char data[] = {
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 5, 0, 0, 0, 4,
    8, 2, 0, 0, 0, 201, 81, 98, 23, 0, 0, 0, 73, 73, 68, 65, 84, 120, 156, 99, 96, 96, 231, 19,
    149, 81, 214, 50, 180, 176, 119, 243, 13, 137, 78, 98, 144, 87, 211, 53, 177, 118, 242, 12, 8, 143, 75, 205,
    41, 174, 106, 100, 176, 115, 245, 9, 142, 74, 204, 200, 47, 171, 109, 233, 158, 52, 115, 1, 67, 108, 74, 118,
    81, 101, 67, 123, 223, 212, 57, 139, 87, 109, 220, 177, 31, 0, 28, 174, 22, 99, 186, 75, 87, 96, 0, 0,
    0, 9, 116, 69, 88, 116, 84, 105, 116, 108, 101, 0, 97, 98, 99, 252, 154, 121, 237, 0, 0, 0, 4, 103,
    65, 77, 65, 0, 0, 177, 143, 11, 252, 97, 5, 0, 0, 0, 3, 112, 114, 73, 118, 97, 98, 99, 230, 60,
    254, 55, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130, 137, 80, 78, 71, 13, 10, 26, 10, 0, 0,
    0, 13, 73, 72, 68, 82, 0, 0, 0, 5, 0, 0, 0, 4, 8, 2, 0, 0, 0, 201, 81, 98, 23, 0,
    0, 0, 73, 73, 68, 65, 84, 120, 156, 99, 96, 96, 231, 19, 149, 81, 214, 50, 180, 176, 119, 243, 13, 137,
    78, 98, 144, 87, 211, 53, 177, 118, 242, 12, 8, 143, 75, 205, 41, 174, 106, 100, 176, 115, 245, 9, 142, 74,
    204, 200, 47, 171, 109, 233, 158, 52, 115, 1, 67, 108, 74, 118, 81, 101, 67, 123, 223, 212, 57, 139, 87, 109,
    220, 177, 31, 0, 28, 174, 22, 99, 186, 75, 87, 96, 0, 0, 0, 1, 115, 82, 71, 66, 0, 174, 206, 28,
    233, 0, 0, 0, 32, 99, 72, 82, 77, 0, 0, 3, 232, 0, 0, 7, 208, 0, 0, 11, 184, 0, 0, 15,
    160, 0, 0, 19, 136, 0, 0, 23, 112, 0, 0, 27, 88, 0, 0, 31, 64, 183, 226, 6, 35, 0, 0, 0,
    7, 116, 73, 77, 69, 7, 228, 1, 2, 3, 4, 5, 192, 40, 157, 221, 0, 0, 0, 0, 73, 69, 78, 68,
    174, 66, 96, 130, 137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 5,
    0, 0, 0, 4, 8, 2, 0, 0, 0, 201, 81, 98, 23, 0, 0, 0, 73, 73, 68, 65, 84, 120, 156, 99,
    96, 96, 231, 19, 149, 81, 214, 50, 180, 176, 119, 243, 13, 137, 78, 98, 144, 87, 211, 53, 177, 118, 242, 12,
    8, 143, 75, 205, 41, 174, 106, 100, 176, 115, 245, 9, 142, 74, 204, 200, 47, 171, 109, 233, 158, 52, 115, 1,
    67, 108, 74, 118, 81, 101, 67, 123, 223, 212, 57, 139, 87, 109, 220, 177, 31, 0, 28, 174, 22, 99, 186, 75,
    87, 96, 0, 0, 0, 16, 105, 84, 88, 116, 84, 105, 116, 108, 101, 0, 0, 0, 101, 110, 0, 84, 0, 97,
    98, 99, 64, 167, 205, 92, 0, 0, 0, 18, 105, 67, 67, 80, 110, 97, 109, 101, 0, 0, 120, 156, 99, 96,
    24, 120, 0, 0, 0, 132, 0, 1, 50, 122, 88, 188, 0, 0, 0, 18, 122, 84, 88, 116, 84, 105, 116, 108,
    101, 0, 0, 120, 156, 75, 76, 74, 6, 0, 2, 77, 1, 39, 204, 111, 95, 23, 0, 0, 0, 0, 73, 69,
    78, 68, 174, 66, 96, 130, 137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0,
    0, 5, 0, 0, 0, 4, 8, 2, 0, 0, 0, 201, 81, 98, 23, 0, 0, 0, 9, 116, 69, 88, 116, 84,
    105, 116, 108, 101, 0, 97, 98, 99, 252, 154, 121, 237, 0, 0, 0, 4, 103, 65, 77, 65, 0, 0, 177, 143,
    11, 252, 97, 5, 0, 0, 0, 18, 105, 67, 67, 80, 110, 97, 109, 101, 0, 0, 120, 156, 99, 96, 24, 120,
    0, 0, 0, 132, 0, 1, 50, 122, 88, 188, 0, 0, 0, 3, 112, 114, 73, 118, 97, 98, 99, 230, 60, 254,
    55, 0, 0, 0, 73, 73, 68, 65, 84, 120, 156, 99, 96, 96, 231, 19, 149, 81, 214, 50, 180, 176, 119, 243,
    13, 137, 78, 98, 144, 87, 211, 53, 177, 118, 242, 12, 8, 143, 75, 205, 41, 174, 106, 100, 176, 115, 245, 9,
    142, 74, 204, 200, 47, 171, 109, 233, 158, 52, 115, 1, 67, 108, 74, 118, 81, 101, 67, 123, 223, 212, 57, 139,
    87, 109, 220, 177, 31, 0, 28, 174, 22, 99, 186, 75, 87, 96, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66,
    96, 130, 137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 5, 0, 0,
    0, 4, 8, 2, 0, 0, 0, 201, 81, 98, 23, 0, 0, 0, 73, 73, 68, 65, 84, 120, 156, 99, 96, 96,
    231, 19, 149, 81, 214, 50, 180, 176, 119, 243, 13, 137, 78, 98, 144, 87, 211, 53, 177, 118, 242, 12, 8, 143,
    75, 205, 41, 174, 106, 100, 176, 115, 245, 9, 142, 74, 204, 200, 47, 171, 109, 233, 158, 52, 115, 1, 67, 108,
    74, 118, 81, 101, 67, 123, 223, 212, 57, 139, 87, 109, 220, 177, 31, 0, 28, 174, 22, 99, 186, 75, 87, 96,
    0, 0, 0, 6, 98, 75, 71, 68, 0, 1, 0, 2, 0, 3, 94, 174, 23, 27, 0, 0, 0, 3, 103, 65,
    77, 65, 97, 98, 99, 94, 215, 79, 172, 0, 0, 0, 2, 98, 75, 71, 68, 97, 98, 117, 215, 121, 160, 0,
    0, 0, 4, 98, 75, 71, 68, 97, 98, 99, 100, 194, 8, 143, 124, 0, 0, 0, 0, 73, 69, 78, 68, 174,
    66, 96, 130, 137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 5, 0,
    0, 0, 4, 8, 2, 0, 0, 0, 201, 81, 98, 23, 0, 0, 0, 73, 73, 68, 65, 84, 120, 156, 99, 96,
    96, 231, 19, 149, 81, 214, 50, 180, 176, 119, 243, 13, 137, 78, 98, 144, 87, 211, 53, 177, 118, 242, 12, 8,
    143, 75, 205, 41, 174, 106, 100, 176, 115, 245, 9, 142, 74, 204, 200, 47, 171, 109, 233, 158, 52, 115, 1, 67,
    108, 74, 118, 81, 101, 67, 123, 223, 212, 57, 139, 87, 109, 220, 177, 31, 0, 28, 174, 22, 99, 186, 75, 87,
    96, 0, 0, 0, 6, 116, 69, 88, 116, 110, 111, 122, 101, 114, 111, 181, 207, 183, 175, 0, 0, 0, 0, 73,
    69, 78, 68, 174, 66, 96, 130, 137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0,
    0, 0, 5, 0, 0, 0, 4, 8, 2, 0, 0, 0, 201, 81, 98, 23, 0, 0, 0, 73, 73, 68, 65, 84,
    120, 156, 99, 96, 96, 231, 19, 149, 81, 214, 50, 180, 176, 119, 243, 13, 137, 78, 98, 144, 87, 211, 53, 177,
    118, 242, 12, 8, 143, 75, 205, 41, 174, 106, 100, 176, 115, 245, 9, 142, 74, 204, 200, 47, 171, 109, 233, 158,
    52, 115, 1, 67, 108, 74, 118, 81, 101, 67, 123, 223, 212, 57, 139, 87, 109, 220, 177, 31, 0, 28, 174, 22,
    99, 186, 75, 87, 96, 0, 0, 0, 0, 116, 69, 88, 116, 150, 66, 197, 133, 0, 0, 0, 0, 73, 69, 78,
    68, 174, 66, 96, 130, 137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0,
    5, 0, 0, 0, 4, 8, 2, 0, 0, 0, 201, 81, 98, 23, 0, 0, 0, 73, 73, 68, 65, 84, 120, 156,
    99, 96, 96, 231, 19, 149, 81, 214, 50, 180, 176, 119, 243, 13, 137, 78, 98, 144, 87, 211, 53, 177, 118, 242,
    12, 8, 143, 75, 205, 41, 174, 106, 100, 176, 115, 245, 9, 142, 74, 204, 200, 47, 171, 109, 233, 158, 52, 115,
    1, 67, 108, 74, 118, 81, 101, 67, 123, 223, 212, 57, 139, 87, 109, 220, 177, 31, 0, 28, 174, 22, 99, 186,
    75, 87, 96, 0, 0, 0, 4, 116, 69, 88, 116, 0, 97, 98, 99, 125, 225, 78, 152, 0, 0, 0, 0, 73,
    69, 78, 68, 174, 66, 96, 130,
};
static const struct { const char *name; DWORD size; } files[] = {
    {"two", 182}, {"typed", 206}, {"text", 218}, {"first", 212}, {"sizes", 193}, {"nozero", 148}, {"empty", 142}, {"nokey", 146},
};
#define FILES 8

/* IUnknown と IStream の IID。 */
static const GUID unknown = {0x00000000, 0x0000, 0x0000, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID istream = {0x0000000c, 0x0000, 0x0000, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};

typedef struct {
    const void *const *table;
    const unsigned char *data;
    DWORD size, at, refs;
} MINE;

static void *wic;
static MINE mine;
static DWORD load = 1;
/* 何番目の読みと移動を失敗させるか (0 なら失敗させない)。 */
static DWORD fail_read, fail_seek;

static void num(DWORD value) {
    char text[12];
    int at = 11;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value != 0);
    put(text + at);
}

static int same_iid(const GUID *a, const GUID *b) {
    const unsigned char *x = (const unsigned char *)a, *y = (const unsigned char *)b;
    int i;
    for (i = 0; i < 16; i++) {
        if (x[i] != y[i]) {
            return 0;
        }
    }
    return 1;
}

static HRESULT WINAPI st_query(MINE *this, const GUID *iid, void **got) {
    put(" q:");
    put_hex(iid->data1);
    if (same_iid(iid, &unknown) || same_iid(iid, &istream)) {
        *got = this;
        this->refs++;
        return 0;
    }
    *got = NULL;
    return (HRESULT)0x80004002u;
}
static DWORD WINAPI st_add(MINE *this) {
    put(" +");
    return ++this->refs;
}
static DWORD WINAPI st_release(MINE *this) {
    put(" -");
    return --this->refs;
}
static HRESULT WINAPI st_read(MINE *this, unsigned char *to, DWORD count, DWORD *done) {
    DWORD left = this->at < this->size ? this->size - this->at : 0, n = count < left ? count : left, i;
    put(" r");
    num(count);
    if (fail_read != 0 && --fail_read == 0) {
        put("!");
        return (HRESULT)0x80041234u;
    }
    for (i = 0; i < n; i++) {
        to[i] = this->data[this->at + i];
    }
    this->at += n;
    if (done != NULL) {
        *done = n;
    }
    return n == count ? 0 : 1;
}
static HRESULT WINAPI st_seek(MINE *this, DWORD low, DWORD high, DWORD origin, DWORD *to) {
    put(" s");
    num(origin);
    put(":");
    num(low);
    if (high != 0) {
        put("/high");
    }
    if (to == NULL) {
        put("n");
    }
    if (fail_seek != 0 && --fail_seek == 0) {
        put("!");
        return (HRESULT)0x80041234u;
    }
    this->at = origin == 0 ? low : origin == 1 ? this->at + low : this->size + low;
    if (to != NULL) {
        to[0] = this->at;
        to[1] = 0;
    }
    return 0;
}
static HRESULT WINAPI st_stat(MINE *this, DWORD *to, DWORD flag) {
    DWORD i;
    put(" stat");
    num(flag);
    for (i = 0; i < 18; i++) {
        to[i] = 0;
    }
    to[1] = 2;
    to[2] = this->size;
    return 0;
}
/* 呼ばれないはずの方法。 */
static HRESULT WINAPI st_other(void) {
    put(" other");
    return (HRESULT)0x80004001u;
}
static const void *const table[] = {st_query, st_add, st_release, st_read, st_other, st_seek, st_other,
                                    st_other, st_other, st_other, st_other, st_other, st_stat, st_other};

static void reset(DWORD n) {
    fail_read = fail_seek = 0;
    DWORD i, at = 0;
    for (i = 0; i < n; i++) {
        at += files[i].size;
    }
    mine.table = table;
    mine.data = data + at;
    mine.size = files[n].size;
    mine.at = 0;
    mine.refs = 1;
}

static void done(const char *what, HRESULT hr) {
    put("\r\n  ");
    put(what);
    put("=");
    put_hex((DWORD)hr);
    put(" refs=");
    num(mine.refs);
    put(" at=");
    num(mine.at);
    put("\r\n");
}

static void head(const char *name, const char *how, DWORD k) {
    put(name);
    put(" ");
    put(how);
    num(k);
    put("\r\n");
}

static void released(const char *what, void *object) {
    put("  release ");
    put(what);
    put(":");
    put(" left=");
    num(RELEASE(object));
    done("released", 0);
}

/* 絵の中身 (画素のほか)。 */
static void facts(void *frame) {
    DWORD size[2] = {0, 0}, resolution[4] = {0, 0, 0, 0}, colors[16], count = 0, i;
    GUID format;
    void *palette = NULL;
    HRESULT hr;
    hr = CALL2(frame, GET_SIZE, &size[0], &size[1]);
    put("  wide=");
    num(size[0]);
    put(" high=");
    num(size[1]);
    done("size", hr);
    hr = CALL1(frame, GET_FORMAT, &format);
    put("  format=");
    put_hex(((const unsigned char *)&format)[15]);
    done("format", hr);
    hr = CALL2(frame, GET_RESOLUTION, &resolution[0], &resolution[2]);
    for (i = 0; i < 4; i++) {
        put(" ");
        put_hex(resolution[i]);
    }
    done("resolution", hr);
    CALL1(wic, NEW_PALETTE, &palette);
    hr = CALL1(frame, COPY_PALETTE, palette);
    if (hr == 0) {
        CALL3(palette, 9, 16, colors, &count);
        for (i = 0; i < count && i < 4; i++) {
            put(" ");
            put_hex(colors[i]);
        }
    }
    done("palette", hr);
    RELEASE(palette);
}

/* 今の流れの位置からデコーダーを作り、一つ目の絵を書く。`early` ならデコーダーを絵より先に離す。 */
static void copied(void *frame) {
    static unsigned char p[256];
    int rect[4] = {0, 0, 5, 4};
    DWORD i, h = 2166136261u;
    HRESULT hr;
    for (i = 0; i < sizeof(p); i++) {
        p[i] = 0xCD;
    }
    put("  copy:");
    hr = CALL4(frame, COPY_PIXELS, rect, 20, sizeof(p), p);
    for (i = 0; i < sizeof(p); i++) {
        h = (h ^ p[i]) * 16777619u;
    }
    put(" sum=");
    put_hex(h);
    done("copy", hr);
}

static void made(int early) {
    void *decoder = NULL, *frame = NULL;
    HRESULT hr;
    put("  calls:");
    hr = CALL4(wic, DECODER_STREAM, &mine, NULL, load, &decoder);
    done("decoder", hr);
    if (hr != 0) {
        return;
    }
    put("  frame:");
    hr = CALL2(decoder, DECODER_FRAME, 0, &frame);
    done("frame", hr);
    if (hr == 0) {
        facts(frame);
        copied(frame);
        copied(frame);
    }
    if (early) {
        released("decoder", decoder);
        if (hr == 0) {
            released("frame", frame);
        }
    } else {
        if (hr == 0) {
            released("frame", frame);
        }
        released("decoder", decoder);
    }
}

static const DWORD reads[] = {10, 13, 14, 15, 16, 17, 21, 24};
/* 移動の番号は、二度目の塊たどりの中身への移動と、初めの読みの位置の問い合わせから並ぶ辺りを選ぶ。 */
static const DWORD seeks[] = {28, 29, 30, 31, 44, 45, 47, 56, 57, 58};

void entry(void) {
    DWORD n;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    load = 1;
    for (n = 0; n < FILES; n++) {
        head(files[n].name, "made", load);
        reset(n);
        made(0);
    }
    /* 見出しの後の塊たどりと、メタデータの読みの失敗。 */
    for (n = 0; n < sizeof(reads) / sizeof(reads[0]); n++) {
        head(files[0].name, "failread", reads[n]);
        reset(0);
        fail_read = reads[n];
        made(0);
    }
    for (n = 0; n < sizeof(seeks) / sizeof(seeks[0]); n++) {
        head(files[0].name, "failseek", seeks[n]);
        reset(0);
        fail_seek = seeks[n];
        made(0);
    }
    /* 画素より前の iCCP を OnDemand で開く。 */
    load = 0;
    head(files[3].name, "made", load);
    reset(3);
    made(0);
    ExitProcess(42);
}
