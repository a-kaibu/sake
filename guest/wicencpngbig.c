#include "wicfile.h"

/* IWICBitmapEncoder の PNG の大きい絵: 区切りごとの書き出しの位置、ファイルの長さと中身の和、塊の並び、流れが足りないときの答え。 */

#define ENCODER 8
#define ENC_INITIALIZE 3
#define ENC_FRAME 10
#define ENC_COMMIT 11
#define F_INITIALIZE 3
#define F_SIZE 4
#define F_RESOLUTION 5
#define F_FORMAT 6
#define F_PALETTE 8
#define F_PIXELS 10
#define F_COMMIT 12

static const GUID PNG = {0x1b7cfaf4, 0x713f, 0x473c, {0xbb, 0xcd, 0x61, 0x37, 0x42, 0x5f, 0xae, 0xaf}};

/* ファイルを受ける所。一番大きいファイルは 0x3ad1b バイト。 */
static DWORD room[0x48000 / 4];
static unsigned char *const wide = (unsigned char *)room;
static unsigned char noise[600 * 400];
static void *stream, *encoder, *frame, *bag;

static DWORD position(void) {
    DWORD at[2] = {0xffffffffu, 0};
    if (stream != NULL) {
        CALL4(stream, STREAM_SEEK, 0, 0, 1, at);
    }
    return at[0];
}

static void called(const char *label, HRESULT hr) {
    DWORD error = GetLastError();
    put(label);
    put(" ");
    put_hex((DWORD)hr);
    if (error != MARK) {
        put(" error=");
        put_hex(error);
    }
    put(" at=");
    put_hex(position());
    put("\r\n");
    SetLastError(MARK);
}

static GUID format_of_code(DWORD code) {
    GUID format = WIC_FORMAT(0);
    format.data4[7] = (BYTE)code;
    return format;
}

static void closed(void) {
    if (bag != NULL) {
        RELEASE(bag);
    }
    if (frame != NULL) {
        RELEASE(frame);
    }
    if (encoder != NULL) {
        RELEASE(encoder);
    }
    if (stream != NULL) {
        RELEASE(stream);
    }
    stream = encoder = frame = bag = NULL;
}

static void start(const char *name) {
    put(name);
    put("\r\n");
}

static void *palette_of(DWORD count, DWORD first) {
    static DWORD colors[32];
    void *palette = NULL;
    DWORD i;
    for (i = 0; i < 32; i++) {
        colors[i] = 0xff000000u + i * 0x010203u;
    }
    colors[0] = first;
    colors[1] = 0x80112233u;
    CALL1(wic, NEW_PALETTE, &palette);
    if (count != 0) {
        CALL2(palette, PALETTE_CUSTOM, colors, count);
    }
    SetLastError(MARK);
    return palette;
}

static void chunks(DWORD length) {
    DWORD at = 8;
    while (at + 8 <= length) {
        DWORD size = ((DWORD)wide[at] << 24) | ((DWORD)wide[at + 1] << 16) | ((DWORD)wide[at + 2] << 8) | wide[at + 3];
        bytes(" chunk", wide + at + 4, 4);
        line("  size", size);
        at += 12 + size;
    }
}

static void checksum(DWORD length) {
    const DWORD *words = (const DWORD *)wide;
    DWORD i, a = 1, b = 0;
    for (i = 0; i < (length + 3) / 4; i++) {
        a += words[i];
        b += a;
    }
    line(" length", length);
    line(" sum", a);
    line(" sums", b);
}

static void big(DWORD code, DWORD w, DWORD h, DWORD bpp, DWORD step, int dpi, DWORD colors) {
    GUID format = format_of_code(code);
    DWORD done, stride = (w * bpp + 7) / 8;
    static const double d = 96.0;
    const DWORD *x = (const DWORD *)&d;
    void *palette = NULL;
    start("big");
    line(" code", code);
    line(" w", w);
    line(" h", h);
    line(" step", step);
    line(" dpi", dpi);
    line(" colors", colors);
    stream = encoder = frame = bag = NULL;
    for (done = 0; done < sizeof room / 4; done++) {
        room[done] = 0xeeeeeeeeu;
    }
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, wide, sizeof room);
    CALL3(wic, ENCODER, &PNG, NULL, &encoder);
    CALL2(encoder, ENC_INITIALIZE, stream, 2);
    CALL2(encoder, ENC_FRAME, &frame, &bag);
    CALL1(frame, F_INITIALIZE, bag);
    CALL2(frame, F_SIZE, w, h);
    CALL1(frame, F_FORMAT, &format);
    if (dpi) {
        CALL4(frame, F_RESOLUTION, x[0], x[1], x[0], x[1]);
    }
    if (colors != 0) {
        palette = palette_of(colors, 0xff000000u);
        CALL1(frame, F_PALETTE, palette);
    }
    SetLastError(MARK);
    for (done = 0; done < h; done += step) {
        DWORD lines = h - done < step ? h - done : step;
        called(" pixels", CALL4(frame, F_PIXELS, lines, stride, stride * lines, noise + done * stride));
    }
    called(" framecommit", CALL0(frame, F_COMMIT));
    called(" commit", CALL0(encoder, ENC_COMMIT));
    checksum(position());
    chunks(position());
    closed();
    if (palette != NULL) {
        RELEASE(palette);
    }
}

static void small_room(DWORD room, DWORD step) {
    GUID format = format_of_code(0x0c);
    DWORD done;
    start("room");
    line(" room", room);
    line(" step", step);
    stream = encoder = frame = bag = NULL;
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, wide, room);
    CALL3(wic, ENCODER, &PNG, NULL, &encoder);
    CALL2(encoder, ENC_INITIALIZE, stream, 2);
    CALL2(encoder, ENC_FRAME, &frame, &bag);
    CALL1(frame, F_INITIALIZE, bag);
    CALL2(frame, F_SIZE, 190, 400);
    CALL1(frame, F_FORMAT, &format);
    SetLastError(MARK);
    for (done = 0; done < 400; done += step) {
        called(" pixels", CALL4(frame, F_PIXELS, step, 570, 570 * step, noise + done * 570));
    }
    called(" pixels-more", CALL4(frame, F_PIXELS, 1, 570, 570, noise));
    called(" framecommit", CALL0(frame, F_COMMIT));
    called(" commit", CALL0(encoder, ENC_COMMIT));
    called(" commit", CALL0(encoder, ENC_COMMIT));
    closed();
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    {
        DWORD seed = 7;
        for (i = 0; i < sizeof noise; i++) {
            seed = seed * 1103515245u + 12345u;
            noise[i] = (unsigned char)(seed >> 16);
        }
    }
    big(0x0c, 190, 400, 24, 50, 0, 0);
    big(0x0c, 190, 400, 24, 400, 1, 0);
    big(0x0c, 128, 170, 24, 10, 0, 0);
    big(0x0c, 128, 171, 24, 1, 0, 0);
    big(0x08, 600, 400, 8, 100, 0, 0);
    big(0x04, 600, 400, 8, 100, 1, 32);
    small_room(0x8000, 100);
    small_room(0x18000, 100);
    small_room(0x30000, 100);
    ExitProcess(42);
}
