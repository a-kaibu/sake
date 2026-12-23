/* 作ったファイルを読む間の位置を書く道具 (wicreach.c・wicparts.c)。 */
#ifndef SAKE_GUEST_WICTRIED_H
#define SAKE_GUEST_WICTRIED_H
#include "wicmade.h"

static void tried(const char *name, DWORD edge) {
    void *stream = NULL, *decoder = NULL, *frame = NULL, *reader = NULL;
    DWORD count = 0, end = len;
    add_tail();
    put(name);
    put(" edge=");
    put_hex(edge);
    put(" end=");
    put_hex(end);
    put("\r\n");
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, made, len);
    SetLastError(MARK);
    at(stream, "decoder", CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder));
    at(stream, "count", CALL1(decoder, DECODER_COUNT, &count));
    line("   count", count);
    at(stream, "frame", CALL2(decoder, DECODER_FRAME, 0, &frame));
    at(stream, "reader", CALL1(frame, FRAME_METADATA, &reader));
    RELEASE(reader);
    RELEASE(frame);
    RELEASE(decoder);
    RELEASE(stream);
}

#endif
