/* WIC の「プロセスで初めて」の最後のエラーと、読み込まれている DLL を書く手順 (guest/wicloaded.c・guest/wicinked.c)。ファイルは wicfiles.h。 */
#include "wicmeta.h"
#include "wicfiles.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);

static inline void loaded(void) {
    line("  windowscodecs", GetModuleHandleA("windowscodecs.dll") != NULL);
    line("  oleaut32", GetModuleHandleA("oleaut32.dll") != NULL);
    line("  extension", GetModuleHandleA("windowscodecsext.dll") != NULL);
    line("  photo", GetModuleHandleA("photometadatahandler.dll") != NULL);
    SetLastError(MARK);
}

/* ファイル `number` を開き、絵の覚え書きの読み手を作って閉じる。 */
static inline void opened(DWORD number) {
    DWORD i, at = 0;
    void *decoder, *frame = NULL, *reader = NULL;
    for (i = 0; i < number; i++) {
        at += files[i].size;
    }
    put(files[number].name);
    put("\r\n");
    decoder = decoder_of(small + at, files[number].size);
    show("  frame", CALL2(decoder, DECODER_FRAME, 0, &frame));
    if (show("  metadata", CALL1(frame, FRAME_METADATA, &reader)) == 0) {
        RELEASE(reader);
    }
    RELEASE(frame);
    RELEASE(decoder);
    SetLastError(MARK);
}

static inline void ink(void) {
    void *bitmap = NULL, *converter = NULL;
    CALL5(wic, NEW_BITMAP, 9, 7, &formats[F_BGR24].guid, 1, &bitmap);
    CALL1(wic, NEW_CONVERTER, &converter);
    SetLastError(MARK);
    show("cmyk", CALL7(converter, INITIALIZE, bitmap, &formats[F_CMYK].guid, 0, NULL, 0, 0, 0));
    RELEASE(converter);
    RELEASE(bitmap);
    SetLastError(MARK);
}

/* ファイル `number` の絵の覚え書きに、名前 `name` を二度尋ねる。 */
static inline void asked(DWORD number, const char *name) {
    void *stream = NULL, *decoder = NULL, *frame = NULL, *reader = NULL;
    WCHAR text[64];
    DWORD i, at = 0;
    for (i = 0; i < number; i++) {
        at += files[i].size;
    }
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, small + at, files[number].size);
    CALL4(wic, DECODER_STREAM, stream, NULL, 0, &decoder);
    CALL2(decoder, DECODER_FRAME, 0, &frame);
    CALL1(frame, FRAME_METADATA, &reader);
    widen(text, name);
    SetLastError(MARK);
    for (i = 0; i < 2; i++) {
        DWORD value[8] = {0};
        put(name);
        if (show("", CALL2(reader, READER_GET, text, value)) == 0) {
            RELEASE((void *)value[2]);
        }
        SetLastError(MARK);
    }
    RELEASE(reader);
    RELEASE(frame);
    RELEASE(decoder);
    RELEASE(stream);
    SetLastError(MARK);
}

/* PNG の絵の覚え書きに、名前 `name` を二度尋ねる。 */
static inline void noted(const char *name) {
    asked(3, name);
}

/* 形式 `from` から GUID `to` の形式へ変換できるかを尋ねる。 */
static inline void turns(const char *name, DWORD from, const GUID *to) {
    void *converter = NULL;
    BOOL answer = 2;
    CALL1(wic, NEW_CONVERTER, &converter);
    SetLastError(MARK);
    show(name, CALL3(converter, CAN_CONVERT, &formats[from].guid, to, &answer));
    line("  can", (DWORD)answer);
    RELEASE(converter);
    SetLastError(MARK);
}

/* 形式 `from` から `to` へ変換できるかを尋ねる。 */
static inline void can(const char *name, DWORD from, DWORD to) {
    turns(name, from, &formats[to].guid);
}
