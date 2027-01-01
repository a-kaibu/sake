/*
 * IDWriteFactory::GetGdiInterop と IDWriteGdiInterop の LOGFONT との行き来: 参照の数え方、照会、引数の扱い。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

typedef HRESULT(WINAPI *INTEROPFN)(void *self, void **got);
typedef HRESULT(WINAPI *LOGFONTFN)(void *self, const void *logfont, void **got);
typedef HRESULT(WINAPI *FROMFONTFN)(void *self, void *font, void *logfont, BOOL *system);
typedef HRESULT(WINAPI *FROMFACEFN)(void *self, void *face, void *logfont);
typedef DWORD(WINAPI *REFFN)(void *self);
typedef HRESULT(WINAPI *MADE1)(void *self, void **got);
typedef HRESULT(WINAPI *QUERYFN)(void *self, const GUID *iid, void **got);

static const GUID IID_INTEROP = {0x1edd9491u, 0x9853, 0x4299, {0x89, 0x8f, 0x64, 0x32, 0x98, 0x3b, 0x6f, 0x3a}};
static const GUID IID_INTEROP1 = {0x4556be70u, 0x3abd, 0x4f70, {0x90, 0xbe, 0x42, 0x17, 0x80, 0xa6, 0xf5, 0x15}};
static const GUID IID_NEUTRAL = {0x00000000u, 0x0000, 0x0000, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID IID_STRANGE = {0x12345678u, 0x9853, 0x4299, {0x89, 0x8f, 0x64, 0x32, 0x98, 0x3b, 0x6f, 0x3a}};

static const char *const ASKED[] = {"MS Gothic", "ms gothic", "Segoe UI", "SEGOE UI", "Segoe UI Light", "Segoe UI Semibold", "Segoe UI Bold", "Verdana", "Arial", "Helvetica", "MS Shell Dlg", "@MS Gothic", "", "Meiryo"};
static const DWORD ASKED_WEIGHTS[] = {400, 551, 700, 900};

typedef struct {
    long height, width, escapement, orientation, weight;
    unsigned char italic, underline, strike, charset, out, clip, quality, pitch;
    WCHAR face[32];
} LOGFONT;

static DWORD refs(void *object) {
    SLOT(object, 1, REFFN)(object);
    return SLOT(object, 2, REFFN)(object);
}

static void say(const char *what, DWORD value) {
    add(what);
    add_field("=", value);
    flush();
}

static void asked_iid(void *interop, const char *what, const GUID *iid) {
    void *got = NULL;
    HRESULT hr = SLOT(interop, 0, QUERYFN)(interop, iid, &got);
    add(what);
    add_field("=", (DWORD)hr);
    add_field(" same=", got == interop);
    if (got != NULL) {
        add_field(" left=", release(got));
    }
    flush();
}

static LOGFONT log_of(const char *face, DWORD weight) {
    LOGFONT log;
    unsigned char *bytes = (unsigned char *)&log;
    DWORD i;
    for (i = 0; i < sizeof(log); i++) {
        bytes[i] = 0;
    }
    log.weight = (long)weight;
    for (i = 0; face[i] != 0; i++) {
        log.face[i] = (WCHAR)(unsigned char)face[i];
    }
    return log;
}

void entry(void) {
    void *a = NULL, *b = NULL, *other = NULL, *second = NULL, *font = NULL, *font2 = NULL, *family = NULL, *got = NULL, *face = NULL;
    static LOGFONT log, out_log;
    BOOL system = 7;
    DWORD i;
    unsigned char *bytes;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwgdi");
    say("factory", refs(factory));
    say("collection", refs(collection));
    SLOT(factory, 17, INTEROPFN)(factory, &a);
    say("after get factory", refs(factory));
    say("after get interop", refs(a));
    say("release", SLOT(a, 2, REFFN)(a));
    say("after release factory", refs(factory));
    SLOT(factory, 17, INTEROPFN)(factory, &b);
    say("again same", a == b);
    say("again interop", refs(b));
    say("again factory", refs(factory));
    DWriteCreateFactory(1, &IID_FACTORY, &second);
    SLOT(second, 17, INTEROPFN)(second, &other);
    say("isolated same", other == b);
    say("isolated interop", refs(other));
    say("isolated factory", refs(second));
    say("shared factory", refs(factory));
    SLOT(other, 2, REFFN)(other);
    say("isolated released factory", refs(second));

    log = log_of("Segoe UI", 400);
    say("before font factory", refs(factory));
    say("before font collection", refs(collection));
    say("create", (DWORD)SLOT(b, 3, LOGFONTFN)(b, &log, &font));
    say("font", refs(font));
    say("font factory", refs(factory));
    say("font collection", refs(collection));
    say("font interop", refs(b));
    SLOT(b, 3, LOGFONTFN)(b, &log, &font2);
    say("fresh", font != font2);
    say("two factory", refs(factory));
    say("two collection", refs(collection));
    SLOT(font, 3, MADE1)(font, &family);
    say("family", refs(family));
    SLOT(family, 3, MADE1)(family, &got);
    say("same collection", got == collection);
    say("collection via family", refs(got));
    release(got);
    SLOT(font2, 2, REFFN)(font2);
    release(family);
    say("after releases collection", refs(collection));
    release(font);
    say("after font collection", refs(collection));
    say("after font factory", refs(factory));

    /* 集まりをまだ作っていない工場で書体を作る */
    SLOT(second, 17, INTEROPFN)(second, &other);
    say("new factory before", refs(second));
    SLOT(other, 3, LOGFONTFN)(other, &log, &font);
    say("new factory font", refs(second));
    got = NULL;
    SLOT(second, 3, COLLECTIONFN)(second, &got, 0);
    say("new factory collection", refs(got));
    say("new factory after collection", refs(second));
    release(got);
    release(font);
    say("new factory released", refs(second));

    log = log_of("No Such Face", 400);
    font = (void *)MARK;
    SetLastError(1234);
    say("miss", (DWORD)SLOT(b, 3, LOGFONTFN)(b, &log, &font));
    say("miss out null", font == NULL);
    say("miss error", GetLastError());
    log = log_of("Segoe UI", 400);
    SetLastError(1234);
    SLOT(b, 3, LOGFONTFN)(b, &log, &font);
    say("hit error", GetLastError());
    /* NUL の無い名前 */
    for (i = 0; i < 32; i++) {
        log.face[i] = 'A';
    }
    say("unterminated", (DWORD)SLOT(b, 3, LOGFONTFN)(b, &log, &font2));

    bytes = (unsigned char *)&out_log;
    for (i = 0; i < sizeof(out_log); i++) {
        bytes[i] = 0xaa;
    }
    say("convert", (DWORD)SLOT(b, 4, FROMFONTFN)(b, font, &out_log, &system));
    add("bytes");
    for (i = 0; i < sizeof(out_log); i++) {
        add_hex(bytes[i], 2);
    }
    flush();
    system = 7;
    for (i = 0; i < sizeof(out_log); i++) {
        bytes[i] = 0xaa;
    }
    SetLastError(1234);
    say("null font", (DWORD)SLOT(b, 4, FROMFONTFN)(b, NULL, &out_log, &system));
    say("null font system", (DWORD)system);
    say("null font byte0", bytes[0]);
    say("null font byte27", bytes[27]);
    say("null font byte28", bytes[28]);
    say("null font last", bytes[sizeof(out_log) - 1]);
    say("null font error", GetLastError());
    SLOT(font, 13, MADE1)(font, &face);
    for (i = 0; i < sizeof(out_log); i++) {
        bytes[i] = 0xaa;
    }
    say("face", (DWORD)SLOT(b, 5, FROMFACEFN)(b, face, &out_log));
    add("bytes");
    for (i = 0; i < sizeof(out_log); i++) {
        add_hex(bytes[i], 2);
    }
    flush();
    for (i = 0; i < sizeof(out_log); i++) {
        bytes[i] = 0xaa;
    }
    say("null face", (DWORD)SLOT(b, 5, FROMFACEFN)(b, NULL, &out_log));
    say("null face byte0", bytes[0]);
    say("null face byte28", bytes[28]);
    say("null face last", bytes[sizeof(out_log) - 1]);
    release(face);
    release(font);
    SLOT(factory, 17, INTEROPFN)(factory, &b);
    asked_iid(b, "interop", &IID_INTEROP);
    asked_iid(b, "interop1", &IID_INTEROP1);
    asked_iid(b, "unknown", &IID_NEUTRAL);
    asked_iid(b, "other", &IID_STRANGE);
    font = (void *)MARK;
    say("null logfont", (DWORD)SLOT(b, 3, LOGFONTFN)(b, NULL, &font));
    say("null logfont out", font == NULL);
    for (i = 0; i < sizeof(ASKED) / sizeof(ASKED[0]); i++) {
        DWORD w, italic;
        for (w = 0; w < sizeof(ASKED_WEIGHTS) / sizeof(ASKED_WEIGHTS[0]); w++) {
            for (italic = 0; italic < 2; italic++) {
                log = log_of(ASKED[i], ASKED_WEIGHTS[w]);
                log.italic = (unsigned char)italic;
                font = (void *)MARK;
                add("from \"");
                add(ASKED[i]);
                add_field("\" ", ASKED_WEIGHTS[w]);
                add_field(" ", italic);
                add_field(" hr=", (DWORD)SLOT(b, 3, LOGFONTFN)(b, &log, &font));
                if (font != NULL) {
                    add_field(" weight=", SLOT(font, 4, REFFN)(font));
                    add_field(" style=", SLOT(font, 6, REFFN)(font));
                    add_field(" sim=", SLOT(font, 10, REFFN)(font));
                    SLOT(b, 4, FROMFONTFN)(b, font, &out_log, &system);
                    add_field(" lf=", (DWORD)out_log.weight);
                    add_field(" ", out_log.italic);
                    add(" \"");
                    add_wide(out_log.face);
                    add("\"");
                    add_field(" system=", (DWORD)system);
                    release(font);
                }
                flush();
            }
        }
    }
    say("release interop", SLOT(b, 2, REFFN)(b));
    say("end factory", refs(factory));
    put("dwgdi: done\r\n");
    ExitProcess(42);
}
