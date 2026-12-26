/*
 * ゲームの作った流れ (IStream) の PNG からのデコーダー作りの測定: 流れへの呼び出しの順と大きさ、答え、流れの参照の数と位置、
 * できた絵の大きさ・形式・解像度・パレット、離す順を書く。流れの読みと移動の失敗、途中の位置からの作成、メタデータを読んだ後の
 * 名乗りの大きさも書く。
 */
#include "wic.h"

static const unsigned char data[] = {
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 5, 0, 0, 0, 4, 8, 2, 0, 0, 0, 201,
    81, 98, 23, 0, 0, 0, 37, 73, 68, 65, 84, 120, 156, 99, 96, 224, 102, 103, 230, 227, 98, 99, 226, 229, 100, 101, 228, 225, 96, 97,
    64, 229, 113, 51, 160, 240, 216, 153, 25, 80, 120, 124, 92, 0, 53, 21, 1, 165, 188, 225, 230, 250, 0, 0, 0, 0, 73, 69, 78, 68,
    174, 66, 96, 130, 137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 5, 0, 0, 0, 4, 8, 2,
    0, 0, 0, 201, 81, 98, 23, 0, 0, 0, 9, 112, 72, 89, 115, 0, 0, 46, 35, 0, 0, 23, 17, 1, 190, 111, 181, 24, 0, 0,
    0, 9, 116, 69, 88, 116, 84, 105, 116, 108, 101, 0, 97, 98, 99, 252, 154, 121, 237, 0, 0, 0, 37, 73, 68, 65, 84, 120, 156, 99,
    96, 224, 102, 103, 230, 227, 98, 99, 226, 229, 100, 101, 228, 225, 96, 97, 64, 229, 113, 51, 160, 240, 216, 153, 25, 80, 120, 124, 92, 0,
    53, 21, 1, 165, 188, 225, 230, 250, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130, 137, 80, 78, 71, 13, 10, 26, 10, 0, 0,
    0, 13, 73, 72, 68, 82, 0, 0, 0, 5, 0, 0, 0, 4, 8, 3, 0, 0, 0, 113, 237, 5, 114, 0, 0, 0, 48, 80, 76, 84,
    69, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28,
    29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 173, 151, 142, 239, 0, 0, 0, 3, 116, 82, 78,
    83, 0, 128, 255, 236, 247, 179, 24, 0, 0, 0, 27, 73, 68, 65, 84, 120, 156, 99, 96, 224, 102, 103, 230, 99, 0, 98, 46, 54, 6,
    32, 102, 226, 101, 0, 98, 78, 86, 0, 7, 57, 0, 156, 231, 101, 65, 217, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130, 137,
    80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 5, 0, 0, 0, 4, 8, 3, 0, 0, 0, 113, 237,
    5, 114, 0, 0, 0, 27, 73, 68, 65, 84, 120, 156, 99, 96, 224, 102, 103, 230, 99, 0, 98, 46, 54, 6, 32, 102, 226, 101, 0, 98,
    78, 86, 0, 7, 57, 0, 156, 231, 101, 65, 217, 0, 0, 0, 48, 80, 76, 84, 69, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10,
    11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40,
    41, 42, 43, 44, 45, 46, 47, 173, 151, 142, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130, 137, 80, 78, 71, 13, 10, 26,
    10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 5, 0, 0, 0, 4, 8, 3, 0, 0, 0, 113, 237, 5, 114, 0, 0, 0, 27,
    73, 68, 65, 84, 120, 156, 99, 96, 224, 102, 103, 230, 99, 0, 98, 46, 54, 6, 32, 102, 226, 101, 0, 98, 78, 86, 0, 7, 57, 0,
    156, 231, 101, 65, 217, 0, 0, 0, 9, 116, 69, 88, 116, 84, 105, 116, 108, 101, 0, 97, 98, 99, 252, 154, 121, 237, 0, 0, 0, 48,
    80, 76, 84, 69, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 173, 151, 142, 239, 0, 0, 0, 0,
    73, 69, 78, 68, 174, 66, 96, 130, 137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 5, 0, 0,
    0, 4, 8, 3, 0, 0, 0, 113, 237, 5, 114, 0, 0, 0, 5, 73, 68, 65, 84, 120, 156, 99, 96, 224, 253, 222, 80, 125, 0, 0,
    0, 22, 73, 68, 65, 84, 102, 103, 230, 99, 0, 98, 46, 54, 6, 32, 102, 226, 101, 0, 98, 78, 86, 0, 7, 57, 0, 156, 161, 233,
    78, 197, 0, 0, 0, 48, 80, 76, 84, 69, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19,
    20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 173, 151,
    142, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130, 137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82,
    0, 0, 0, 5, 0, 0, 0, 4, 8, 3, 0, 0, 0, 113, 237, 5, 114, 0, 0, 0, 27, 73, 68, 65, 84, 120, 156, 99, 96, 224,
    102, 103, 230, 99, 0, 98, 46, 54, 6, 32, 102, 226, 101, 0, 98, 78, 86, 0, 7, 57, 0, 156, 231, 101, 65, 217, 0, 0, 0, 0,
    73, 69, 78, 68, 174, 66, 96, 130, 137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 5, 0, 0,
    0, 4, 8, 2, 0, 0, 0, 201, 81, 98, 23, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
};
static const struct { const char *name; DWORD size; } files[] = {
    {"plain", 94}, {"dense", 136}, {"indexed", 159}, {"after", 144}, {"between", 165}, {"split", 156}, {"missing", 84}, {"nodata", 45},
};
#define FILES 8
#define TEXT 1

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
static void made(int early) {
    void *decoder = NULL, *frame = NULL;
    HRESULT hr;
    put("  calls:");
    hr = CALL4(wic, DECODER_STREAM, &mine, NULL, 0, &decoder);
    fail_read = fail_seek = 0;
    done("decoder", hr);
    if (hr != 0) {
        return;
    }
    put("  frame:");
    hr = CALL2(decoder, DECODER_FRAME, 0, &frame);
    done("frame", hr);
    if (hr == 0) {
        facts(frame);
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

/* メモリの上の文字の塊を持つ PNG のメタデータを名前で読む。 */
static void described(void) {
    static const unsigned short title[] = L"/tEXt/{str=Title}";
    DWORD i, at = 0, value[4] = {0, 0, 0, 0};
    void *stream = NULL, *decoder = NULL, *frame = NULL, *reader = NULL;
    HRESULT hr;
    for (i = 0; i < TEXT; i++) {
        at += files[i].size;
    }
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, 16, data + at, files[TEXT].size);
    CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder);
    CALL2(decoder, DECODER_FRAME, 0, &frame);
    CALL1(frame, FRAME_METADATA, &reader);
    hr = CALL2(reader, 5, title, value);
    line("name", (DWORD)hr);
    RELEASE(reader);
    RELEASE(frame);
    RELEASE(decoder);
    RELEASE(stream);
}

void entry(void) {
    DWORD n, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (n = 0; n < FILES; n++) {
        head(files[n].name, "made", 0);
        reset(n);
        made(0);
    }
    head(files[0].name, "early", 0);
    reset(0);
    made(1);
    head(files[0].name, "from", 7);
    reset(0);
    mine.at = 7;
    made(0);
    for (k = 1; k <= 8; k++) {
        head(files[0].name, "failread", k);
        reset(0);
        fail_read = k;
        made(0);
    }
    for (k = 1; k <= 26; k++) {
        head(files[0].name, "failseek", k);
        reset(0);
        fail_seek = k;
        made(0);
    }
    described();
    head(files[0].name, "described", 0);
    reset(0);
    made(0);
    ExitProcess(42);
}
