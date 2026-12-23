/*
 * スレッドのエラーの情報 (oleaut32 の SetErrorInfo・GetErrorInfo) の、IErrorInfo を渡すオブジェクトと、COM の初期化の終わり。
 *
 * 書き方は guest/errinfo.c と同じ。オブジェクトの QueryInterface は成功し、渡した番地の参照を一つ足す (跡は `?` と `+`)。
 * - set.first・get.*: スレッドの最初の呼び出しが SetErrorInfo。受け取った後は空になるか。受け取った参照は呼んだ側が放す。
 * - nest.*: 二度初期化した COM の、一度目と二度目の CoUninitialize。plain.*: 情報の無い CoUninitialize。ole.*: OleInitialize の終わり。
 * - thread.*: 最初の呼び出しが、予約の引数の誤りのスレッドと、情報を持ったまま終わるスレッド。
 */
#include "unknown.h"

IMPORT long WINAPI SetErrorInfo(DWORD reserved, void *info);
IMPORT long WINAPI GetErrorInfo(DWORD reserved, void **info);
IMPORT long WINAPI OleInitialize(void *reserved);
IMPORT void WINAPI OleUninitialize(void);
IMPORT long WINAPI CoInitialize(void *reserved);
IMPORT void WINAPI CoUninitialize(void);

/* 成功する QueryInterface。 */
static long WINAPI query(Unknown *self, const DWORD *iid, void **object) {
    add(' ');
    add(self->name);
    add('?');
    add_number(iid[0]);
    unknown_keep(self);
    *object = self;
    return 0;
}

static const void *const GIVING[3] = {(const void *)query, (const void *)unknown_keep, (const void *)unknown_release};

static Unknown first = {GIVING, 'a', 1};
static Unknown second = {GIVING, 'b', 1};

static void answer(long got) {
    DWORD error = GetLastError();
    add('=');
    add_number((DWORD)got);
    add_error(error);
}

static void set(const char *label, DWORD reserved, void *info) {
    add_text(label);
    SetLastError(MARK);
    answer(SetErrorInfo(reserved, info));
    finish();
}

static void get(const char *label, DWORD reserved) {
    void *info = (void *)0x5A5A5A5Au;
    add_text(label);
    SetLastError(MARK);
    answer(GetErrorInfo(reserved, &info));
    add_text(info == NULL ? " 0" : info == &first ? " a" : info == &second ? " b" : " kept");
    finish();
}

static void initialize(const char *label) {
    add_text(label);
    SetLastError(MARK);
    answer(CoInitialize(NULL));
    finish();
}

static void uninitialize(const char *label) {
    add_text(label);
    SetLastError(MARK);
    CoUninitialize();
    answer(0);
    finish();
}

static DWORD WINAPI refused(LPVOID unused) {
    (void)unused;
    set("thread.set.reserved", 1, &second);
    get("thread.get.reserved", 1);
    get("thread.get", 0);
    return 0;
}

static DWORD WINAPI holding(LPVOID unused) {
    (void)unused;
    initialize("thread.init");
    set("thread.set", 0, &second);
    return 0;
}

static void run(DWORD (WINAPI *start)(LPVOID)) {
    HANDLE thread = CreateThread(NULL, 0, start, NULL, 0, NULL);
    WaitForSingleObject(thread, 0xFFFFFFFFu);
    CloseHandle(thread);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("errgive: start\r\n");
    set("set.first", 0, &first);
    get("get.first", 0);
    get("get.empty", 0);
    set("set.over", 0, &first);
    set("set.over", 0, &second);
    get("get.over", 0);
    get("get.over.empty", 0);

    initialize("plain.init");
    uninitialize("plain.uninit");
    initialize("nest.init");
    initialize("nest.init");
    set("nest.set", 0, &first);
    uninitialize("nest.uninit");
    get("nest.get", 0);
    set("nest.set", 0, &first);
    uninitialize("nest.uninit");
    get("nest.get", 0);
    initialize("again.init");
    uninitialize("again.uninit");
    add_text("ole.init");
    SetLastError(MARK);
    answer(OleInitialize(NULL));
    finish();
    set("ole.set", 0, &first);
    add_text("ole.uninit");
    SetLastError(MARK);
    OleUninitialize();
    answer(0);
    finish();
    get("ole.get", 0);
    set("spare.set", 0, &first);
    uninitialize("spare.uninit");
    get("spare.get", 0);

    run(refused);
    run(holding);
    set("after.set", 0, &second);
    put("errgive: end\r\n");
    ExitProcess(42);
}
