/*
 * wicpixels と wicpixfail の、流れとファイルの組み立てと写し。
 */
#include "wic.h"

#define WIDE 100
#define HIGH 60
#define STRIDE (WIDE * 3)

static unsigned char file[60000], raw[40000], zipped[40000], pixels[STRIDE * HIGH];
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


static DWORD crc_of(const unsigned char *p, DWORD n) {
    DWORD c = 0xffffffffu, i, k;
    for (i = 0; i < n; i++) {
        c ^= p[i];
        for (k = 0; k < 8; k++) {
            c = (c >> 1) ^ (0xedb88320u & (0u - (c & 1)));
        }
    }
    return ~c;
}
static DWORD big(DWORD at, DWORD value) {
    file[at] = (unsigned char)(value >> 24);
    file[at + 1] = (unsigned char)(value >> 16);
    file[at + 2] = (unsigned char)(value >> 8);
    file[at + 3] = (unsigned char)value;
    return at + 4;
}
static DWORD chunk(DWORD at, const char *name, const unsigned char *body, DWORD len) {
    DWORD i, start;
    at = big(at, len);
    start = at;
    for (i = 0; i < 4; i++) {
        file[at++] = (unsigned char)name[i];
    }
    for (i = 0; i < len; i++) {
        file[at++] = body[i];
    }
    return big(at, crc_of(file + start, len + 4));
}

/* 行の頭を 0 にした、乱数の画素の行を流れに足す。 */
static DWORD lines(DWORD at, DWORD wide, DWORD high) {
    static DWORD seed = 7;
    DWORD x, y;
    for (y = 0; y < high && wide != 0; y++) {
        raw[at++] = 0;
        for (x = 0; x < wide * 3; x++) {
            seed = seed * 1103515245u + 12345u;
            raw[at++] = (unsigned char)((seed >> 16) & 63);
        }
    }
    return at;
}

/* ファイルを組み立てる。`part` は画素の塊の大きさ、`laced` は組み込んだ順。 */
static DWORD build(DWORD part, int laced) {
    static const unsigned char signature[] = {137, 80, 78, 71, 13, 10, 26, 10};
    static const unsigned char passes[7][4] = {{0, 0, 8, 8}, {4, 0, 8, 8}, {0, 4, 4, 8}, {2, 0, 4, 4},
                                               {0, 2, 2, 4}, {1, 0, 2, 2}, {0, 1, 1, 2}};
    unsigned char header[13] = {0, 0, 0, WIDE, 0, 0, 0, HIGH, 8, 2, 0, 0, 0};
    DWORD i, at = 0, length = 0, size = 0, one = 1, sum = 0, done_ = 0;
    if (laced) {
        for (i = 0; i < 7; i++) {
            length = lines(length, (WIDE - passes[i][0] + passes[i][2] - 1) / passes[i][2],
                           (HIGH - passes[i][1] + passes[i][3] - 1) / passes[i][3]);
        }
    } else {
        length = lines(0, WIDE, HIGH);
    }
    zipped[size++] = 0x78;
    zipped[size++] = 0x01;
    zipped[size++] = 1;
    zipped[size++] = (unsigned char)length;
    zipped[size++] = (unsigned char)(length >> 8);
    zipped[size++] = (unsigned char)~length;
    zipped[size++] = (unsigned char)(~length >> 8);
    for (i = 0; i < length; i++) {
        zipped[size++] = raw[i];
        one = (one + raw[i]) % 65521;
        sum = (sum + one) % 65521;
    }
    zipped[size++] = (unsigned char)(sum >> 8);
    zipped[size++] = (unsigned char)sum;
    zipped[size++] = (unsigned char)(one >> 8);
    zipped[size++] = (unsigned char)one;
    for (i = 0; i < 8; i++) {
        file[at++] = signature[i];
    }
    header[12] = (unsigned char)laced;
    at = chunk(at, "IHDR", header, 13);
    while (done_ < size) {
        DWORD next = size - done_ < part ? size - done_ : part;
        at = chunk(at, "IDAT", zipped + done_, next);
        done_ += next;
    }
    return chunk(at, "IEND", file, 0);
}

static DWORD digest(const unsigned char *p, DWORD n) {
    DWORD i, h = 2166136261u;
    for (i = 0; i < n; i++) {
        h = (h ^ p[i]) * 16777619u;
    }
    return h;
}

/* デコーダーと一つ目の絵を作る。流れの呼び出しは書かない所まで進めて、改行する。 */
static void *opened(DWORD size, void **decoder) {
    void *frame = NULL;
    mine.table = table;
    mine.data = file;
    mine.size = size;
    mine.at = 0;
    mine.refs = 1;
    put("  open:");
    CALL4(wic, DECODER_STREAM, &mine, NULL, 0, decoder);
    CALL2(*decoder, DECODER_FRAME, 0, &frame);
    put("\r\n");
    return frame;
}

static void rows(void *frame, int y, int high) {
    DWORD i;
    int rect[4];
    HRESULT hr;
    rect[0] = 0;
    rect[1] = y;
    rect[2] = WIDE;
    rect[3] = high;
    for (i = 0; i < STRIDE * (DWORD)high; i++) {
        pixels[i] = 0xCD;
    }
    put(" y");
    num((DWORD)y);
    put("+");
    num((DWORD)high);
    put(":");
    hr = CALL4(frame, COPY_PIXELS, rect, STRIDE, sizeof(pixels), pixels);
    fail_read = fail_seek = 0;
    put(" =");
    put_hex((DWORD)hr);
    put(" sum=");
    put_hex(digest(pixels, STRIDE * (DWORD)high));
    put(" at=");
    num(mine.at);
    put("\r\n");
}

static void closed(void *frame, void *decoder) {
    put("  release:");
    RELEASE(frame);
    RELEASE(decoder);
    put(" refs=");
    num(mine.refs);
    put("\r\n");
}

