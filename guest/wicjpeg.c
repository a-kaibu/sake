/*
 * JPEG の読み方の測定: guest/wicjpeg.h のファイルごとに、デコーダーを作る答え、絵の数・大きさ・形式・解像度・パレットと、全ての画素の
 * CopyPixels の答えと中身の FNV-1a を書く。
 */
#include "wicfile.h"
#include "wicjpeg.h"

static unsigned char pixels[24 * 24 * 1024];

/* 全ての画素を一度に写し、答えと、行を続けて並べた中身の FNV-1a を書く。 */
static void hashed(void *frame, DWORD w, DWORD h, DWORD bits) {
    DWORD stride = (w * bits + 7) / 8, hash = 2166136261u, i;
    if (stride * h > sizeof pixels) {
        return;
    }
    fill(pixels, 0xcc, stride * h);
    show("  pixels", CALL4(frame, COPY_PIXELS, NULL, stride, stride * h, pixels));
    for (i = 0; i < stride * h; i++) {
        hash = (hash ^ pixels[i]) * 16777619u;
    }
    line("  digest", hash);
}

void entry(void) {
    DWORD i, at = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < sizeof files / sizeof *files; i++) {
        void *decoder, *frame = FILL;
        DWORD count = FILLED, w, h, bits;
        put(files[i].name);
        put("\r\n");
        decoder = decoder_of(small + at, files[i].size);
        at += files[i].size;
        if (placed(decoder) != 1) {
            continue;
        }
        CALL1(decoder, DECODER_COUNT, &count);
        line("  count", count);
        if (show("  frame", CALL2(decoder, DECODER_FRAME, 0, &frame)) == 0) {
            outline(frame, &w, &h, &bits);
            hashed(frame, w, h, bits);
            RELEASE(frame);
        }
        RELEASE(decoder);
        SetLastError(MARK);
    }
    RELEASE(wic);
    ExitProcess(42);
}
