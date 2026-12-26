/*
 * ゲームの作った流れ (IStream) の BMP からデコーダーを作り、画素を写すときの測定: 流れへの呼び出しの順と大きさ、答え、流れの参照の
 * 数と位置、できた絵と、矩形ごとの画素の写しを書く。読みと移動の失敗も書く。
 */
#include "wic.h"

static const unsigned char data[] = {
    66, 77, 118, 0, 0, 0, 0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0, 5, 0, 0, 0, 4, 0,
    0, 0, 1, 0, 24, 0, 0, 0, 0, 0, 64, 0, 0, 0, 19, 11, 0, 0, 19, 11, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 7, 14, 21, 28, 35, 42, 49, 56, 63, 70, 77, 84, 91, 98, 105, 31, 38,
    45, 52, 59, 66, 73, 80, 87, 94, 101, 108, 115, 122, 129, 136, 62, 69, 76, 83, 90, 97, 104, 111, 118, 125,
    132, 139, 146, 153, 160, 167, 93, 100, 107, 114, 121, 128, 135, 142, 149, 156, 163, 170, 177, 184, 191, 198, 66, 77,
    118, 0, 0, 0, 0, 0, 0, 0, 86, 0, 0, 0, 40, 0, 0, 0, 5, 0, 0, 0, 4, 0, 0, 0,
    1, 0, 8, 0, 0, 0, 0, 0, 32, 0, 0, 0, 19, 11, 0, 0, 19, 11, 0, 0, 8, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 16, 5, 9, 0, 32, 10, 18, 0, 48, 15, 27, 0, 64, 20, 36, 0,
    80, 25, 45, 0, 96, 30, 54, 0, 112, 35, 63, 0, 0, 7, 14, 21, 28, 35, 42, 49, 31, 38, 45, 52,
    59, 66, 73, 80, 62, 69, 76, 83, 90, 97, 104, 111, 93, 100, 107, 114, 121, 128, 135, 142, 66, 77, 118, 0,
    0, 0, 0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0, 5, 0, 0, 0, 252, 255, 255, 255, 1, 0,
    24, 0, 0, 0, 0, 0, 64, 0, 0, 0, 19, 11, 0, 0, 19, 11, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 7, 14, 21, 28, 35, 42, 49, 56, 63, 70, 77, 84, 91, 98, 105, 31, 38, 45, 52, 59, 66,
    73, 80, 87, 94, 101, 108, 115, 122, 129, 136, 62, 69, 76, 83, 90, 97, 104, 111, 118, 125, 132, 139, 146, 153,
    160, 167, 93, 100, 107, 114, 121, 128, 135, 142, 149, 156, 163, 170, 177, 184, 191, 198, 66, 77, 134, 0, 0, 0,
    0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0, 5, 0, 0, 0, 4, 0, 0, 0, 1, 0, 32, 0,
    0, 0, 0, 0, 80, 0, 0, 0, 19, 11, 0, 0, 19, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 7, 14, 21, 28, 35, 42, 49, 56, 63, 70, 77, 84, 91, 98, 105, 112, 119, 126, 133, 31, 38, 45, 52,
    59, 66, 73, 80, 87, 94, 101, 108, 115, 122, 129, 136, 143, 150, 157, 164, 62, 69, 76, 83, 90, 97, 104, 111,
    118, 125, 132, 139, 146, 153, 160, 167, 174, 181, 188, 195, 93, 100, 107, 114, 121, 128, 135, 142, 149, 156, 163, 170,
    177, 184, 191, 198, 205, 212, 219, 226, 66, 77, 134, 0, 0, 0, 0, 0, 0, 0, 118, 0, 0, 0, 40, 0,
    0, 0, 5, 0, 0, 0, 4, 0, 0, 0, 1, 0, 4, 0, 0, 0, 0, 0, 16, 0, 0, 0, 19, 11,
    0, 0, 19, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 16, 5, 9, 0, 32, 10,
    18, 0, 48, 15, 27, 0, 64, 20, 36, 0, 80, 25, 45, 0, 96, 30, 54, 0, 112, 35, 63, 0, 128, 40,
    72, 0, 144, 45, 81, 0, 160, 50, 90, 0, 176, 55, 99, 0, 192, 60, 108, 0, 208, 65, 117, 0, 224, 70,
    126, 0, 240, 75, 135, 0, 0, 7, 14, 21, 31, 38, 45, 52, 62, 69, 76, 83, 93, 100, 107, 114, 66, 77,
    78, 0, 0, 0, 0, 0, 0, 0, 62, 0, 0, 0, 40, 0, 0, 0, 5, 0, 0, 0, 4, 0, 0, 0,
    1, 0, 1, 0, 0, 0, 0, 0, 16, 0, 0, 0, 19, 11, 0, 0, 19, 11, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 16, 5, 9, 0, 0, 7, 14, 21, 31, 38, 45, 52, 62, 69, 76, 83,
    93, 100, 107, 114, 66, 77, 102, 0, 0, 0, 0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0, 5, 0,
    0, 0, 4, 0, 0, 0, 1, 0, 16, 0, 0, 0, 0, 0, 48, 0, 0, 0, 19, 11, 0, 0, 19, 11,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7, 14, 21, 28, 35, 42, 49, 56, 63, 70, 77, 31, 38,
    45, 52, 59, 66, 73, 80, 87, 94, 101, 108, 62, 69, 76, 83, 90, 97, 104, 111, 118, 125, 132, 139, 93, 100,
    107, 114, 121, 128, 135, 142, 149, 156, 163, 170, 66, 77, 146, 0, 0, 0, 0, 0, 0, 0, 66, 0, 0, 0,
    40, 0, 0, 0, 5, 0, 0, 0, 4, 0, 0, 0, 1, 0, 32, 0, 3, 0, 0, 0, 80, 0, 0, 0,
    19, 11, 0, 0, 19, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 0, 0, 255, 0, 0,
    255, 0, 0, 0, 0, 7, 14, 21, 28, 35, 42, 49, 56, 63, 70, 77, 84, 91, 98, 105, 112, 119, 126, 133,
    31, 38, 45, 52, 59, 66, 73, 80, 87, 94, 101, 108, 115, 122, 129, 136, 143, 150, 157, 164, 62, 69, 76, 83,
    90, 97, 104, 111, 118, 125, 132, 139, 146, 153, 160, 167, 174, 181, 188, 195, 93, 100, 107, 114, 121, 128, 135, 142,
    149, 156, 163, 170, 177, 184, 191, 198, 205, 212, 219, 226, 66, 77, 114, 0, 0, 0, 0, 0, 0, 0, 66, 0,
    0, 0, 40, 0, 0, 0, 5, 0, 0, 0, 4, 0, 0, 0, 1, 0, 16, 0, 3, 0, 0, 0, 48, 0,
    0, 0, 19, 11, 0, 0, 19, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 248, 0, 0, 224, 7,
    0, 0, 31, 0, 0, 0, 0, 7, 14, 21, 28, 35, 42, 49, 56, 63, 70, 77, 31, 38, 45, 52, 59, 66,
    73, 80, 87, 94, 101, 108, 62, 69, 76, 83, 90, 97, 104, 111, 118, 125, 132, 139, 93, 100, 107, 114, 121, 128,
    135, 142, 149, 156, 163, 170, 66, 77, 90, 0, 0, 0, 0, 0, 0, 0, 26, 0, 0, 0, 12, 0, 0, 0,
    5, 0, 4, 0, 1, 0, 24, 0, 0, 7, 14, 21, 28, 35, 42, 49, 56, 63, 70, 77, 84, 91, 98, 105,
    31, 38, 45, 52, 59, 66, 73, 80, 87, 94, 101, 108, 115, 122, 129, 136, 62, 69, 76, 83, 90, 97, 104, 111,
    118, 125, 132, 139, 146, 153, 160, 167, 93, 100, 107, 114, 121, 128, 135, 142, 149, 156, 163, 170, 177, 184, 191, 198,
    66, 77, 90, 0, 0, 0, 0, 0, 0, 0, 74, 0, 0, 0, 12, 0, 0, 0, 5, 0, 4, 0, 1, 0,
    4, 0, 0, 0, 0, 16, 5, 9, 32, 10, 18, 48, 15, 27, 64, 20, 36, 80, 25, 45, 96, 30, 54, 112,
    35, 63, 128, 40, 72, 144, 45, 81, 160, 50, 90, 176, 55, 99, 192, 60, 108, 208, 65, 117, 224, 70, 126, 240,
    75, 135, 0, 7, 14, 21, 31, 38, 45, 52, 62, 69, 76, 83, 93, 100, 107, 114, 66, 77, 218, 0, 0, 0,
    0, 0, 0, 0, 138, 0, 0, 0, 124, 0, 0, 0, 5, 0, 0, 0, 4, 0, 0, 0, 1, 0, 32, 0,
    3, 0, 0, 0, 80, 0, 0, 0, 19, 11, 0, 0, 19, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7, 14, 21, 28, 35, 42, 49, 56, 63, 70, 77,
    84, 91, 98, 105, 112, 119, 126, 133, 31, 38, 45, 52, 59, 66, 73, 80, 87, 94, 101, 108, 115, 122, 129, 136,
    143, 150, 157, 164, 62, 69, 76, 83, 90, 97, 104, 111, 118, 125, 132, 139, 146, 153, 160, 167, 174, 181, 188, 195,
    93, 100, 107, 114, 121, 128, 135, 142, 149, 156, 163, 170, 177, 184, 191, 198, 205, 212, 219, 226, 66, 77, 128, 0,
    0, 0, 0, 0, 0, 0, 64, 0, 0, 0, 40, 0, 0, 0, 5, 0, 0, 0, 4, 0, 0, 0, 1, 0,
    24, 0, 0, 0, 0, 0, 64, 0, 0, 0, 19, 11, 0, 0, 19, 11, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7, 14, 21, 28, 35, 42, 49, 56, 63, 70, 77,
    84, 91, 98, 105, 31, 38, 45, 52, 59, 66, 73, 80, 87, 94, 101, 108, 115, 122, 129, 136, 62, 69, 76, 83,
    90, 97, 104, 111, 118, 125, 132, 139, 146, 153, 160, 167, 93, 100, 107, 114, 121, 128, 135, 142, 149, 156, 163, 170,
    177, 184, 191, 198, 66, 77, 102, 0, 0, 0, 0, 0, 0, 0, 70, 0, 0, 0, 40, 0, 0, 0, 8, 0,
    0, 0, 252, 255, 255, 255, 1, 0, 8, 0, 0, 0, 0, 0, 32, 0, 0, 0, 19, 11, 0, 0, 19, 11,
    0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 16, 5, 9, 0, 32, 10, 18, 0, 48, 15,
    27, 0, 0, 7, 14, 21, 28, 35, 42, 49, 31, 38, 45, 52, 59, 66, 73, 80, 62, 69, 76, 83, 90, 97,
    104, 111, 93, 100, 107, 114, 121, 128, 135, 142, 66, 77, 118, 0, 0, 0, 0, 0, 0, 0, 54, 0, 0, 0,
    40, 0, 0, 0, 5, 0, 0, 0, 4, 0, 0, 0, 1, 0, 24, 0, 0, 0, 0, 0, 64, 0, 0, 0,
    19, 11, 0, 0, 19, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7, 14, 21, 28, 35, 42, 49,
    56, 63, 70, 77, 84, 91, 98, 105, 31, 38, 45, 52, 59, 66, 73, 80, 87, 94, 101, 108, 115, 122, 129, 136,
    62, 69, 76, 83, 90, 97, 104, 111, 118, 125, 132, 139,
};
static const struct { const char *name; DWORD size; } files[] = {
    {"b24", 118}, {"b8", 118}, {"b24top", 118}, {"b32", 134}, {"b4", 134}, {"b1", 78}, {"b16", 102}, {"f32", 146}, {"f16", 114}, {"core", 90}, {"core4", 90}, {"v5", 218}, {"gap", 128}, {"b8top", 102}, {"cut", 98},
};
#define FILES 15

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
    DWORD i, at = 0;
    fail_read = fail_seek = 0;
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
static void copied(void *frame, int x, int y, int w, int h) {
    static unsigned char p[256];
    int rect[4] = {x, y, w, h};
    DWORD i, sum = 2166136261u;
    HRESULT hr;
    for (i = 0; i < sizeof(p); i++) {
        p[i] = 0xCD;
    }
    put("  copy:");
    hr = CALL4(frame, COPY_PIXELS, rect, (DWORD)w * 4, sizeof(p), p);
    for (i = 0; i < sizeof(p); i++) {
        sum = (sum ^ p[i]) * 16777619u;
    }
    put(" sum=");
    put_hex(sum);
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
        DWORD size[2] = {0, 0};
        CALL2(frame, GET_SIZE, &size[0], &size[1]);
        copied(frame, 0, 0, (int)size[0], (int)size[1]);
        copied(frame, 1, 1, 3, 2);
        copied(frame, 0, 0, (int)size[0], 1);
        copied(frame, 0, (int)size[1] - 1, (int)size[0], 1);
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

/* 流れの失敗は、作る途中の読みと移動と、写しの行の移動と読み。 */
static const DWORD reads[] = {2, 3, 4, 5, 6, 8};
static const DWORD seeks[] = {3, 16, 17, 18, 20, 21, 23, 25};

void entry(void) {
    DWORD n;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    load = 0;
    for (n = 0; n < FILES; n++) {
        head(files[n].name, "made", load);
        reset(n);
        made(0);
    }
    load = 1;
    head(files[0].name, "made", load);
    reset(0);
    made(0);
    load = 0;
    for (n = 0; n < sizeof(reads) / sizeof(reads[0]); n++) {
        head(files[0].name, "failread", reads[n]);
        reset(0);
        fail_read = reads[n];
        made(0);
    }
    head(files[1].name, "failread", 5);
    reset(1);
    fail_read = 5;
    made(0);
    for (n = 0; n < sizeof(seeks) / sizeof(seeks[0]); n++) {
        head(files[0].name, "failseek", seeks[n]);
        reset(0);
        fail_seek = seeks[n];
        made(0);
    }
    ExitProcess(42);
}
