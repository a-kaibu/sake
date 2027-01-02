/* BitmapTransform を書いた JPEG の絵へ WriteSource した答えとファイル。 */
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

static const GUID JPEG = {0x19e4a5aa, 0x5662, 0x4fc5, {0xa0, 0xc0, 0x17, 0x58, 0x02, 0x8e, 0x10, 0x57}};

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

static void clear(void) {
    fill(target, 0xee, sizeof target);
}

/* 流れ・エンコーダー・枠を作る。枠は初期化の前。 */
static void opened(void) {
    stream = encoder = frame = bag = NULL;
    clear();
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, target, sizeof target);
    CALL3(wic, ENCODER, &JPEG, NULL, &encoder);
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

static unsigned char samples[2048];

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

typedef struct { DWORD type; unsigned short vt, cf; DWORD hint; const unsigned short *name; BYTE clsid[16]; } OPTION;
typedef struct { unsigned short vt, r1, r2, r3; DWORD value, high; } VAR;

static void turned(DWORD transform, DWORD fw, DWORD fh) {
    OPTION option = {0};
    VAR value = {17, 0, 0, 0, 0, 0};
    option.name = L"BitmapTransform";
    value.value = transform;
    line("transform", transform);
    line("size", (fw << 16) | fh);
    opened();
    CALL3(bag, 4, 1, &option, &value);
    CALL1(frame, F_INITIALIZE, bag);
    if (fw != 0) {
        CALL2(frame, F_SIZE, fw, fh);
    }
    SetLastError(MARK);
}

static void ending(void) {
    called(" framecommit", CALL0(frame, F_COMMIT));
    called(" commit", CALL0(encoder, ENC_COMMIT));
    line(" length", position());
    file();
    closed();
}

void entry(void) {
    static const DWORD TURNS[] = {0, 1, 2, 3, 8, 16, 9, 17, 11, 24, 4, 32};
    static const int middle[] = {4, 2, 16, 8}, upper[] = {0, 0, 24, 8}, lower[] = {0, 8, 24, 8};
        void *source, *gray, *alpha;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < sizeof samples; i++) {
        samples[i] = (unsigned char)(i * 37 + (i >> 3));
    }
    source = bitmap_of(0x0c, 24, 16, 24);
    gray = bitmap_of(0x08, 24, 16, 8);
    alpha = bitmap_of(0x0f, 24, 16, 32);
    for (i = 0; i < sizeof TURNS / sizeof *TURNS; i++) {
        turned(TURNS[i], 0, 0);
        source_written(source, NULL);
        ending();
    }
    turned(1, 16, 24);
    source_written(source, NULL);
    ending();
    turned(1, 24, 16);
    source_written(source, NULL);
    ending();
    turned(1, 8, 8);
    source_written(source, NULL);
    ending();
    turned(1, 0, 0);
    source_written(gray, NULL);
    ending();
    turned(1, 0, 0);
    source_written(alpha, NULL);
    ending();
    CALL4(source, 10, 0, 0x40590000, 0, 0x40690000);
    turned(1, 0, 0);
    source_written(source, NULL);
    ending();
    turned(0, 0, 0);
    source_written(source, NULL);
    ending();
    turned(8, 0, 0);
    source_written(source, upper);
    source_written(source, lower);
    ending();
    turned(2, 0, 0);
    source_written(source, middle);
    ending();
    turned(16, 0, 0);
    source_written(source, middle);
    ending();
    turned(8, 24, 16);
    source_written(source, upper);
    source_written(source, lower);
    ending();
    turned(8, 10, 10);
    source_written(source, NULL);
    ending();
    turned(16, 16, 24);
    source_written(source, NULL);
    ending();
    ExitProcess(42);
}
