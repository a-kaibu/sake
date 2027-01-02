/* 灰色の絵を索引の BMP に WriteSource で書き出す。作られるパレット、分けた呼び出し、矩形を測る。 */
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

static const GUID BMP = {0x0af1d87e, 0xfcfe, 0x4188, {0xbd, 0xeb, 0xa7, 0x90, 0x64, 0x71, 0xcb, 0xe3}};

static unsigned char target[4096];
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

static unsigned char samples[1024];

/* 大きさ w x h、形式 code の WIC のビットマップ。dpi が 0 でなければ解像度を決める。 */
static void *bitmap_of(DWORD code, DWORD w, DWORD h, DWORD bits) {
    GUID format = format_of_code(code);
    DWORD stride = (w * bits + 7) / 8;
    void *made = NULL;
    CALL7(wic, NEW_BITMAP_MEMORY, w, h, &format, stride, stride * h, samples, &made);
    return made;
}

static void source_written(void *source, const int *rect) {
    SetLastError(MARK);
    called(" source", CALL2(frame, F_SOURCE, source, rect));
}

/* set: 1 は大きさ (fw, fh)、2 は形式 code。 */
static void framed(DWORD set, DWORD code, DWORD fw, DWORD fh) {
    GUID format = format_of_code(code);
    opened();
    CALL1(frame, F_INITIALIZE, bag);
    if (set & 1) {
        CALL2(frame, F_SIZE, fw, fh);
    }
    if (set & 2) {
        CALL1(frame, F_FORMAT, &format);
    }
    SetLastError(MARK);
}

static void run(const char *name, void *source, DWORD code, const int *first, const int *second) {
    container = &BMP;
    start(name);
    line("to", code);
    framed(code == 0 ? 0 : 2, code, 0, 0);
    source_written(source, first);
    if (second != NULL) {
        source_written(source, second);
    }
    finish();
}

static void every(const char *name, DWORD code, DWORD bits, DWORD depth) {
    static const int top[] = {0, 0, 5, 1}, rest[] = {0, 1, 5, 2};
    void *source = bitmap_of(code, 5, 3, bits);
    run(name, source, 0, NULL, NULL);
    run(name, source, depth, NULL, NULL);
    run(name, source, 0x04, NULL, NULL);
    run(name, source, 0, top, rest);
    run(name, source, 0, rest, NULL);
    RELEASE(source);
}

static void filled(unsigned char value) {
    DWORD i;
    for (i = 0; i < sizeof samples; i++) {
        samples[i] = value;
    }
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < sizeof samples; i++) {
        samples[i] = (unsigned char)(i * 53 + 7);
    }
    every("black-white", 0x05, 1, 0x01);
    every("gray2", 0x06, 2, 0x03);
    every("gray4", 0x07, 4, 0x03);
    for (i = 0; i < sizeof samples; i++) {
        samples[i] = (unsigned char)(~(i * 53 + 7));
    }
    every("black-white-inverted", 0x05, 1, 0x01);
    filled(0xff);
    every("black-white-white", 0x05, 1, 0x01);
    filled(0x55);
    every("gray2-one", 0x06, 2, 0x03);
    RELEASE(wic);
    ExitProcess(42);
}
