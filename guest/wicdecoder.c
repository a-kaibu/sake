/*
 * IWICBitmapDecoder と IWICBitmapFrameDecode の測定: 入れ物ごとの全ての方法の答え、照会、参照の数、流れの位置、範囲の外の番目、
 * CopyPixels の拒み方の順、作り方の引数、ファイルの名前からの作り方を書く。ファイルは wicfiles.h。
 */
#include "wicfile.h"
#include "wicfiles.h"

static const GUID IID_DECODER = {0x9edde9e7, 0x8dee, 0x47ea, {0x99, 0xdf, 0xe6, 0xfa, 0xf2, 0xed, 0x44, 0xbf}};
static const GUID IID_FRAME = {0x3b16811b, 0x6a43, 0x4ec9, {0xa8, 0x13, 0x3d, 0x93, 0x0c, 0x13, 0xb9, 0x40}};
static const GUID IID_BLOCKS = {0xfeaa2a8d, 0xb3f3, 0x43e4, {0xb2, 0x5c, 0xd1, 0xde, 0x99, 0x0a, 0x1a, 0xe1}};
static const GUID IID_TRANSFORM = {0x3b16811b, 0x6a43, 0x4ec9, {0xb7, 0x13, 0x3d, 0x5a, 0x0c, 0x13, 0xb9, 0x40}};
static const GUID VENDOR = {0xf0e749ca, 0xedef, 0x4589, {0xa7, 0x3a, 0xee, 0x0e, 0x62, 0x6a, 0x2a, 0x2b}};
static const GUID OTHER_VENDOR = {0x12345678, 0xedef, 0x4589, {0xa7, 0x3a, 0xee, 0x0e, 0x62, 0x6a, 0x2a, 0x2b}};
typedef unsigned short WCHAR;

static unsigned char moved[2048];

static void faces(const char *name, void *object) {
    static const struct {
        const char *name;
        const GUID *iid;
    } asked[] = {{"unknown", &IID_UNKNOWN}, {"decoder", &IID_DECODER}, {"frame", &IID_FRAME}, {"source", &IID_SOURCE},
                 {"bitmap", &IID_BITMAP}, {"blocks", &IID_BLOCKS}, {"transform", &IID_TRANSFORM}, {"factory", &IID_FACTORY}};
    DWORD i;
    put(name);
    put("\r\n");
    line("  references", references(object));
    for (i = 0; i < sizeof asked / sizeof *asked; i++) {
        void *got = FILL;
        HRESULT hr = QUERY(object, asked[i].iid, &got);
        put("  ");
        put(asked[i].name);
        put("=");
        put_hex((DWORD)hr);
        put(" out=");
        put_hex(placed(got));
        put(" same=");
        put_hex(got == object);
        put("\r\n");
        if (hr == 0) {
            line("  references", references(object));
            RELEASE(got);
        }
    }
    SetLastError(MARK);
}

static void *stream_of(const void *data, DWORD size, DWORD at) {
    void *stream = NULL;
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, data, size);
    CALL4(stream, STREAM_SEEK, at, 0, 0, NULL);
    SetLastError(MARK);
    return stream;
}

static void where(void *stream) {
    DWORD at[2] = {FILLED, FILLED};
    CALL4(stream, STREAM_SEEK, 0, 0, 1, at);
    line("  stream at", at[0]);
}

/* 出力先に物が置かれれば、参照の数を書いて返す。引数の順は決まっていないので、呼び出しは RESULT で先に済ませる。 */
#define RESULT(name, call, made) do { HRESULT hr_ = (call); result(name, hr_, made); } while (0)
static void result(const char *name, HRESULT hr, void *made) {
    show(name, hr);
    line("    out", placed(made));
    if (placed(made) == 1) {
        line("    references", references(made));
        RELEASE(made);
    }
    SetLastError(MARK);
}

static void copies(void *frame, DWORD w, DWORD h, DWORD bits) {
    static const int rects[][4] = {{0, 0, 1, 1}, {1, 1, 2, 2}, {0, 0, 0, 0}, {0, 0, 0, 1}, {0, 0, 1, 0}, {-1, 0, 1, 1}, {0, 0, -1, 1}, {0, 0, 1, -1}, {100, 0, 1, 1}, {0, 100, 1, 1}, {0, 0, 100, 1}, {0, 0, 1, 100}, {4, 3, 1, 1}, {5, 0, 0, 1}};
    static const DWORD rooms[][2] = {{0, 0}, {1, 200}, {24, 0}, {24, 2}, {24, 30}, {24, 200}, {0x80000000u, 200}, {24, 0xffffffffu}};
    unsigned char pixels[256];
    DWORD i, j;
    for (i = 0; i < sizeof rects / sizeof *rects; i++) {
        line("  rect", i);
        for (j = 0; j < sizeof rooms / sizeof *rooms; j++) {
            HRESULT hr;
            fill(pixels, 0xcc, sizeof pixels);
            hr = CALL4(frame, COPY_PIXELS, rects[i], rooms[j][0], rooms[j][1], pixels);
            put("    ");
            put_hex((DWORD)hr);
            put(" ");
            put_hex(GetLastError());
            put(" ");
            put_byte(pixels[0]);
            put_byte(pixels[24]);
            put("\r\n");
            SetLastError(MARK);
        }
    }
    show("  null rect small", CALL4(frame, COPY_PIXELS, NULL, 1, 200, pixels));
    show("  null rect short", CALL4(frame, COPY_PIXELS, NULL, 40, (w * bits + 7) / 8 + 40 * (h - 1) - 1, pixels));
    show("  null rect exact", CALL4(frame, COPY_PIXELS, NULL, 40, (w * bits + 7) / 8 + 40 * (h - 1), pixels));
    show("  null buffer", CALL4(frame, COPY_PIXELS, NULL, 40, 200, NULL));
}

static void decoder(const char *name, const unsigned char *data, DWORD size) {
    static const DWORD numbers[] = {1, 2, 3, 0xffffffffu};
    void *stream = stream_of(data, size, 0), *made = FILL, *frame = FILL, *second = FILL, *got;
    DWORD i, words = FILLED, w, h, bits;
    GUID guid;
    put("decoder of ");
    put(name);
    put("\r\n");
    show("  create", CALL4(wic, DECODER_STREAM, stream, NULL, 0, &made));
    where(stream);
    line("  stream references", references(stream));
    line("  factory references", references(wic));
    if (placed(made) != 1) {
        RELEASE(stream);
        return;
    }
    faces(" faces", made);
    line("  stream references", references(stream));
    fill(&guid, 0xcc, 16);
    show("  container", CALL1(made, DECODER_CONTAINER, &guid));
    bytes("    is", &guid, 16);
    got = FILL;
    RESULT("  info", CALL1(made, DECODER_INFO, &got), got);
    colors_at(made, DECODER_PALETTE);
    got = FILL;
    RESULT("  metadata", CALL1(made, DECODER_METADATA, &got), got);
    got = FILL;
    RESULT("  preview", CALL1(made, DECODER_PREVIEW, &got), got);
    words = FILLED;
    show("  contexts", CALL3(made, DECODER_CONTEXTS, 0, NULL, &words));
    line("    count", words);
    got = FILL;
    RESULT("  thumbnail", CALL1(made, DECODER_THUMBNAIL, &got), got);
    words = FILLED;
    show("  count", CALL1(made, DECODER_COUNT, &words));
    line("    is", words);
    for (i = 0; i < sizeof numbers / sizeof *numbers; i++) {
        line("  number", numbers[i]);
        got = FILL;
        RESULT("  frame", CALL2(made, DECODER_FRAME, numbers[i], &got), got);
        line("    decoder references", references(made));
    }
    where(stream);
    show("  frame", CALL2(made, DECODER_FRAME, 0, &frame));
    where(stream);
    line("  frame references", references(frame));
    line("  decoder references", references(made));
    line("  stream references", references(stream));
    show("  frame again", CALL2(made, DECODER_FRAME, 0, &second));
    line("    same", frame == second);
    line("  frame references", references(frame));
    line("  decoder references", references(made));
    RELEASE(second);
    if (placed(frame) != 1) {
        return;
    }
    faces(" frame faces", frame);
    outline(frame, &w, &h, &bits);
    colors_of(frame);
    got = FILL;
    RESULT("  metadata", CALL1(frame, FRAME_METADATA, &got), got);
    line("  frame references", references(frame));
    words = FILLED;
    show("  contexts", CALL3(frame, FRAME_CONTEXTS, 0, NULL, &words));
    line("    count", words);
    got = FILL;
    RESULT("  thumbnail", CALL1(frame, FRAME_THUMBNAIL, &got), got);
    where(stream);
    corner(frame, w, h, bits);
    where(stream);
    copies(frame, w, h, bits);
    line("  release decoder", RELEASE(made));
    line("  stream references", references(stream));
    corner(frame, w, h, bits);
    line("  release frame", RELEASE(frame));
    line("  release stream", RELEASE(stream));
    /* 作った後の流れの中身は、いつ読まれるか。 */
    for (i = 0; i < size; i++) {
        moved[i] = data[i];
    }
    stream = stream_of(moved, size, 0);
    CALL4(wic, DECODER_STREAM, stream, NULL, 0, &made);
    fill(moved + size / 2, 0, size - size / 2);
    SetLastError(MARK);
    put(" emptied after the decoder\r\n");
    if (show("  frame", CALL2(made, DECODER_FRAME, 0, &frame)) == 0) {
        corner(frame, w, h, bits);
        for (i = 0; i < size; i++) {
            moved[i] = data[i];
        }
        corner(frame, w, h, bits);
        RELEASE(frame);
    }
    RELEASE(made);
    RELEASE(stream);
}

static DWORD left(void *made) {
    DWORD count = FILLED;
    show("    count", CALL1(made, DECODER_COUNT, &count));
    line("      is", count);
    return count;
}

/* 使い方を誤った後の、ほかの方法の答え。 */
static void broken(void *made) {
    void *got = FILL;
    DWORD words = FILLED;
    GUID guid;
    show("    container", CALL1(made, DECODER_CONTAINER, &guid));
    colors_at(made, DECODER_PALETTE);
    RESULT("    metadata", CALL1(made, DECODER_METADATA, &got), got);
    got = FILL;
    RESULT("    preview", CALL1(made, DECODER_PREVIEW, &got), got);
    show("    contexts", CALL3(made, DECODER_CONTEXTS, 0, NULL, &words));
    got = FILL;
    RESULT("    thumbnail", CALL1(made, DECODER_THUMBNAIL, &got), got);
}

/* 作った後の QueryCapability と Initialize が、その後の答えを変えるか。 */
static void again(const char *name, const unsigned char *data, DWORD size) {
    DWORD i, words, w, h, bits;
    put("again ");
    put(name);
    put("\r\n");
    for (i = 0; i < 4; i++) {
        void *stream = stream_of(data, size, 0), *other = stream_of(data, size, 0), *made, *frame = NULL, *late = FILL;
        CALL4(wic, DECODER_STREAM, stream, NULL, 0, &made);
        SetLastError(MARK);
        if (i >= 2) {
            CALL2(made, DECODER_FRAME, 0, &frame);
        }
        words = FILLED;
        line("  way", i);
        if (i % 2 == 0) {
            show("  capability", CALL2(made, DECODER_CAPABILITY, other, &words));
            line("    is", words);
        } else {
            show("  initialize", CALL2(made, DECODER_INITIALIZE, other, 0));
        }
        line("    references", references(other));
        line("    first references", references(stream));
        where(other);
        left(made);
        RESULT("    frame", CALL2(made, DECODER_FRAME, 0, &late), late);
        if (frame != NULL) {
            outline(frame, &w, &h, &bits);
            corner(frame, w, h, bits);
            RELEASE(frame);
        }
        show("  initialize", CALL2(made, DECODER_INITIALIZE, other, 1));
        left(made);
        broken(made);
        line("  release", RELEASE(made));
        line("    references", references(other));
        line("    first references", references(stream));
        RELEASE(stream);
        RELEASE(other);
    }
    SetLastError(MARK);
}

/* 流れの途中から始まるファイルと、位置だけが途中のファイル。 */
static void places(const char *name, const unsigned char *data, DWORD size) {
    static const DWORD tries[][2] = {{0, 4}, {4, 0}, {4, 4}, {4, 5}};
    DWORD i, j, w, h, bits;
    put("places of ");
    put(name);
    put("\r\n");
    for (i = 0; i < sizeof tries / sizeof *tries; i++) {
        void *stream, *made = FILL, *frame = FILL;
        fill(moved, 0, 4);
        for (j = 0; j < size; j++) {
            moved[tries[i][0] + j] = data[j];
        }
        stream = stream_of(moved, tries[i][0] + size, tries[i][1]);
        line("  data at", tries[i][0]);
        line("  stream at", tries[i][1]);
        if (show("  create", CALL4(wic, DECODER_STREAM, stream, NULL, 0, &made)) == 0) {
            where(stream);
            if (show("  frame", CALL2(made, DECODER_FRAME, 0, &frame)) == 0) {
                outline(frame, &w, &h, &bits);
                corner(frame, w, h, bits);
                RELEASE(frame);
            }
            RELEASE(made);
        }
        where(stream);
        RELEASE(stream);
    }
    SetLastError(MARK);
}

static void options(const unsigned char *data, DWORD size) {
    static const DWORD kinds[] = {0, 1, 2, 0x7fffffffu, 0xffffffffu};
    void *stream, *made;
    DWORD i;
    put("options\r\n");
    for (i = 0; i < sizeof kinds / sizeof *kinds; i++) {
        stream = stream_of(data, size, 0);
        made = FILL;
        line("  option", kinds[i]);
        RESULT("  create", CALL4(wic, DECODER_STREAM, stream, NULL, kinds[i], &made), made);
        RELEASE(stream);
    }
    stream = stream_of(data, size, 0);
    made = FILL;
    RESULT("  vendor", CALL4(wic, DECODER_STREAM, stream, &VENDOR, 0, &made), made);
    CALL4(stream, STREAM_SEEK, 0, 0, 0, NULL);
    made = FILL;
    RESULT("  other vendor", CALL4(wic, DECODER_STREAM, stream, &OTHER_VENDOR, 0, &made), made);
    made = FILL;
    RESULT("  null stream", CALL4(wic, DECODER_STREAM, NULL, NULL, 0, &made), made);
    show("  null out", CALL4(wic, DECODER_STREAM, stream, NULL, 0, NULL));
    RELEASE(stream);
    CALL1(wic, NEW_STREAM, &stream);
    SetLastError(MARK);
    made = FILL;
    RESULT("  new stream", CALL4(wic, DECODER_STREAM, stream, NULL, 0, &made), made);
    CALL2(stream, STREAM_FROM_MEMORY, data, 0);
    SetLastError(MARK);
    made = FILL;
    RESULT("  empty stream", CALL4(wic, DECODER_STREAM, stream, NULL, 0, &made), made);
    RELEASE(stream);
    SetLastError(MARK);
}

static void named(const unsigned char *data, DWORD size) {
    static const WCHAR name[] = {'w', 'i', 'c', 'd', 'e', 'c', '.', 't', 'm', 'p', 0};
    static const WCHAR missing[] = {'w', 'i', 'c', 'n', 'o', 'n', 'e', '.', 't', 'm', 'p', 0};
    void *made = FILL, *frame = FILL;
    DWORD written, w, h, bits;
    HANDLE file = CreateFileA("wicdec.tmp", 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, data, size, &written, NULL);
    CloseHandle(file);
    SetLastError(MARK);
    put("named\r\n");
    RESULT("  missing", CALL5(wic, DECODER_FILE, missing, NULL, 0x80000000u, 0, &made), made);
    made = FILL;
    RESULT("  access 0", CALL5(wic, DECODER_FILE, name, NULL, 0, 0, &made), made);
    made = FILL;
    RESULT("  both", CALL5(wic, DECODER_FILE, name, NULL, 0xC0000000u, 0, &made), made);
    made = FILL;
    if (show("  create", CALL5(wic, DECODER_FILE, name, NULL, 0x80000000u, 0, &made)) == 0) {
        line("  references", references(made));
        show("  frame", CALL2(made, DECODER_FRAME, 0, &frame));
        outline(frame, &w, &h, &bits);
        corner(frame, w, h, bits);
        line("  delete held", (DWORD)DeleteFileA("wicdec.tmp"));
        line("  error", GetLastError());
        RELEASE(frame);
        line("  release", RELEASE(made));
    }
    line("  delete", (DWORD)DeleteFileA("wicdec.tmp"));
    SetLastError(MARK);
    show("  null name", CALL5(wic, DECODER_FILE, NULL, NULL, 0x80000000u, 0, &made));
    show("  null out", CALL5(wic, DECODER_FILE, missing, NULL, 0x80000000u, 0, NULL));
}

/* NULL の引数 (落ちるなら、ここで終わる)。 */
static void nulls(const unsigned char *data, DWORD size) {
    void *stream = stream_of(data, size, 0), *made = NULL, *frame = NULL;
    DWORD words;
    put("nulls\r\n");
    CALL4(wic, DECODER_STREAM, stream, NULL, 0, &made);
    CALL2(made, DECODER_FRAME, 0, &frame);
    SetLastError(MARK);
    show("  container", CALL1(made, DECODER_CONTAINER, NULL));
    show("  info", CALL1(made, DECODER_INFO, NULL));
    show("  palette", CALL1(made, DECODER_PALETTE, NULL));
    show("  metadata", CALL1(made, DECODER_METADATA, NULL));
    show("  preview", CALL1(made, DECODER_PREVIEW, NULL));
    show("  thumbnail", CALL1(made, DECODER_THUMBNAIL, NULL));
    show("  count", CALL1(made, DECODER_COUNT, NULL));
    show("  frame", CALL2(made, DECODER_FRAME, 0, NULL));
    show("  frame 9", CALL2(made, DECODER_FRAME, 9, NULL));
    show("  size", CALL2(frame, GET_SIZE, NULL, &words));
    show("  size", CALL2(frame, GET_SIZE, &words, NULL));
    show("  format", CALL1(frame, GET_FORMAT, NULL));
    show("  resolution", CALL2(frame, GET_RESOLUTION, NULL, NULL));
    show("  colors", CALL1(frame, COPY_PALETTE, NULL));
    show("  frame metadata", CALL1(frame, FRAME_METADATA, NULL));
    show("  frame thumbnail", CALL1(frame, FRAME_THUMBNAIL, NULL));
    show("  initialize", CALL2(made, DECODER_INITIALIZE, NULL, 0));
    show("  capability", CALL2(made, DECODER_CAPABILITY, stream, NULL));
    show("  capability", CALL2(made, DECODER_CAPABILITY, NULL, &words));
}

void entry(void) {
    DWORD i, at = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < sizeof files / sizeof *files; i++) {
        decoder(files[i].name, small + at, files[i].size);
        places(files[i].name, small + at, files[i].size);
        again(files[i].name, small + at, files[i].size);
        at += files[i].size;
    }
    options(small, files[0].size);
    named(small, files[0].size);
    nulls(small, files[0].size);
    RELEASE(wic);
    ExitProcess(42);
}
