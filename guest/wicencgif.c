/* GIF のエンコーダー。画素の形式の選び方、全体と局所の色の表、複数の絵、圧縮したバイト。 */
#include "wicfile.h"

IMPORT HRESULT WINAPI CreateStreamOnHGlobal(HANDLE memory, int delete_on_release, void **stream);

#define ENCODER 8
#define ENC_INITIALIZE 3
#define ENC_CONTAINER 4
#define ENC_CONTEXTS 6
#define ENC_PALETTE 7
#define ENC_THUMBNAIL 8
#define ENC_PREVIEW 9
#define ENC_FRAME 10
#define ENC_COMMIT 11
#define ENC_METADATA 12
#define F_INITIALIZE 3
#define F_SIZE 4
#define F_RESOLUTION 5
#define F_FORMAT 6
#define F_CONTEXTS 7
#define F_PALETTE 8
#define F_THUMBNAIL 9
#define F_PIXELS 10
#define F_SOURCE 11
#define F_COMMIT 12
#define F_METADATA 13
#define NEW_PALETTE_SLOT 9

static const GUID BMP = {0x0af1d87e, 0xfcfe, 0x4188, {0xbd, 0xeb, 0xa7, 0x90, 0x64, 0x71, 0xcb, 0xe3}};

static unsigned char target[65536];
static unsigned char pixels[8192];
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

static const GUID *container = &BMP;

static void clear(void) {
    fill(target, 0xee, sizeof target);
}

/* 流れ・エンコーダー・枠を作る。枠は初期化の前。 */
static void opened(void) {
    stream = encoder = frame = bag = NULL;
    clear();
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, target, sizeof target);
    CALL3(wic, ENCODER, container, NULL, &encoder);
    CALL2(encoder, ENC_INITIALIZE, stream, 2);
    CALL2(encoder, ENC_FRAME, &frame, &bag);
    SetLastError(MARK);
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

static void file(void) {
    DWORD end = position();
    bytes(" file", target, end < sizeof target ? end : 0);
}

static void finish(void) {
    called(" framecommit", CALL0(frame, F_COMMIT));
    called(" commit", CALL0(encoder, ENC_COMMIT));
    file();
    closed();
}

static void start(const char *name) {
    put(name);
    put("\r\n");
}

static const GUID GIF = {0x1f8a5601, 0x7d4d, 0x4cbd, {0x9c, 0x82, 0x1b, 0xc8, 0xd4, 0xee, 0xb9, 0xa5}};
static const DWORD COLORS[] = {0xff000000, 0xffff0000, 0xff00ff00, 0xff0000ff, 0xffffffff, 0x00123456, 0xff808080, 0x80abcdef};

static void *palette_of(DWORD count) {
    void *palette = NULL;
    CALL1(wic, NEW_PALETTE_SLOT, &palette);
    CALL2(palette, 4, COLORS, count);
    return palette;
}

static void format_told(DWORD code) {
    GUID format = format_of_code(code);
    called(" format", CALL1(frame, F_FORMAT, &format));
    line(" chosen", format.data4[7]);
}

/* 大きさ w x h、値 (i * step) % colors の絵を一度に書く。 */
static void drawn(const char *name, DWORD w, DWORD h, DWORD colors, DWORD global, DWORD local, DWORD step) {
    void *palette = colors ? palette_of(colors) : NULL;
    DWORD i;
    container = &GIF;
    start(name);
    for (i = 0; i < w * h; i++) {
        pixels[i] = (unsigned char)((i * step / 3) % (colors ? colors : 256));
    }
    opened();
    if (global) {
        called(" global", CALL1(encoder, ENC_PALETTE, palette));
    }
    called(" initialize", CALL1(frame, F_INITIALIZE, bag));
    called(" size", CALL2(frame, F_SIZE, w, h));
    format_told(0x04);
    if (local) {
        called(" palette", CALL1(frame, F_PALETTE, palette));
    }
    called(" pixels", CALL4(frame, F_PIXELS, h, w, w * h, pixels));
    finish();
    if (palette != NULL) {
        RELEASE(palette);
    }
}

static DWORD many[256];

static void *palette_from(const DWORD *colors, DWORD count) {
    void *palette = NULL;
    CALL1(wic, NEW_PALETTE_SLOT, &palette);
    CALL2(palette, 4, colors, count);
    return palette;
}

static void frame_in(DWORD w, DWORD h, DWORD colors, void *local, DWORD seed, DWORD parts) {
    DWORD i, at = 0;
    for (i = 0; i < w * h; i++) {
        seed = seed * 1103515245 + 12345;
        pixels[i] = (unsigned char)((seed >> 16) % colors);
    }
    called(" initialize", CALL1(frame, F_INITIALIZE, bag));
    called(" size", CALL2(frame, F_SIZE, w, h));
    if (local != NULL) {
        called(" palette", CALL1(frame, F_PALETTE, local));
    }
    {
        GUID format = format_of_code(0x04);
        CALL1(frame, F_FORMAT, &format);
        SetLastError(MARK);
    }
    for (i = 0; i < parts; i++) {
        DWORD lines = h / parts;
        called(" pixels", CALL4(frame, F_PIXELS, lines, w, w * lines, pixels + at));
        at += w * lines;
    }
    called(" framecommit", CALL0(frame, F_COMMIT));
}

static void run_frames(const char *name, DWORD w, DWORD h, DWORD colors, void *global, void *first, void *second, DWORD parts) {
    container = &GIF;
    start(name);
    opened();
    if (global != NULL) {
        called(" global", CALL1(encoder, ENC_PALETTE, global));
    }
    frame_in(w, h, colors, first, 1, parts);
    if (second != NULL) {
        RELEASE(bag);
        RELEASE(frame);
        CALL2(encoder, ENC_FRAME, &frame, &bag);
        SetLastError(MARK);
        frame_in(w, h, colors, second, 2, parts);
    }
    called(" commit", CALL0(encoder, ENC_COMMIT));
    file();
    closed();
}

static void noise(void) {
    void *four, *three, *sixteen, *all, *clear;
    static const DWORD CLEAR[] = {0x00000000, 0x00ff0000, 0xff0000ff};
    DWORD i;
    for (i = 0; i < 256; i++) {
        many[i] = 0xff000000 | (i * 0x010203);
    }
    four = palette_from(COLORS, 4);
    three = palette_from(COLORS + 1, 3);
    sixteen = palette_from(many, 16);
    all = palette_from(many, 256);
    clear = palette_from(CLEAR, 3);
    run_frames("other-local", 5, 4, 3, four, three, NULL, 1);
    run_frames("two", 5, 4, 3, NULL, four, three, 1);
    run_frames("two-global", 5, 4, 4, four, NULL, four, 1);
    run_frames("halves", 16, 8, 16, NULL, sixteen, NULL, 2);
    run_frames("one-wide", 1, 1, 4, NULL, four, NULL, 1);
    run_frames("two-clear", 4, 2, 3, NULL, clear, NULL, 1);
    run_frames("sixteen", 40, 20, 16, NULL, sixteen, NULL, 1);
    run_frames("full", 96, 85, 256, NULL, all, NULL, 1);
}

void entry(void) {
    static const DWORD CODES[] = {0x01, 0x02, 0x03, 0x04, 0x05, 0x08, 0x0c, 0x0f};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    container = &GIF;
    start("formats");
    opened();
    CALL1(frame, F_INITIALIZE, bag);
    for (i = 0; i < 8; i++) {
        line("asked", CODES[i]);
        format_told(CODES[i]);
    }
    closed();
    drawn("local4", 5, 3, 4, 0, 1, 5);
    drawn("local5", 5, 3, 5, 0, 1, 5);
    drawn("local2", 5, 3, 2, 0, 1, 5);
    drawn("local8", 5, 3, 8, 0, 1, 5);
    drawn("global", 5, 3, 4, 1, 0, 5);
    drawn("both", 5, 3, 4, 1, 1, 5);
    drawn("none", 5, 3, 0, 0, 0, 5);
    drawn("flat", 64, 32, 4, 0, 1, 0);
    drawn("long", 64, 64, 8, 0, 1, 7);
    noise();
    RELEASE(wic);
    ExitProcess(42);
}
