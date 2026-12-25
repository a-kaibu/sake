/*
 * GIF のデコーダーを作った後に初めてする一つのことごとの流れの位置と、無い絵を探した後に絵の数を数え直すときの流れの位置の測定。
 */
#include "wicmade.h"

/* 作った後に初めてする一つのことごとの位置。二つ目の絵は 8193、三つ目の絵は 16385 の近く。 */
static void first(DWORD what) {
    static const char *const names[] = {"container", "palette", "frame 0", "frame 1", "frame 2", "frame 3", "count", "metadata", "preview", "size"};
    static const unsigned char trailer[] = {0x3b};
    void *stream = NULL, *decoder = NULL, *object = NULL;
    DWORD size, i;
    GUID guid;
    const unsigned char *from = base(2, &size);
    len = 0;
    add(from, 25);
    add(shot, sizeof shot);
    add_notes(8193 - len);
    add(shot, sizeof shot);
    add_notes(16385 - len);
    add(shot, sizeof shot);
    add(trailer, 1);
    add_tail();
    put("first\r\n");
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, made, len);
    SetLastError(MARK);
    at(stream, "decoder", CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder));
    for (i = 0; i < 2; i++) {
        HRESULT hr;
        DWORD pair[2];
        object = NULL;
        if (what == 0) {
            hr = CALL1(decoder, DECODER_CONTAINER, &guid);
        } else if (what == 1) {
            void *palette = NULL;
            CALL1(wic, NEW_PALETTE, &palette);
            SetLastError(MARK);
            hr = CALL1(decoder, DECODER_PALETTE, palette);
            RELEASE(palette);
        } else if (what < 6) {
            hr = CALL2(decoder, DECODER_FRAME, what - 2, &object);
        } else if (what == 6) {
            hr = CALL1(decoder, DECODER_COUNT, pair);
        } else if (what == 7) {
            hr = CALL1(decoder, DECODER_METADATA, &object);
        } else if (what == 8) {
            hr = CALL1(decoder, DECODER_PREVIEW, &object);
        } else {
            CALL2(decoder, DECODER_FRAME, 0, &object);
            at(stream, "frame", 0);
            hr = CALL2(object, GET_SIZE, pair, pair + 1);
        }
        at(stream, names[what], hr);
        if (object != NULL && what != 8) {
            if (what == 7) {
                static const WCHAR name[] = {'/', 'l', 'o', 'g', 's', 'c', 'r', 'd', 'e', 's', 'c', '/', 'W', 'i', 'd', 't', 'h', 0};
                at(stream, "get", CALL2(object, READER_GET, name, NULL));
            }
            RELEASE(object);
        }
    }
    at(stream, "frame 1", CALL2(decoder, DECODER_FRAME, 1, &object));
    RELEASE(object);
    at(stream, "count", CALL1(decoder, DECODER_COUNT, &size));
    at(stream, "frame 3", CALL2(decoder, DECODER_FRAME, 3, &object));
    at(stream, "count", CALL1(decoder, DECODER_COUNT, &size));
    RELEASE(decoder);
    RELEASE(stream);
}

/* 二つ目の絵を edge に置き、その後に gap バイトの注釈と mark を置いた GIF の、無い絵を探した後の数え直し。 */
static void recounted(DWORD edge, DWORD gap, unsigned char mark, DWORD order) {
    static const char *const names[] = {"frame 99", "count", "frame 99", "count", "frame 1", "count"};
    void *stream = NULL, *decoder = NULL;
    DWORD size, i;
    const unsigned char *from = base(2, &size);
    len = 0;
    add(from, 25);
    add(shot, sizeof shot);
    add_notes(edge - len);
    add(shot, sizeof shot);
    add_notes(gap);
    add(&mark, 1);
    line("end", len);
    add_tail();
    line("edge", edge);
    line("gap", gap);
    line("mark", mark);
    line("order", order);
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, made, len);
    SetLastError(MARK);
    at(stream, "decoder", CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder));
    for (i = order; i < 6; i++) {
        if (i == 1 || i == 3 || i == 5) {
            DWORD count = FILLED;
            at(stream, names[i], CALL1(decoder, DECODER_COUNT, &count));
            line("    count", count);
        } else {
            void *object = NULL;
            at(stream, names[i], CALL2(decoder, DECODER_FRAME, i == 4 ? 1 : 99, &object));
            line("    object", object != NULL);
            if (object != NULL) {
                DWORD pair[2] = {FILLED, FILLED};
                at(stream, "size", CALL2(object, GET_SIZE, pair, pair + 1));
                line("    width", pair[0]);
                RELEASE(object);
                SetLastError(MARK);
            }
        }
    }
    RELEASE(decoder);
    RELEASE(stream);
}

void entry(void) {
    static const DWORD edges[] = {60, 4000, 8193}, gaps[] = {0, 300, 5000, 9000};
    DWORD k, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (k = 0; k < 10; k++) {
        /* 途中の絵を飛ばして終わりの印に着くと、Windows は中身の無い絵を返す (docs/measured/windowscodecs.md)。 */
        if (k != 5) {
            first(k);
        }
    }
    for (k = 0; k < 3; k++) {
        for (i = 0; i < 4; i++) {
            recounted(edges[k], gaps[i], 0x3b, 4);
            recounted(edges[k], gaps[i], 0x77, 0);
            recounted(edges[k], gaps[i], 0x77, 4);
        }
    }
    RELEASE(wic);
    ExitProcess(42);
}
