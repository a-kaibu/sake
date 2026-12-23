/*
 * 透明な色 (tRNS) を持つ PNG の、流れの位置と、読んだ形式・パレット・画素の測定。ファイルは wicclear.h。終わりに、NULL を渡した
 * メタデータの読み手の方法が、デコーダーの参照の数を変えるかと、名前の並びの写しの持つ参照の数を書く。
 */
#include "wicmeta.h"
#include "wicclear.h"

static void *stream, *decoder, *frame;

static HRESULT did(const char *what, HRESULT hr) {
    DWORD error = GetLastError(), place[2] = {FILLED, FILLED};
    put("  ");
    put(what);
    put("=");
    put_hex((DWORD)hr);
    if (error != MARK) {
        put(" error=");
        put_hex(error);
    }
    CALL4(stream, STREAM_SEEK, 0, 0, 1, place);
    put(" at=");
    put_hex(place[0]);
    put("\r\n");
    SetLastError(MARK);
    return hr;
}

static HRESULT opened(const unsigned char *bytes, DWORD size) {
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, bytes, size);
    SetLastError(MARK);
    return did("decoder", CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder));
}

static void counted(const char *what, HRESULT hr) {
    put("  ");
    put(what);
    put("=");
    put_hex((DWORD)hr);
    line(" references", references(frame));
}

/* 並びの写しの写しと、元の並びを先に放したときの、参照の数。 */
static void copies(void *reader) {
    void *names = NULL, *first = NULL, *second = NULL;
    CALL1(reader, READER_ENUM, &names);
    counted("names", CALL1(names, ENUM_CLONE, &first));
    counted("clone of clone", CALL1(first, ENUM_CLONE, &second));
    line("  names references", references(names));
    line("  clone references", references(first));
    RELEASE(names);
    counted("release names", 0);
    RELEASE(second);
    counted("release second", 0);
    RELEASE(first);
    counted("release first", 0);
    CALL1(reader, READER_ENUM, &names);
    CALL1(names, ENUM_CLONE, &first);
    CALL1(names, ENUM_CLONE, &second);
    counted("two clones", 0);
    RELEASE(first);
    RELEASE(second);
    RELEASE(names);
    counted("release all", 0);
    first = frame;
    CALL1(first, FRAME_METADATA, &names);
    counted("another reader", 0);
    RELEASE(names);
    counted("release another", 0);
}

void entry(void) {
    DWORD i, at = 0;
    void *reader = NULL, *names = NULL, *clone = NULL;
    WCHAR *many[2] = {NULL, NULL};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < sizeof files / sizeof *files; i++) {
        put(files[i].name);
        put("\r\n");
        reader = NULL;
        if (opened(clears + at, files[i].size) == 0) {
            DWORD count = 0, pixel[2] = {FILLED, FILLED}, colors[4] = {0, 0, 0, 0};
            GUID format;
            void *palette = NULL;
            did("count", CALL1(decoder, DECODER_COUNT, &count));
            did("frame", CALL2(decoder, DECODER_FRAME, 0, &frame));
            CALL1(frame, GET_FORMAT, &format);
            bytes("  format", (const unsigned char *)&format, 16);
            CALL1(wic, NEW_PALETTE, &palette);
            SetLastError(MARK);
            if (did("palette", CALL1(frame, COPY_PALETTE, palette)) == 0) {
                CALL3(palette, PALETTE_COLORS, 4, colors, &count);
                bytes("  colors", (const unsigned char *)colors, 16);
            }
            RELEASE(palette);
            SetLastError(MARK);
            did("reader", CALL1(frame, FRAME_METADATA, &reader));
            did("copy", CALL4(frame, COPY_PIXELS, NULL, 8, 8, pixel));
            bytes("  pixel", (const unsigned char *)pixel, 8);
            {
                static const WCHAR name[] = {'/', 't', 'E', 'X', 't', 0};
                did("get", CALL2(reader, READER_GET, name, NULL));
            }
            did("copy", CALL4(frame, COPY_PIXELS, NULL, 8, 8, pixel));
            RELEASE(reader);
            RELEASE(frame);
            RELEASE(decoder);
        }
        RELEASE(stream);
        at += files[i].size;
    }
    put("null\r\n");
    opened(clears, files[0].size);
    CALL2(decoder, DECODER_FRAME, 0, &frame);
    counted("frame", 0);
    CALL1(frame, FRAME_METADATA, &reader);
    counted("reader", 0);
    counted("reader null", CALL1(frame, FRAME_METADATA, NULL));
    counted("container null", CALL1(reader, READER_CONTAINER, NULL));
    counted("location null", CALL3(reader, READER_LOCATION, 0, NULL, NULL));
    counted("names null", CALL1(reader, READER_ENUM, NULL));
    counted("get null", CALL2(reader, READER_GET, NULL, NULL));
    counted("names", CALL1(reader, READER_ENUM, &names));
    counted("next null", CALL3(names, ENUM_NEXT, 1, NULL, NULL));
    counted("clone null", CALL1(names, ENUM_CLONE, NULL));
    counted("clone null", CALL1(names, ENUM_CLONE, NULL));
    counted("next", CALL3(names, ENUM_NEXT, 2, many, NULL));
    counted("next end", CALL3(names, ENUM_NEXT, 2, many, NULL));
    counted("clone null", CALL1(names, ENUM_CLONE, NULL));
    counted("clone", CALL1(names, ENUM_CLONE, &clone));
    RELEASE(clone);
    counted("release", 0);
    RELEASE(names);
    counted("release", 0);
    copies(reader);
    RELEASE(reader);
    counted("release", 0);
    RELEASE(wic);
    ExitProcess(42);
}
