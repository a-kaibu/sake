/*
 * DirectWrite がプロセスで初めての呼び出しに限って最後のエラーを 0 にする規則の測定の共通部分。
 *
 * 初めてかどうかはプロセスごとなので、呼ぶ順の違うゲスト (dwfirst.c・dwfirstmon.c・dwfirstloc.c) に分ける。
 */
#ifndef SAKE_GUEST_DWFIRST_H
#define SAKE_GUEST_DWFIRST_H

#include "dwrite.h"

typedef HRESULT(WINAPI *SUBSTITUTE)(void *self, DWORD method, const WCHAR *locale, DWORD ignore, void **got);
typedef HRESULT(WINAPI *CREATEFORMAT)(void *self, const WCHAR *family, void *collection, DWORD weight, DWORD style, DWORD stretch, DWORD size, const WCHAR *locale, void **got);
typedef HRESULT(WINAPI *CUSTOM)(void *self, DWORD gamma, DWORD contrast, DWORD level, DWORD geometry, DWORD mode, void **got);
typedef HRESULT(WINAPI *MONITORFN)(void *self, void *monitor, void **got);

static const WCHAR ARIAL[] = {'A', 'r', 'i', 'a', 'l', 0};
static const WCHAR ALONE[] = {'x', 0};
static const WCHAR SPACED[] = {'a', ' ', 'b', 0};
static const WCHAR JAPANESE[] = {'j', 'a', 0};
static const WCHAR LOOSE[] = {'a', 'a', '-', 'b', 0};

static void *factory;
static void *second;

static inline void start(const char *name) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(name);
    put(": start\r\n");
    SetLastError(MARK);
    result("factory", DWriteCreateFactory(1, &IID_FACTORY, &factory));
    result("second", DWriteCreateFactory(1, &IID_FACTORY, &second));
}

static inline __attribute__((noreturn)) void done(const char *name) {
    put(name);
    put(": done\r\n");
    ExitProcess(42);
}

/* 作れたものは放さない (放すことが次の測定に効かないように)。 */
static inline void create(const char *name, DWORD type, const GUID *iid) {
    void *got = (void *)MARK;
    HRESULT hr = DWriteCreateFactory(type, iid, &got);
    made(name, hr, got);
}

static inline void substitute(const char *name, DWORD method, const WCHAR *locale) {
    void *got = (void *)MARK;
    HRESULT hr = SLOT(factory, 22, SUBSTITUTE)(factory, method, locale, 0, &got);
    made(name, hr, got);
}

static inline void format(const char *name, void *maker, const WCHAR *family, DWORD weight, DWORD size, const WCHAR *locale) {
    void *got = (void *)MARK;
    HRESULT hr = SLOT(maker, 15, CREATEFORMAT)(maker, family, NULL, weight, 0, 5, size, locale, &got);
    made(name, hr, got);
}

static inline void custom(const char *name, void *maker, DWORD gamma) {
    void *got = (void *)MARK;
    HRESULT hr = SLOT(maker, 12, CUSTOM)(maker, gamma, F_ONE, F_ONE, 0, 0, &got);
    made(name, hr, got);
}

static inline void machine(const char *name) {
    void *got = (void *)MARK;
    HRESULT hr = SLOT(factory, 10, OUTFN)(factory, &got);
    made(name, hr, got);
}

static inline void monitor(const char *name, void *handle) {
    void *got = (void *)MARK;
    HRESULT hr = SLOT(factory, 11, MONITORFN)(factory, handle, &got);
    made(name, hr, got);
}

static inline void query_other(void) {
    query("query other", factory, &IID_OTHER);
}

#endif
