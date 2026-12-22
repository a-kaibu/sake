/*
 * 圧縮の誤りで失う PNG の行の測定: 圧縮しない区画だけの流れをゲストで組み、誤りの位置・行の幅・画素の塊の分け方ごとに、残った行の数を
 * 書く。大きさの上限も書く。
 */
#include "wicfile.h"

static unsigned char work[400000];
static unsigned char pixels[200000];
static DWORD used, at_length;

static void one(DWORD value) {
    work[used++] = (unsigned char)value;
}

static void four(DWORD value) {
    one(value >> 24);
    one(value >> 16);
    one(value >> 8);
    one(value);
}

static void begin(const char *name) {
    at_length = used;
    four(0);
    while (*name != 0) {
        one((unsigned char)*name++);
    }
}

static void end(void) {
    DWORD now = used;
    used = at_length;
    four(now - at_length - 8);
    used = now;
    four(0);
}

static void header(DWORD w, DWORD h, DWORD depth, DWORD laced) {
    static const unsigned char signature[8] = {0x89, 'P', 'N', 'G', 13, 10, 26, 10};
    DWORD i;
    used = 0;
    for (i = 0; i < 8; i++) {
        one(signature[i]);
    }
    begin("IHDR");
    four(w);
    four(h);
    one(depth);
    one(0);
    one(0);
    one(0);
    one(laced);
    end();
}

/* count バイトの流れの、破れ方。 */
#define SOUND 0
#define BAD_SUM 1
#define BAD_BLOCK 2
#define ENDS 3

/* 幅 w、高さ h の 1 画素 1 バイトの絵の流れを、block バイトずつの圧縮しない区画で、count バイトまで置く。split バイトで画素の塊を分ける。 */
static int woven_head(DWORD at);

static void stream(DWORD w, DWORD count, DWORD block, DWORD how, DWORD split) {
    DWORD i, a = 1, b = 0, left = 0, start;
    begin("IDAT");
    start = used;
    one(0x78);
    one(0x9c);
    for (i = 0; i < count; i++) {
        DWORD value = (w == 0xffffffffu ? woven_head(i) : i % (w + 1) == 0) ? 0 : 0x5a;
        if (left == 0) {
            left = count - i < block ? count - i : block;
            one(how != BAD_BLOCK && how != ENDS && left == count - i);
            one(left);
            one(left >> 8);
            one(~left);
            one(~left >> 8);
        }
        one(value);
        left--;
        a = (a + value) % 65521;
        b = (b + a) % 65521;
    }
    if (how == BAD_BLOCK) {
        one(7);
    }
    if (how == BAD_SUM || how == SOUND) {
        four((b << 16 | a) ^ (how == BAD_SUM));
    }
    end();
    if (split != 0 && used - 4 - start > split) {
        /* 終わりの split バイトを、二つ目の塊に移す。 */
        DWORD size = used - 4 - start;
        unsigned char tail[64];
        for (i = 0; i < split; i++) {
            tail[i] = work[start + size - split + i];
        }
        used = start + size - split;
        end();
        begin("IDAT");
        for (i = 0; i < split; i++) {
            one(tail[i]);
        }
        end();
    }
    begin("IEND");
    end();
}

/* 残った行の数。中身が行ごとに揃っていなければ 0x80000000 を足す。 */
static DWORD kept(DWORD w, DWORD h) {
    void *flow = NULL, *decoder = NULL, *frame = NULL;
    DWORD y, x, rows = 0, mixed = 0, gone = 0;
    HRESULT hr;
    CALL1(wic, NEW_STREAM, &flow);
    CALL2(flow, STREAM_FROM_MEMORY, work, used);
    hr = CALL4(wic, DECODER_STREAM, flow, NULL, 0, &decoder);
    RELEASE(flow);
    if (hr != 0) {
        return (DWORD)hr;
    }
    CALL2(decoder, DECODER_FRAME, 0, &frame);
    fill(pixels, 0xcc, w * h);
    hr = CALL4(frame, COPY_PIXELS, NULL, w, w * h, pixels);
    RELEASE(frame);
    RELEASE(decoder);
    if (hr != 0) {
        return (DWORD)hr;
    }
    for (y = 0; y < h; y++) {
        DWORD full = 0;
        for (x = 0; x < w; x++) {
            full += pixels[y * w + x] == 0x5a;
        }
        if (full == w && !gone) {
            rows++;
        } else if (full != 0) {
            mixed = 0x80000000u;
            gone = 1;
        } else {
            gone = 1;
        }
    }
    return rows | mixed;
}

/* 組み込んだ順の絵の、行の頭も入れたバイト数。at が行の頭なら *head を立てる。 */
static DWORD woven_w, woven_h;
static DWORD woven_scan(DWORD w, DWORD h, DWORD at, int *head) {
    static const unsigned char passes[7][4] = {{0, 0, 8, 8}, {4, 0, 8, 8}, {0, 4, 4, 8}, {2, 0, 4, 4}, {0, 2, 2, 4}, {1, 0, 2, 2}, {0, 1, 1, 2}};
    DWORD i, total = 0;
    for (i = 0; i < 7; i++) {
        DWORD across = w > passes[i][0] ? (w - passes[i][0] + passes[i][2] - 1) / passes[i][2] : 0;
        DWORD down = h > passes[i][1] ? (h - passes[i][1] + passes[i][3] - 1) / passes[i][3] : 0;
        if (across != 0 && down != 0) {
            DWORD size = (across + 1) * down;
            if (at >= total && at < total + size && (at - total) % (across + 1) == 0) {
                *head = 1;
            }
            total += size;
        }
    }
    return total;
}

static int woven_head(DWORD at) {
    int head = 0;
    woven_scan(woven_w, woven_h, at, &head);
    return head;
}

static DWORD woven_size(DWORD w, DWORD h) {
    int head;
    woven_w = w;
    woven_h = h;
    return woven_scan(w, h, 0, &head);
}

/* 中身のある画素の数。 */
static DWORD touched(DWORD w, DWORD h) {
    void *flow = NULL, *decoder = NULL, *frame = NULL;
    DWORD i, count = 0;
    HRESULT hr;
    CALL1(wic, NEW_STREAM, &flow);
    CALL2(flow, STREAM_FROM_MEMORY, work, used);
    hr = CALL4(wic, DECODER_STREAM, flow, NULL, 0, &decoder);
    RELEASE(flow);
    if (hr != 0) {
        return (DWORD)hr;
    }
    CALL2(decoder, DECODER_FRAME, 0, &frame);
    fill(pixels, 0xcc, w * h);
    hr = CALL4(frame, COPY_PIXELS, NULL, w, w * h, pixels);
    RELEASE(frame);
    RELEASE(decoder);
    if (hr != 0) {
        return (DWORD)hr;
    }
    for (i = 0; i < w * h; i++) {
        count += pixels[i] == 0x5a;
    }
    return count;
}

/* 値の並びを、変わったところだけ書く。 */
static DWORD last;
static int first;
static void step(DWORD at, DWORD value) {
    if (first || value != last) {
        put(" ");
        put_hex(at);
        put(":");
        put_hex(value);
    }
    last = value;
    first = 0;
}

static void begin_line(const char *name, DWORD a, DWORD b) {
    put(name);
    put(" ");
    put_hex(a);
    put(" ");
    put_hex(b);
    first = 1;
}

void entry(void) {
    static const DWORD widths[] = {1, 5, 15, 31, 100, 254, 255, 256, 257, 511, 600, 1023, 1024, 2000, 4095, 5000, 8191, 8192, 9000};
    DWORD i, j, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    /* 誤りの位置ごとの、残った行。 */
    for (i = 0; i < sizeof widths / sizeof *widths; i++) {
        DWORD w = widths[i], h = 20000 / (w + 1) + 2;
        for (k = BAD_SUM; k <= ENDS; k++) {
            DWORD jump = w < 20 ? 257 : 509;
            begin_line("broken at", w, k);
            for (j = 1; j < h * (w + 1); j += jump) {
                header(w, h, 8, 0);
                stream(w, j, 65535, k, 0);
                step(j, kept(w, h));
            }
            for (j = h * (w + 1) > 5 ? h * (w + 1) - 5 : 1; j < h * (w + 1) + 5; j++) {
                header(w, h, 8, 0);
                stream(w, j, 65535, k, 0);
                step(j, kept(w, h));
            }
            put("\r\n");
        }
    }
    /* 小さい絵の、高さごと。 */
    for (i = 0; i < 8; i++) {
        begin_line("height", widths[i], 0);
        for (j = 1; j <= 1200 / (widths[i] + 1) + 3; j++) {
            header(widths[i], j, 8, 0);
            stream(widths[i], j * (widths[i] + 1), 65535, BAD_SUM, 0);
            step(j, kept(widths[i], j));
        }
        put("\r\n");
    }
    /* 1 バイトずつの誤りの位置。 */
    for (i = 0; i < 6; i++) {
        DWORD w = widths[i + 2];
        begin_line("each", w, 0);
        for (j = 1; j <= 1500; j++) {
            header(w, 1600 / (w + 1) + 1, 8, 0);
            stream(w, j, 65535, BAD_BLOCK, 0);
            step(j, kept(w, 1600 / (w + 1) + 1));
        }
        put("\r\n");
    }
    /* 終わりの塊に移すバイト数。 */
    for (i = 2; i < 12; i += 3) {
        DWORD w = widths[i];
        begin_line("split", w, 0);
        for (j = 0; j < 60; j++) {
            header(w, 10, 8, 0);
            stream(w, 10 * (w + 1), 65535, BAD_SUM, j);
            step(j, kept(w, 10));
        }
        put("\r\n");
    }
    /* 画素の塊の長さ: 一行 99 画素の絵を、区画の長さを変えて伸ばす。 */
    begin_line("length", 99, 0);
    for (j = 700; j <= 1400; j++) {
        DWORD size = 200 * 100, blocks = j;
        header(99, 200, 8, 0);
        stream(99, size, size / blocks, BAD_SUM, 0);
        step(used, kept(99, 200));
    }
    put("\r\n");
    begin_line("tall", 99, 0);
    for (j = 40; j <= 1900; j++) {
        header(99, j, 8, 0);
        stream(99, j * 100, 65535, BAD_SUM, 0);
        step(j, j - kept(99, j));
    }
    put("\r\n");
    /* 二つの画素の塊の境: 初めの塊の長さを変える。 */
    for (i = 0; i < 2; i++) {
        begin_line("second", i, 0);
        for (j = 300; j <= 12000; j += 97) {
            DWORD k2, count = 20000 + i * 1300, body;
            header(99, count / 100, 8, 0);
            stream(99, count, 65535, BAD_SUM, 0);
            /* 塊の見出し (33 バイト目から) の後の j バイトで分ける。 */
            body = used - 12 - 4 - 41;
            for (k2 = used; k2-- > 41 + j;) {
                work[k2 + 12] = work[k2];
            }
            used = 33;
            four(j);
            used = 41 + j;
            four(0);
            four(body - j);
            one('I');
            one('D');
            one('A');
            one('T');
            used = 41 + 12 + body + 4 + 12;
            step(j, kept(99, count / 100));
        }
        put("\r\n");
    }
    /* 組み込んだ順の絵: 誤りの位置ごとの、中身のある画素の数。 */
    for (i = 0; i < 4; i++) {
        static const DWORD edges[][2] = {{8, 8}, {33, 17}, {64, 64}, {130, 70}};
        for (k = SOUND; k <= ENDS; k++) {
            begin_line("woven", edges[i][0], k);
            for (j = 0; j <= woven_size(edges[i][0], edges[i][1]) + 3; j += i < 2 ? 1 : 7) {
                header(edges[i][0], edges[i][1], 8, 1);
                stream(0xffffffff, j, 65535, k, 0);
                step(j, touched(edges[i][0], edges[i][1]));
            }
            put("\r\n");
        }
    }
    /* 辺の長さの上限。 */
    for (i = 0; i < 3; i++) {
        static const DWORD kinds[][2] = {{1, 0}, {8, 0}, {16, 6}};
        for (k = 0; k < 2; k++) {
            DWORD low = 1, high = 2000000;
            begin_line("largest", kinds[i][0], k);
            while (high - low > 1) {
                DWORD middle = (low + high) / 2;
                void *flow = NULL, *decoder = NULL;
                HRESULT hr;
                header(k ? 1 : middle, k ? middle : 1, kinds[i][0], 0);
                work[25] = (unsigned char)kinds[i][1];
                stream(9, 10, 10, SOUND, 0);
                CALL1(wic, NEW_STREAM, &flow);
                CALL2(flow, STREAM_FROM_MEMORY, work, used);
                hr = CALL4(wic, DECODER_STREAM, flow, NULL, 0, &decoder);
                if (decoder != NULL) {
                    RELEASE(decoder);
                }
                RELEASE(flow);
                if (hr == 0) {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            put(" ");
            put_hex(low);
            put("\r\n");
        }
    }
    RELEASE(wic);
    ExitProcess(42);
}
