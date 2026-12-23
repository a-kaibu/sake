/*
 * デコーダーが持つ流れの測定: IWICStream と ole32 の流れの見える参照の数、流れを先に離したときのデコーダー、同じ流れの上の
 * 二つのデコーダーを書く。
 */
#include "wicfile.h"

IMPORT HRESULT WINAPI CreateStreamOnHGlobal(void *memory, DWORD delete_on_release, void **stream);



/* 2x2 の 24 ビットの BMP。 */
static const unsigned char bmp[] = {'B', 'M', 70, 0, 0, 0, 0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0, 1, 0, 24, 0,
                                    0, 0, 0, 0, 16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                                    1, 2, 3, 4, 5, 6, 0, 0, 7, 8, 9, 10, 11, 12, 0, 0};

static void *stream(void) {
    void *made = NULL;
    CALL1(wic, NEW_STREAM, &made);
    SetLastError(MARK);
    return made;
}

static void seek(void *in, DWORD low, DWORD high, DWORD origin) {
    DWORD at[2] = {FILLED, FILLED};
    put("  to=");
    put_hex(high);
    put(":");
    put_hex(low);
    put(" from=");
    put_hex(origin);
    put("\r\n");
    show("  seek", CALL4(in, STREAM_SEEK, low, high, origin, at));
    put("  at=");
    put_double(at);
    put("\r\n");
}

static void where(void *in) {
    seek(in, 0, 0, 1);
}

/* デコーダーが読む流れの参照と、流れを先に離したとき。 */
static void decoding(void) {
    void *in = stream(), *under, *decoder = FILL, *frame = FILL, *other = NULL;
    DWORD w, h, bits;
    CALL2(in, STREAM_FROM_MEMORY, (void *)bmp, sizeof bmp);
    SetLastError(MARK);
    show("decoder", CALL4(wic, DECODER_STREAM, in, NULL, 0, &decoder));
    line("  out", placed(decoder));
    where(in);
    line("  stream references", references(in));
    show("  frame", CALL2(decoder, DECODER_FRAME, 0, &frame));
    line("  stream references", references(in));
    line("  release stream", RELEASE(in));
    line("  release decoder", RELEASE(decoder));
    outline(frame, &w, &h, &bits);
    corner(frame, w, h, bits);
    line("  release frame", RELEASE(frame));
    in = stream();
    under = NULL;
    CreateStreamOnHGlobal(NULL, 1, &under);
    CALL3(under, STREAM_WRITE, bmp, sizeof bmp, NULL);
    CALL4(under, STREAM_SEEK, 0, 0, 0, NULL);
    CALL1(in, STREAM_FROM_STREAM, under);
    SetLastError(MARK);
    line("under", references(under));
    decoder = FILL;
    show("decoder over", CALL4(wic, DECODER_STREAM, in, NULL, 0, &decoder));
    line("  under", references(under));
    line("  over", references(in));
    where(under);
    line("  release over", RELEASE(in));
    line("  under", references(under));
    line("  release decoder", RELEASE(decoder));
    line("  under", references(under));
    CALL4(under, STREAM_SEEK, 0, 0, 0, NULL);
    decoder = FILL;
    show("decoder under", CALL4(wic, DECODER_STREAM, under, NULL, 0, &decoder));
    line("  under", references(under));
    show("  second", CALL4(wic, DECODER_STREAM, under, NULL, 0, &other));
    line("  under", references(under));
    CALL4(under, STREAM_SEEK, 0, 0, 0, NULL);
    show("  third", CALL4(wic, DECODER_STREAM, under, NULL, 0, &other));
    line("  under", references(under));
    line("  release", RELEASE(other));
    line("  release", RELEASE(decoder));
    line("  under", references(under));
    line("release", RELEASE(under));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    decoding();
    RELEASE(wic);
    ExitProcess(42);
}
