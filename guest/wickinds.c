/*
 * 絵のファイルの中身の書き方ごとの、IWICMetadataQueryReader が並べる名前と値の測定: 長さの違う塊・重なる塊・壊れた塊・知らない塊と、
 * 並びの順。流れの位置も書く。ファイルは wickinds.h。
 */
#include "wicmeta.h"
#include "wickinds.h"

static void where(void *stream) {
    DWORD at[2] = {FILLED, FILLED};
    CALL4(stream, STREAM_SEEK, 0, 0, 1, at);
    line("  at", at[0]);
    SetLastError(MARK);
}

static void read_all(void *owner, DWORD slot, void *stream) {
    void *reader = FILL;
    if (show(" reader", CALL1(owner, slot, &reader)) == 0) {
        where(stream);
        walk(reader, 1);
        RELEASE(reader);
        where(stream);
    }
}

void entry(void) {
    DWORD i, n, at = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < sizeof files / sizeof *files; i++) {
        void *stream = NULL, *decoder = NULL, *frame;
        DWORD frames = 0;
        put(files[i].name);
        put("\r\n");
        CALL1(wic, NEW_STREAM, &stream);
        CALL2(stream, STREAM_FROM_MEMORY, small + at, files[i].size);
        at += files[i].size;
        SetLastError(MARK);
        if (show(" decoder", CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder)) == 0) {
            where(stream);
            read_all(decoder, DECODER_METADATA, stream);
            CALL1(decoder, DECODER_COUNT, &frames);
            for (n = 0; n < frames && n < 3; n++) {
                frame = NULL;
                line(" number", n);
                show(" picture", CALL2(decoder, DECODER_FRAME, n, &frame));
                where(stream);
                if (frame != NULL) {
                    read_all(frame, FRAME_METADATA, stream);
                    RELEASE(frame);
                }
            }
            RELEASE(decoder);
        }
        RELEASE(stream);
    }
    RELEASE(wic);
    ExitProcess(42);
}
