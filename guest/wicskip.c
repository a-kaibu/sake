/*
 * JPEG の絵を、行を飛ばして写す測定。縦に粗い部品の絵では、飛ばした先に前の行が残ることがある。
 * 初めの行を写してから離れた行を写し、続きとさらに離れた行を写す。ファイルは wicjpeg.h の中の、縦や横に粗い部品を持つもの。
 */
#include "wicfile.h"
#include "wicjpeg.h"

static unsigned char pixels[4096];

static void copied(const char *name, void *frame, DWORD y, DWORD w, DWORD h, DWORD bits) {
    DWORD hash = 2166136261u, i, row = (w * bits + 7) / 8;
    WICRECT rect;
    HRESULT hr;
    rect.x = 0;
    rect.y = (int)y;
    rect.w = (int)w;
    rect.h = (int)h;
    fill(pixels, 0xcc, row * h);
    hr = CALL4(frame, COPY_PIXELS, &rect, row, row * h, pixels);
    for (i = 0; i < row * h; i++) {
        hash = (hash ^ pixels[i]) * 16777619u;
    }
    put(name);
    put(" ");
    put_hex(y);
    put(",");
    put_hex(h);
    put(" ");
    put_hex((DWORD)hr);
    put(" ");
    put_hex(hash);
    put("\r\n");
}

static int starts(const char *name, const char *with) {
    while (*with != 0) {
        if (*name++ != *with++) {
            return 0;
        }
    }
    return 1;
}

/* first 行目を写してから、y 行目からの 5 行、二行飛ばした 1 行を写す。 */
static void skipped(const unsigned char *data, DWORD size, DWORD first, DWORD y, DWORD w, DWORD h, DWORD bits) {
    void *stream = NULL, *decoder = NULL, *frame = NULL;
    DWORD tall = h - y > 5 ? 5 : h - y;
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, data, size);
    CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder);
    RELEASE(stream);
    CALL2(decoder, DECODER_FRAME, 0, &frame);
    copied("new", frame, first, w, 1, bits);
    copied(" on", frame, y, w, tall, bits);
    if (y + tall + 2 < h) {
        copied(" far", frame, y + tall + 2, w, 1, bits);
    }
    RELEASE(frame);
    RELEASE(decoder);
}

void entry(void) {
    DWORD i, at = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < sizeof files / sizeof *files; at += files[i++].size) {
        void *decoder, *frame = NULL;
        DWORD w, h, bits, y, first;
        if (!starts(files[i].name, "sampled-") && !starts(files[i].name, "progressive-420") && !starts(files[i].name, "420-17x18")) {
            continue;
        }
        put(files[i].name);
        put("\r\n");
        decoder = decoder_of(small + at, files[i].size);
        if (decoder == NULL) {
            continue;
        }
        CALL2(decoder, DECODER_FRAME, 0, &frame);
        outline(frame, &w, &h, &bits);
        RELEASE(frame);
        RELEASE(decoder);
        for (y = 1; y < h; y++) {
            for (first = 0; first < 4 && first < y; first++) {
                skipped(small + at, files[i].size, first, y, w, h, bits);
            }
            /* 終わりの行から戻る。 */
            skipped(small + at, files[i].size, h - 1, y, w, h, bits);
        }
    }
    RELEASE(wic);
    ExitProcess(42);
}
