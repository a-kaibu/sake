/*
 * 回数の塊の無い繰り返しの拡張を持つ GIF の測定: 拡張が絵の前・間・後にあるときの、絵の数と幅と、全体と絵ごとのメタデータを書く。
 */
#include "wicmade.h"

static void *stream;

#define NAMED 0x21, 0xff, 11, 'N', 'E', 'T', 'S', 'C', 'A', 'P', 'E', '2', '.', '0'

/* 0 の後を小さい塊として読むと、次の絵を飛ばして [61] の絵に着く。 */
static const unsigned char land[80] = {NAMED, 0, 0x2c, [20] = 9, [61] = 0x2c, [66] = 2, [68] = 1, [71] = 2, [72] = 2, [73] = 0x44, [74] = 1};
static const unsigned char counted[] = {NAMED, 0, 3, 1, 5, 0, 0};
static const unsigned char twice[] = {NAMED, 0, 0};
static const unsigned char three[] = {NAMED, 0, 0, 0, 7};
static const unsigned char trailer[] = {NAMED, 0, 0x3b};
static const unsigned char late[] = {NAMED, 1, 1, 0, 3, 1, 5, 0, 0};
static const struct {
    const char *name;
    const unsigned char *bytes;
    DWORD size;
} tails[] = {
    {"land", land, sizeof land},    {"counted", counted, sizeof counted}, {"twice", twice, sizeof twice},
    {"three", three, sizeof three}, {"trailer", trailer, sizeof trailer}, {"late", late, sizeof late},
};

/* 絵を before 枚と、拡張と、絵を after 枚並べる。 */
static void tried(DWORD which, DWORD before, DWORD after) {
    static const unsigned char end = 0x3b;
    void *decoder = NULL, *frame, *reader;
    DWORD size, i, frames = 0, area[2];
    const unsigned char *from = base(2, &size);
    len = 0;
    add(from, 25);
    for (i = 0; i < before; i++) {
        add(shot, sizeof shot);
    }
    add(tails[which].bytes, tails[which].size);
    for (i = 0; i < after; i++) {
        add(shot, sizeof shot);
    }
    add(&end, 1);
    put("open ");
    put(tails[which].name);
    put(" before=");
    put_hex(before);
    put(" after=");
    put_hex(after);
    put("\r\n");
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, made, len);
    SetLastError(MARK);
    at(stream, "decoder", CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder));
    if (decoder != NULL) {
        at(stream, "count", CALL1(decoder, DECODER_COUNT, &frames));
        line("    count", frames);
        if (show(" whole", CALL1(decoder, DECODER_METADATA, &reader)) == 0) {
            walk(reader, 1);
            RELEASE(reader);
        }
        for (i = 0; i < frames; i++) {
            at(stream, "frame", CALL2(decoder, DECODER_FRAME, i, &frame));
            CALL2(frame, GET_SIZE, area, area + 1);
            line("    width", area[0]);
            if (show(" frame", CALL1(frame, FRAME_METADATA, &reader)) == 0) {
                walk(reader, 1);
                RELEASE(reader);
            }
            RELEASE(frame);
        }
        at(stream, "missing", CALL2(decoder, DECODER_FRAME, frames, &frame));
        RELEASE(decoder);
    }
    RELEASE(stream);
    SetLastError(MARK);
}

void entry(void) {
    DWORD which, before, after;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (which = 0; which < sizeof tails / sizeof *tails; which++) {
        for (before = 0; before < 3; before++) {
            for (after = 0; after < 3; after++) {
                tried(which, before, after);
            }
        }
    }
    ExitProcess(42);
}
