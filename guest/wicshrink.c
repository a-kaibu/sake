/*
 * JPEG の絵を源にした、大きさの変換と向きの変換の測定。大きさの変換は JPEG を 1/2・1/4・1/8 に縮めて読むので、答えの大きさごとの
 * 画素を書く。間に別の物を挟んだときと、行を分けて写したときも書く。ファイルは wicshrink.h。
 */
#include "wicfile.h"
#include "wicshrink.h"

static unsigned char pixels[8192];

/* source の y 行目からの h 行を写し、答えと中身の FNV-1a を書く。 */
static void hashed(void *source, DWORD y, DWORD w, DWORD h, DWORD bits) {
    DWORD row = (w * bits + 7) / 8, hash = 2166136261u, i;
    WICRECT rect;
    HRESULT hr;
    rect.x = 0;
    rect.y = (int)y;
    rect.w = (int)w;
    rect.h = (int)h;
    fill(pixels, 0xcc, row * h);
    hr = CALL4(source, COPY_PIXELS, &rect, row, row * h, pixels);
    for (i = 0; i < row * h; i++) {
        hash = (hash ^ pixels[i]) * 16777619u;
    }
    put(" ");
    put_hex((DWORD)hr);
    put(" ");
    put_hex(hash);
}

static void *scaled(void *source, DWORD w, DWORD h, DWORD mode) {
    void *made = NULL;
    HRESULT hr;
    CALL1(wic, NEW_SCALER, &made);
    hr = CALL4(made, INITIALIZE, source, w, h, mode);
    put("  scale=");
    put_hex(w);
    put(",");
    put_hex(h);
    put(" ");
    put_hex(mode);
    put(" ");
    put_hex((DWORD)hr);
    return made;
}

static void scales(void *frame, DWORD w, DWORD h, DWORD bits) {
    static const DWORD modes[] = {0, 1, 2, 3, 4};
    DWORD n, i;
    for (n = 1; n <= w + 1; n += n < 6 ? 1 : 3) {
        DWORD high = (h * n + w - 1) / w;
        for (i = 0; i < sizeof modes / sizeof *modes; i++) {
            void *made = scaled(frame, n, high, modes[i]);
            hashed(made, 0, n, high, bits);
            RELEASE(made);
            put("\r\n");
        }
    }
    /* 幅と高さの割合が違う大きさ。 */
    for (i = 0; i < 2; i++) {
        void *made = scaled(frame, i ? w : 2, i ? 2 : h, 0);
        hashed(made, 0, i ? w : 2, i ? 2 : h, bits);
        RELEASE(made);
        put("\r\n");
    }
}

/* 一つの大きさの変換を、一行ずつと、戻って写す。 */
static void bands(void *frame, DWORD w, DWORD h, DWORD bits) {
    DWORD mode, y, wide = (w + 1) / 2, high = (h + 1) / 2;
    for (mode = 0; mode < 4; mode += 3) {
        void *made = scaled(frame, wide, high, mode);
        for (y = 0; y < high; y++) {
            hashed(made, y, wide, 1, bits);
        }
        hashed(made, 1, wide, 1, bits);
        hashed(frame, 0, w, h, bits);
        hashed(made, 0, wide, high, bits);
        RELEASE(made);
        put("\r\n");
    }
}

/* 間に、切り抜き・変換器・向きの変換・ビットマップを挟む。 */
static void through(void *frame, DWORD w, DWORD h, DWORD bits) {
    DWORD way;
    for (way = 0; way < 7; way++) {
        void *middle = NULL, *made;
        WICRECT whole = {0, 0, 0, 0};
        GUID format;
        HRESULT hr;
        whole.w = (int)w;
        whole.h = (int)h;
        CALL1(frame, GET_FORMAT, &format);
        switch (way) {
        case 0:
            CALL1(wic, NEW_CLIPPER, &middle);
            hr = CALL2(middle, INITIALIZE, frame, &whole);
            break;
        case 1:
            CALL1(wic, NEW_CONVERTER, &middle);
            hr = CALL7(middle, INITIALIZE, frame, &format, 0, NULL, 0, 0, 0);
            break;
        case 2:
        case 3:
            CALL1(wic, NEW_FLIP, &middle);
            hr = CALL2(middle, INITIALIZE, frame, way == 2 ? 0 : 8);
            break;
        default:
            hr = CALL3(wic, NEW_BITMAP_SOURCE, frame, way - 4, &middle);
            break;
        }
        line(" through", way);
        show("  made", hr);
        made = scaled(middle, 2, 2, 0);
        hashed(made, 0, 2, 2, bits);
        RELEASE(made);
        put("\r\n");
        made = scaled(middle, 2, 2, 3);
        hashed(made, 0, 2, 2, bits);
        RELEASE(made);
        put("\r\n");
        RELEASE(middle);
    }
}

static void turns(void *frame, DWORD w, DWORD h, DWORD bits) {
    static const DWORD ways[] = {0, 1, 2, 3, 8, 16, 9, 17, 24};
    DWORD i;
    for (i = 0; i < sizeof ways / sizeof *ways; i++) {
        void *made = NULL;
        int turned = (ways[i] & 1) != 0;
        CALL1(wic, NEW_FLIP, &made);
        CALL2(made, INITIALIZE, frame, ways[i]);
        put("  turn=");
        put_hex(ways[i]);
        hashed(made, 0, turned ? h : w, turned ? w : h, bits);
        hashed(made, 1, turned ? h : w, 1, bits);
        hashed(made, 0, turned ? h : w, 1, bits);
        put("\r\n");
        RELEASE(made);
    }
}

void entry(void) {
    DWORD i, at = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < sizeof files / sizeof *files; i++) {
        void *decoder, *frame = NULL;
        DWORD w, h, bits;
        put(files[i].name);
        put("\r\n");
        decoder = decoder_of(small + at, files[i].size);
        at += files[i].size;
        CALL2(decoder, DECODER_FRAME, 0, &frame);
        outline(frame, &w, &h, &bits);
        scales(frame, w, h, bits);
        bands(frame, w, h, bits);
        through(frame, w, h, bits);
        turns(frame, w, h, bits);
        RELEASE(frame);
        RELEASE(decoder);
    }
    RELEASE(wic);
    ExitProcess(42);
}
