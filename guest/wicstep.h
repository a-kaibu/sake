/*
 * メタデータの読み手の一歩ごとの、答え・最後のエラー・流れの位置の測定。プロセスで初めての動きを見るため、入れ物ごとに別のゲスト
 * (wicsteppng.c・wicstepjpeg.c・wicstepgif.c) が、そのファイルから始める。ファイルは wicstepfiles.h。
 */
#ifndef SAKE_GUEST_WICSTEP_H
#define SAKE_GUEST_WICSTEP_H

#include "wicmeta.h"
#include "wicstepfiles.h"

static void *stream, *decoder, *owner;
static int whole;

/* 答えと、変わった最後のエラーと、流れの位置を一行に書く。 */
static HRESULT did(const char *what, HRESULT hr) {
    DWORD error = GetLastError(), at[2] = {FILLED, FILLED};
    put("  ");
    put(what);
    put("=");
    put_hex((DWORD)hr);
    if (error != MARK) {
        put(" error=");
        put_hex(error);
    }
    CALL4(stream, STREAM_SEEK, 0, 0, 1, at);
    put(" at=");
    put_hex(at[0]);
    put("\r\n");
    SetLastError(MARK);
    return hr;
}

static void *opened(DWORD number) {
    void *reader = NULL;
    DWORD i, at = 0;
    for (i = 0; i < number; i++) {
        at += files[i].size;
    }
    stream = decoder = owner = NULL;
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, small + at, files[number].size);
    SetLastError(MARK);
    did("decoder", CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder));
    if (whole) {
        did("reader", CALL1(decoder, DECODER_METADATA, &reader));
    } else {
        did("frame", CALL2(decoder, DECODER_FRAME, 0, &owner));
        did("reader", CALL1(owner, FRAME_METADATA, &reader));
    }
    return reader;
}

static void closed(void *reader) {
    RELEASE(reader);
    if (owner != NULL) {
        RELEASE(owner);
    }
    RELEASE(decoder);
    RELEASE(stream);
    SetLastError(MARK);
}

static void *got(void *reader, const WCHAR *name, int asks) {
    DWORD variant[4] = {0, 0, 0, 0};
    HRESULT hr;
    put("   ");
    put_wide(name);
    put("\r\n");
    hr = CALL2(reader, READER_GET, name, asks ? variant : NULL);
    did("get", hr);
    if (hr == 0 && asks) {
        line("   kind", variant[0] & 0xffff);
        if ((variant[0] & 0xffff) == 13) {
            void *object = (void *)variant[2], *inner = NULL, *unknown = NULL;
            did("reader", QUERY(object, &IID_READER, &inner));
            QUERY(inner, &IID_UNKNOWN, &unknown);
            line("   same", (DWORD)(object == inner) | (DWORD)(object == unknown) << 1);
            RELEASE(unknown);
            RELEASE(object);
            SetLastError(MARK);
            return inner;
        }
    }
    return NULL;
}

static void *asked(void *reader, const char *text, int asks) {
    WCHAR name[64];
    widen(name, text);
    return got(reader, name, asks);
}

/* 名前を並べ、値を読む。失敗しても三度まで続ける。 */
static void listed(void *reader, DWORD depth) {
    void *names = NULL;
    DWORD failures = 0, count = 0, listed_some = 0;
    GUID guid;
    WCHAR place[64];
    did("container", CALL1(reader, READER_CONTAINER, &guid));
    did("location", CALL3(reader, READER_LOCATION, 64, place, &count));
    if (did("names", CALL1(reader, READER_ENUM, &names)) != 0) {
        return;
    }
    while (failures < 3) {
        WCHAR *name = NULL;
        DWORD done = FILLED;
        void *inner;
        HRESULT hr = CALL3(names, ENUM_NEXT, 1, &name, &done);
        did("next", hr);
        if (hr != 0) {
            failures++;
            line("   done", done);
            line("   out", placed(name));
            continue;
        }
        listed_some = 1;
        inner = got(reader, name, 1);
        {
            void *again = got(reader, name, 1);
            if (again != NULL) {
                RELEASE(again);
                SetLastError(MARK);
            }
        }
        got(reader, name, 0);
        if (inner != NULL) {
            if (depth < 2) {
                listed(inner, depth + 1);
            }
            RELEASE(inner);
        }
        did("free", (CoTaskMemFree(name), 0));
    }
    did("reset", CALL0(names, ENUM_RESET));
    if (listed_some) {
        did("skip", CALL1(names, ENUM_SKIP, 1));
    }
    {
        void *clone = NULL;
        did("clone", CALL1(names, ENUM_CLONE, &clone));
        if (clone != NULL) {
            WCHAR *many[3] = {NULL, NULL, NULL};
            DWORD done = FILLED, i;
            did("next 3", CALL3(clone, ENUM_NEXT, 3, many, &done));
            line("   done", done);
            for (i = 0; i < 3; i++) {
                line("   out", placed(many[i]));
            }
            RELEASE(clone);
        }
    }
    RELEASE(names);
    SetLastError(MARK);
}

static const char *const wanted[] = {"", "tEXt", "/", "/none", "/tEXt/", "/tEXt/Software", "/tEXt/{str=Software}", "/iTXt/Keyword", "/sRGB/{ushort=0}", "/app0/{ushort=0}", "/com/TextEntry", "/luminance/TableEntry",
    "/imgdesc/Left", "/logscrdesc/Width", "/{ushort=0}", "/{ushort=x}", "/[1]", "/[x]tEXt", "/tEXt/{wstr=Software}", "/{char=1}", "/[5000000000]tEXt", "/[1]tEXt/Title", "/iTXt/xmp"};

__attribute__((noreturn)) static void stepped(DWORD first, DWORD count) {
    DWORD n, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (n = 0; n < count; n++) {
        DWORD number = n == 0 ? first : n - 1;
        for (whole = 0; whole < 2; whole++) {
            void *reader;
            put(files[number].name);
            put(whole ? " whole\r\n" : "\r\n");
            reader = opened(number);
            if (reader == NULL) {
                if (owner != NULL) {
                    RELEASE(owner);
                }
                RELEASE(decoder);
                RELEASE(stream);
                continue;
            }
            listed(reader, 0);
            closed(reader);
            /* 作ってすぐに一つの名前を聞く。 */
            for (i = 0; n < 7 && i < sizeof wanted / sizeof *wanted; i++) {
                void *inner;
                reader = opened(number);
                inner = asked(reader, wanted[i], 1);
                if (inner != NULL) {
                    RELEASE(inner);
                }
                inner = asked(reader, wanted[i], 1);
                if (inner != NULL) {
                    RELEASE(inner);
                }
                closed(reader);
            }
        }
    }
    RELEASE(wic);
    ExitProcess(42);
}

#endif
