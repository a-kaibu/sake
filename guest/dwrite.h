/* DirectWrite を測るゲストの共通部分: インターフェイスの IID、仮想関数の番号、結果の書き出し。
 *
 * 並びは dwrite.h・dwrite_1.h・dwrite_2.h・dwrite_3.h の宣言の順。x86 の stdcall では float の引数は 4 バイトの語なので、
 * ビットの並び (DWORD) で渡す。float の戻り値は x87 のスタックから読む。 */
#ifndef SAKE_GUEST_DWRITE_H
#define SAKE_GUEST_DWRITE_H

#include "seh.h"

int _fltused = 0;

typedef long HRESULT;
typedef struct {
    DWORD a;
    unsigned short b;
    unsigned short c;
    unsigned char d[8];
} GUID;
typedef unsigned short WCHAR;

#define MARK 0x1234u
#define SLOT(object, index, type) ((type)(*(void ***)(object))[index])
#define COUNT(array) (sizeof(array) / sizeof(array)[0])

#define F_ONE 0x3f800000u
#define F_NEG_ONE 0xbf800000u
#define F_NEG_ZERO 0x80000000u
#define F_INF 0x7f800000u
#define F_NEG_INF 0xff800000u
#define F_NAN 0x7fc00000u
#define F_MAX 0x7f7fffffu
#define F_MIN 0x00000001u

typedef HRESULT(WINAPI *QIFN)(void *self, const GUID *iid, void **got);
typedef DWORD(WINAPI *GETFN)(void *self);
typedef float(WINAPI *GETFLOATFN)(void *self);
typedef HRESULT(WINAPI *SETFN)(void *self, DWORD value);
typedef HRESULT(WINAPI *OUTFN)(void *self, void *got);
typedef HRESULT(WINAPI *TWOFN)(void *self, const void *first, void *second);
typedef HRESULT(WINAPI *THREEFN)(void *self, DWORD first, DWORD second, DWORD third);
typedef HRESULT(WINAPI *OUT3FN)(void *self, DWORD *first, DWORD *second, DWORD *third);
typedef HRESULT(WINAPI *NAMEFN)(void *self, WCHAR *name, DWORD size);

IMPORT HRESULT WINAPI DWriteCreateFactory(DWORD type, const GUID *iid, void **factory);

typedef struct {
    const char *name;
    GUID iid;
} Named;

static const GUID IID_FACTORY = {0xb859ee5a, 0xd838, 0x4b5b, {0xa2, 0xe8, 0x1a, 0xdc, 0x7d, 0x93, 0xdb, 0x48}};
static const GUID IID_UNKNOWN = {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID IID_OTHER = {0x12345678, 0x1234, 0x5678, {0x9a, 0xbc, 0xde, 0xf0, 0x11, 0x22, 0x33, 0x44}};

/* 最後のエラーを読んで、次の測定のために据え直す。 */
static inline void put_error(void) {
    DWORD error = GetLastError();
    put(" error=");
    put_hex(error);
    SetLastError(MARK);
}

static inline void result(const char *name, HRESULT hr) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)hr);
    SetLastError(error);
    put_error();
    put("\r\n");
}

static inline DWORD float_bits(float value) {
    union {
        float value;
        DWORD bits;
    } u;
    u.value = value;
    return u.bits;
}

/* 出力先に書かれたもの: 触れていなければ 2、NULL なら 0、ポインタなら 1。 */
static inline DWORD kind_of(const void *got) {
    return got == NULL ? 0u : (got == (const void *)MARK ? 2u : 1u);
}

static inline void made(const char *name, HRESULT hr, const void *got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)hr);
    SetLastError(error);
    put_error();
    put(" out=");
    put_hex(kind_of(got));
    put("\r\n");
    SetLastError(MARK);
}

static inline DWORD add_ref(void *object) { return SLOT(object, 1, GETFN)(object); }
static inline DWORD release(void *object) { return SLOT(object, 2, GETFN)(object); }

/* 照会: 値、同じポインタか、放した後の参照の数。 */
static inline void query(const char *name, void *object, const GUID *iid) {
    void *got = (void *)MARK;
    HRESULT hr;
    SetLastError(MARK);
    hr = SLOT(object, 0, QIFN)(object, iid, &got);
    made(name, hr, got);
    if (hr == 0) {
        line("  same", got == object);
        line("  release", release(got));
    }
}

static inline void query_all(void *object, const Named *names, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        query(names[i].name, object, &names[i].iid);
    }
}

/* 例外: 番号と、触れた番地が 0x10000 より下か。 */
static Registration guard_frame;
static DWORD raised;

static inline int __cdecl on_raise(ExceptionRecord *record, Registration *frame, Context *context, void *dispatcher) {
    (void)context;
    (void)dispatcher;
    if ((record->flags & 6u) != 0) {
        return CONTINUE_SEARCH;
    }
    raised = record->code;
    RtlUnwind(frame, NULL, record, 0);
    resume_at(frame);
}

/* `body` を呼ぶ。例外で抜け出したなら番号を書いて 1。 */
static inline DWORD guarded(const char *name, void (*body)(void)) {
    DWORD escaped;
    raised = 0;
    escaped = attempt(&guard_frame, on_raise, body);
    if (escaped != 0) {
        put(name);
        put(" raised=");
        put_hex(raised);
        put("\r\n");
        SetLastError(MARK);
    }
    return escaped;
}

#endif
