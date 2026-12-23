/*
 * プロセスで初めての IWICMetadataQueryReader の使い方の順ごとの、最後のエラーの測定: 値を受け取らずに塊を聞くとき、入れ子の読み手に
 * 名乗りの無い名前を聞くとき、壊れた塊のあるときの並び。ファイルは wicstepfiles.h。
 */
#include "wicmeta.h"
#include "wicstepfiles.h"

static void told(const char *what, HRESULT hr) {
    DWORD error = GetLastError();
    put(what);
    put("=");
    put_hex((DWORD)hr);
    if (error != MARK) {
        put(" error=");
        put_hex(error);
    }
    put("\r\n");
    SetLastError(MARK);
}

static void *reader_of(DWORD number) {
    void *decoder, *frame = NULL, *reader = NULL;
    DWORD i, at = 0;
    for (i = 0; i < number; i++) {
        at += files[i].size;
    }
    put(files[number].name);
    put("\r\n");
    decoder = decoder_of(small + at, files[number].size);
    CALL2(decoder, DECODER_FRAME, 0, &frame);
    CALL1(frame, FRAME_METADATA, &reader);
    RELEASE(frame);
    RELEASE(decoder);
    SetLastError(MARK);
    return reader;
}

static void *asked(void *reader, const char *text, int asks) {
    DWORD variant[4] = {0, 0, 0, 0};
    WCHAR name[64];
    void *inner = NULL;
    widen(name, text);
    SetLastError(MARK);
    told(text, CALL2(reader, READER_GET, name, asks ? variant : NULL));
    if ((variant[0] & 0xffff) == 13) {
        QUERY((void *)variant[2], &IID_READER, &inner);
        RELEASE((void *)variant[2]);
    }
    return inner;
}

static void names(void *reader) {
    void *list = NULL;
    DWORD i, k, some = 0;
    told("names", CALL1(reader, READER_ENUM, &list));
    for (k = 0; k < 2; k++) {
        for (i = 0; i < 14; i++) {
            WCHAR *name = NULL;
            DWORD done = FILLED;
            HRESULT hr = CALL3(list, ENUM_NEXT, 1, &name, &done);
            told("next", hr);
            line("  done", done);
            if (hr == 0) {
                some = 1;
                put("  ");
                put_wide(name);
                put("\r\n");
                CoTaskMemFree(name);
            } else if (hr == 1) {
                break;
            }
        }
        told("reset", CALL0(list, ENUM_RESET));
    }
    /* 並びの終わりを越える Skip は落ちる。 */
    if (some) {
        told("skip", CALL1(list, ENUM_SKIP, 1));
    }
    RELEASE(list);
    SetLastError(MARK);
}

void entry(void) {
    DWORD i;
    void *reader, *inner;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    SetLastError(MARK);
    reader = reader_of(0);
    asked(reader, "/sRGB", 0);
    asked(reader, "/sRGB", 0);
    inner = asked(reader, "/sRGB", 1);
    asked(inner, "name", 1);
    asked(inner, "name", 1);
    asked(reader, "name", 1);
    asked(reader, "name", 1);
    asked(reader, "/iTXt", 0);
    asked(reader, "/iTXt/xmp", 0);
    asked(reader, "/iTXt/xmp", 0);
    RELEASE(asked(reader, "/iTXt/xmp", 1));
    RELEASE(inner);
    RELEASE(reader);
    reader = reader_of(1);
    asked(reader, "/luminance", 0);
    asked(reader, "/luminance/none", 0);
    asked(reader, "/luminance/none", 0);
    asked(reader, "/luminance/TableEntry", 0);
    asked(reader, "/chrominance/{ushort=x}", 0);
    asked(reader, "/chrominance/{ushort=1}", 0);
    asked(reader, "/chrominance/", 0);
    asked(reader, "/chrominance/TableEntry", 0);
    RELEASE(reader);
    reader = reader_of(1);
    asked(reader, "/chrominance/", 0);
    asked(reader, "/chrominance/", 0);
    asked(reader, "/luminance/xmp", 0);
    asked(reader, "/luminance/TableEntry", 0);
    RELEASE(reader);
    for (i = 3; i < sizeof files / sizeof *files; i++) {
        reader = reader_of(i);
        if (reader == NULL) {
            continue;
        }
        names(reader);
        asked(reader, "/com", 0);
        asked(reader, "/app0/{ushort=0}", 0);
        asked(reader, "/luminance/TableEntry", 0);
        asked(reader, "/tEXt/{str=none}", 0);
        asked(reader, "/[1]tEXt/{str=none}", 0);
        inner = asked(reader, "/tEXt", 1);
        if (inner != NULL) {
            names(inner);
            names(inner);
            RELEASE(inner);
        }
        RELEASE(reader);
    }
    RELEASE(wic);
    ExitProcess(42);
}
