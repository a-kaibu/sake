/*
 * 絵の後の区画を一バイトずつ短く切った GIF の測定: 無い番目の絵の答えを、数える前と後と、間の絵を通って探すときで書く。
 */
#include "wicmade.h"

static void *stream;

static const unsigned char tail[] = {0, 0x21, 0xf9, 4, 1, 0, 0, 2, 0, 0x21, 0xfe, 3, 'a', 'b', 'c', 2, 'd', 'e', 0,
    0x21, 0xff, 11, 'N', 'E', 'T', 'S', 'C', 'A', 'P', 'E', '2', '.', '0', 3, 1, 5, 0, 0,
    0x21, 0xff, 11, 'O', 'T', 'H', 'E', 'R', 'n', 'a', 'm', 'e', '1', '2', 2, 1, 5, 0,
    0x21, 0xff, 4, 'O', 'T', 'H', 'E', 0,
    0x21, 0x01, 12, 0, 0, 0, 0, 1, 0, 1, 0, 1, 1, 0, 1, 1, 'x', 0,
    0x21, 0x33, 2, 7, 7, 0,
    0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0x80, 1, 2, 3, 4, 5, 6, 9, 2, 0x44, 1, 0};

static void *opened(DWORD shots, DWORD cut) {
    DWORD size, i;
    void *decoder = NULL;
    const unsigned char *from = base(2, &size);
    len = 0;
    add(from, 25);
    for (i = 0; i < shots; i++) {
        add(shot, sizeof shot);
    }
    add(tail, cut);
    put("open shots=");
    put_hex(shots);
    put(" cut=");
    put_hex(cut);
    put("\r\n");
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, made, len);
    SetLastError(MARK);
    at(stream, "decoder", CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder));
    return decoder;
}

static void missing(void *decoder, DWORD number) {
    void *frame = FILL;
    at(stream, "frame", CALL2(decoder, DECODER_FRAME, number, &frame));
    if (placed(frame) == 1) {
        RELEASE(frame);
    }
}

void entry(void) {
    DWORD shots, cut, count;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (cut = 0; cut <= sizeof tail; cut++) {
        for (shots = 0; shots < 3; shots++) {
            void *decoder = opened(shots, cut);
            if (decoder != NULL) {
                missing(decoder, shots);
                count = FILLED;
                at(stream, "count", CALL1(decoder, DECODER_COUNT, &count));
                line("    count", count);
                missing(decoder, shots);
                RELEASE(decoder);
            }
            RELEASE(stream);
        }
    }
    ExitProcess(42);
}
