/*
 * デコーダーの絵を源にする測定: 流れの種類ごとの最後のエラーと位置、上に作った物が足す参照、二つ目からの絵、置き場の大きさの桁あふれ、
 * GIF のデコーダーのパレット。
 * ファイルは wicfiles.h。
 */
#include "wicfile.h"
#include "wicfiles.h"

IMPORT HRESULT WINAPI CreateStreamOnHGlobal(HANDLE block, BOOL release, void **stream);
typedef unsigned short WCHAR;

static unsigned char pixels[4096];

static void where(void *stream) {
    DWORD at[2] = {FILLED, FILLED}, error = GetLastError();
    CALL4(stream, STREAM_SEEK, 0, 0, 1, at);
    line("    at", at[0]);
    SetLastError(error);
}

/* 絵の y 行目からの h 行を写す。 */
static void band(void *frame, void *stream, const char *name, int y, int h, DWORD row) {
    WICRECT rect;
    DWORD w = 0, tall = 0;
    CALL2(frame, GET_SIZE, &w, &tall);
    rect.x = 0;
    rect.y = y < 0 ? (int)tall + y : y;
    rect.w = (int)w;
    rect.h = h == 0 ? (int)tall : h;
    SetLastError(MARK);
    show(name, CALL4(frame, COPY_PIXELS, &rect, row, row * (DWORD)rect.h, pixels));
    if (stream != NULL) {
        where(stream);
    }
}

static void bands(void *decoder, void *stream) {
    void *frame = NULL;
    SetLastError(MARK);
    show("  frame", CALL2(decoder, DECODER_FRAME, 0, &frame));
    if (stream != NULL) {
        where(stream);
    }
    band(frame, stream, "  first row", 0, 1, 64);
    band(frame, stream, "  second row", 1, 1, 64);
    band(frame, stream, "  second again", 1, 1, 64);
    band(frame, stream, "  last row", -1, 1, 64);
    band(frame, stream, "  last again", -1, 1, 64);
    band(frame, stream, "  whole", 0, 0, 64);
    band(frame, stream, "  whole again", 0, 0, 64);
    RELEASE(frame);
}

/* ole32 の流れとファイルの上の、最後のエラーと位置。 */
static void flows(const unsigned char *data, DWORD size) {
    static const WCHAR name[] = {'w', 'i', 'c', 'f', 'r', 'a', 'm', 'e', '.', 't', 'm', 'p', 0};
    void *stream = NULL, *decoder = NULL;
    DWORD written;
    HANDLE file;
    CreateStreamOnHGlobal(NULL, 1, &stream);
    CALL3(stream, STREAM_WRITE, data, size, NULL);
    CALL4(stream, STREAM_SEEK, 0, 0, 0, NULL);
    SetLastError(MARK);
    show(" global", CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder));
    where(stream);
    bands(decoder, stream);
    RELEASE(decoder);
    RELEASE(stream);
    file = CreateFileA("wicframe.tmp", 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, data, size, &written, NULL);
    CloseHandle(file);
    SetLastError(MARK);
    show(" named", CALL5(wic, DECODER_FILE, name, NULL, 0x80000000u, 0, &decoder));
    bands(decoder, NULL);
    RELEASE(decoder);
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_FILE, name, 0x80000000u);
    SetLastError(MARK);
    show(" file stream", CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder));
    where(stream);
    bands(decoder, stream);
    RELEASE(decoder);
    RELEASE(stream);
    line(" delete", (DWORD)DeleteFileA("wicframe.tmp"));
}

/* 上に作った物が、絵に足す参照の数。 */
static void held(void *frame) {
    static const int whole[4] = {0, 0, 2, 2};
    void *made;
    DWORD i;
    line("  references", references(frame));
    for (i = 0; i < 2; i++) {
        GUID format;
        CALL1(frame, GET_FORMAT, &format);
        CALL1(wic, NEW_CONVERTER, &made);
        SetLastError(MARK);
        show(i ? "  converted" : "  kept", CALL7(made, INITIALIZE, frame, i ? &formats[F_PBGRA].guid : &format, 0, NULL, 0, 0, 0));
        line("    references", references(frame));
        RELEASE(made);
        CALL1(wic, NEW_FLIP, &made);
        SetLastError(MARK);
        show(i ? "  turned" : "  flipped", CALL2(made, INITIALIZE, frame, i ? 1 : 16));
        line("    references", references(frame));
        RELEASE(made);
        CALL1(wic, NEW_SCALER, &made);
        SetLastError(MARK);
        show(i ? "  scaled" : "  nearest", CALL4(made, INITIALIZE, frame, 3, 3, i ? 3 : 0));
        line("    references", references(frame));
        fill(pixels, 0xcc, 64);
        show("    copy", CALL4(made, COPY_PIXELS, NULL, 16, 48, pixels));
        bytes("    pixels", pixels, 48);
        RELEASE(made);
    }
    CALL1(wic, NEW_CLIPPER, &made);
    SetLastError(MARK);
    show("  clipped", CALL2(made, INITIALIZE, frame, whole));
    line("    references", references(frame));
    RELEASE(made);
    for (i = 0; i < 3; i++) {
        made = FILL;
        SetLastError(MARK);
        line("  option", i);
        show("  bitmap", CALL3(wic, NEW_BITMAP_SOURCE, frame, i, &made));
        line("    references", references(frame));
        if (placed(made) == 1) {
            fill(pixels, 0xcc, 64);
            show("    copy", CALL4(made, COPY_PIXELS, whole, 16, 32, pixels));
            bytes("    pixels", pixels, 32);
            line("    references", references(frame));
            RELEASE(made);
        }
    }
    line("  references", references(frame));
}

static void sources(const unsigned char *data, DWORD size) {
    void *decoder = decoder_of(data, size), *frame, *first = NULL;
    DWORD i, count = 0, w, h, bits;
    CALL1(decoder, DECODER_COUNT, &count);
    for (i = 0; i < count; i++) {
        frame = FILL;
        SetLastError(MARK);
        line(" frame", i);
        show("  frame", CALL2(decoder, DECODER_FRAME, i, &frame));
        line("  first", frame == first);
        outline(frame, &w, &h, &bits);
        colors_of(frame);
        corner(frame, w, h, bits);
        held(frame);
        first = i == 0 ? frame : first;
        if (i != 0) {
            RELEASE(frame);
        }
    }
    line(" references", references(decoder));
    RELEASE(first);
    RELEASE(decoder);
}

/* 置き場の終わりが番地の幅を越える大きさ。 */
static void wrapped(const unsigned char *data, DWORD size) {
    void *decoder = decoder_of(data, size), *frame = NULL;
    DWORD i, end = 0u - (DWORD)pixels;
    DWORD sizes[6];
    WICRECT rect = {0, 0, 1, 2};
    sizes[0] = 0x7fffffffu;
    sizes[1] = end - 1;
    sizes[2] = end;
    sizes[3] = end + 1;
    sizes[4] = 0xfffffff0u;
    sizes[5] = 0xffffffffu;
    CALL2(decoder, DECODER_FRAME, 0, &frame);
    SetLastError(MARK);
    for (i = 0; i < 6; i++) {
        fill(pixels, 0xcc, 64);
        line("  size", i);
        show("  copy", CALL4(frame, COPY_PIXELS, &rect, 16, sizes[i], pixels));
        bytes("  pixels", pixels, 20);
    }
    RELEASE(frame);
    RELEASE(decoder);
}

/* 全体の色の表と絵の色の表の有無を変えた、1x1 の GIF のデコーダーのパレット。透明色は 1 番。 */
static void colorless(void) {
    static const unsigned char end[] = {2, 2, 0x44, 1, 0, 0x3b};
    unsigned char file[64];
    DWORD way, i;
    for (way = 0; way < 8; way++) {
        void *decoder, *frame = NULL;
        DWORD n = 0, w, h, bits;
        static const unsigned char head[] = {'G', 'I', 'F', '8', '9', 'a', 1, 0, 1, 0};
        static const unsigned char control[] = {0x21, 0xf9, 4, 1, 0, 0, 1, 0};
        static const unsigned char place[] = {0x2c, 0, 0, 0, 0, 1, 0, 1, 0};
        for (i = 0; i < sizeof head; i++) {
            file[n++] = head[i];
        }
        file[n++] = way & 1 ? 0x80 : 0;
        file[n++] = 0;
        file[n++] = 0;
        for (i = 0; way & 1 && i < 6; i++) {
            file[n++] = (unsigned char)(10 + i);
        }
        for (i = 0; way & 4 && i < sizeof control; i++) {
            file[n++] = control[i];
        }
        for (i = 0; i < sizeof place; i++) {
            file[n++] = place[i];
        }
        file[n++] = way & 2 ? 0x80 : 0;
        for (i = 0; way & 2 && i < 6; i++) {
            file[n++] = (unsigned char)(100 + i);
        }
        for (i = 0; i < sizeof end; i++) {
            file[n++] = end[i];
        }
        line("colors", way);
        decoder = decoder_of(file, n);
        if (decoder == NULL) {
            continue;
        }
        colors_at(decoder, DECODER_PALETTE);
        if (show("  frame", CALL2(decoder, DECODER_FRAME, 0, &frame)) == 0) {
            outline(frame, &w, &h, &bits);
            colors_of(frame);
            corner(frame, w, h, bits);
            RELEASE(frame);
        }
        RELEASE(decoder);
    }
}

void entry(void) {
    DWORD i, at = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < sizeof files / sizeof *files; i++) {
        put(files[i].name);
        put("\r\n");
        flows(small + at, files[i].size);
        sources(small + at, files[i].size);
        wrapped(small + at, files[i].size);
        at += files[i].size;
    }
    colorless();
    RELEASE(wic);
    ExitProcess(42);
}
