/*
 * ole32 の CoRegisterClassObject・CoGetClassObject・CoRevokeClassObject と、登録したクラスの CoCreateInstance。
 *
 * クラスのオブジェクトは呼ばれるたびに `名前?IID の先頭`・`名前+数`・`名前-数`・`名前.create`・`名前.lock` を書く。各行の
 * 終わりに `=HRESULT` を書く。
 */
#include "row.h"

typedef long HRESULT;

IMPORT HRESULT WINAPI CoInitialize(void *reserved);
IMPORT void WINAPI CoUninitialize(void);
IMPORT HRESULT WINAPI CoRegisterClassObject(const DWORD *clsid, void *object, DWORD context, DWORD flags, DWORD *cookie);
IMPORT HRESULT WINAPI CoRevokeClassObject(DWORD cookie);
IMPORT HRESULT WINAPI CoSuspendClassObjects(void);
IMPORT HRESULT WINAPI CoResumeClassObjects(void);
IMPORT HRESULT WINAPI CoGetClassObject(const DWORD *clsid, DWORD context, void *server, const DWORD *iid, void **object);
IMPORT HRESULT WINAPI CoCreateInstance(const DWORD *clsid, void *outer, DWORD context, const DWORD *iid, void **object);

static const DWORD IID_UNKNOWN_[4] = {0, 0, 0xC0, 0x46000000};
static const DWORD IID_FACTORY[4] = {1, 0, 0xC0, 0x46000000};
static const DWORD IID_OTHER[4] = {0x11111111, 2, 3, 4};
static const DWORD CLSID_A[4] = {0x5A4B0001, 0x11D00001, 0x0000A0B1, 0x00000001};
static const DWORD CLSID_B[4] = {0x5A4B0002, 0x11D00001, 0x0000A0B1, 0x00000002};

typedef struct Factory {
    const void *const *table;
    char name;
    DWORD count;
    int factory;
} Factory;

static void said(const Factory *self, char sign) {
    add(' ');
    add(self->name);
    add(sign);
}

static DWORD WINAPI keep(Factory *self) {
    self->count++;
    said(self, '+');
    add_number(self->count);
    return self->count;
}

static DWORD WINAPI drop(Factory *self) {
    self->count--;
    said(self, '-');
    add_number(self->count);
    return self->count;
}

static int whole;

static HRESULT WINAPI query(Factory *self, const DWORD *iid, void **object) {
    said(self, '?');
    add_number(iid[0]);
    if (whole) {
        add('.');
        add_number(iid[1]);
        add('.');
        add_number(iid[2]);
        add('.');
        add_number(iid[3]);
    }
    if (iid[0] == 0 && iid[3] == 0x46000000 && iid[2] == 0xC0) {
        keep(self);
        *object = self;
        return 0;
    }
    if (self->factory && iid[0] == 1 && iid[3] == 0x46000000) {
        keep(self);
        *object = self;
        return 0;
    }
    *object = NULL;
    return (HRESULT)0x80004002u;
}

static HRESULT WINAPI create(Factory *self, void *outer, const DWORD *iid, void **object) {
    said(self, '.');
    add_text("create:");
    add_number(iid[0]);
    add(outer != NULL ? 'o' : '-');
    keep(self);
    *object = self;
    return 0;
}

static HRESULT WINAPI lock_server(Factory *self, BOOL lock) {
    said(self, '.');
    add_text("lock");
    add_number((DWORD)lock);
    return 0;
}

static const void *const TABLE[5] = {(const void *)query, (const void *)keep, (const void *)drop, (const void *)create,
                                     (const void *)lock_server};

static Factory a = {TABLE, 'a', 1, 1};
static Factory b = {TABLE, 'b', 1, 1};
static Factory plain = {TABLE, 'p', 1, 0};


static DWORD cookie;
static DWORD cookie_b;

static void register_(const char *label, const DWORD *clsid, Factory *object, DWORD context, DWORD flags, DWORD *out_cookie) {
    add_text(label);
    add(':');
    if (out_cookie != NULL) {
        *out_cookie = 0xAAAAAAAAu;
    }
    {
        HRESULT got;
        got = CoRegisterClassObject(clsid, object, context, flags, out_cookie);
        add_text(" = ");
        add_hex((DWORD)got, 8);
        if (out_cookie != NULL) {
            add_text(*out_cookie == 0 ? " cookie=0" : *out_cookie == 0xAAAAAAAAu ? " cookie=kept" : " cookie=set");
        }
        finish();
    }
}

static void get(const char *label, const DWORD *clsid, DWORD context, const DWORD *iid) {
    void *object = (void *)1;
    HRESULT got;
    add_text(label);
    add(':');
    SetLastError(MARK);
    got = CoGetClassObject(clsid, context, NULL, iid, &object);
    add_error(GetLastError());
    add_text(" = ");
    add_hex((DWORD)got, 8);
    add_text(object == NULL ? " null" : object == &a ? " a" : object == &b ? " b" : object == (void *)1 ? " kept" : " other");
    if (got == 0 && object != NULL) {
        drop((Factory *)object);
    }
    finish();
}

static void make(const char *label, const DWORD *clsid, DWORD context) {
    void *object = (void *)1;
    HRESULT got;
    add_text(label);
    add(':');
    SetLastError(MARK);
    got = CoCreateInstance(clsid, NULL, context, IID_UNKNOWN_, &object);
    add_error(GetLastError());
    add_text(" = ");
    add_hex((DWORD)got, 8);
    add_text(object == NULL ? " null" : object == &a ? " a" : object == &b ? " b" : object == (void *)1 ? " kept" : " other");
    if (got == 0 && object != NULL) {
        drop((Factory *)object);
    }
    finish();
}

static void revoke(const char *label, DWORD which) {
    add_text(label);
    add(':');
    {
        HRESULT got;
        SetLastError(MARK);
        got = CoRevokeClassObject(which);
        add_error(GetLastError());
        add_text(" = ");
        add_hex((DWORD)got, 8);
        finish();
    }
}

static void simple(const char *label, HRESULT got) {
    add_text(label);
    add_text(": = ");
    add_hex((DWORD)got, 8);
    finish();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cocls: start\r\n");
    register_("before", CLSID_A, &a, 1, 1, &cookie);
    get("before.get", CLSID_A, 1, IID_FACTORY);
    revoke("before.revoke", 1);
    simple("before.suspend", CoSuspendClassObjects());
    simple("before.resume", CoResumeClassObjects());
    simple("init", CoInitialize(NULL));
    register_("null.object", CLSID_A, NULL, 1, 1, &cookie);
    register_("null.cookie", CLSID_A, &a, 1, 1, NULL);
    register_("context0", CLSID_A, &a, 0, 1, &cookie);
    get("context0.get", CLSID_A, 1, IID_FACTORY);
    revoke("context0.revoke", cookie);
    register_("flags.bad", CLSID_A, &a, 1, 0x100, &cookie);
    revoke("flags.bad.revoke", cookie);
    register_("a", CLSID_A, &a, 1, 1, &cookie);
    get("a.get", CLSID_A, 1, IID_FACTORY);
    get("a.get.unknown", CLSID_A, 1, IID_UNKNOWN_);
    get("a.get.other", CLSID_A, 1, IID_OTHER);
    get("a.get.local", CLSID_A, 4, IID_FACTORY);
    get("a.get.all", CLSID_A, 0x17, IID_FACTORY);
    get("a.get.zero", CLSID_A, 0, IID_FACTORY);
    make("a.make", CLSID_A, 1);
    make("a.make.local", CLSID_A, 4);
    register_("a.twice", CLSID_A, &b, 1, 1, &cookie_b);
    get("a.twice.get", CLSID_A, 1, IID_FACTORY);
    revoke("a.twice.revoke", cookie_b);
    revoke("a.revoke", cookie);
    revoke("a.revoke.again", cookie);
    revoke("revoke.zero", 0);
    get("a.gone", CLSID_A, 1, IID_FACTORY);
    register_("local", CLSID_A, &a, 4, 1, &cookie);
    get("local.get.inproc", CLSID_A, 1, IID_FACTORY);
    get("local.get.all", CLSID_A, 0x17, IID_FACTORY);
    get("local.get.handler", CLSID_A, 2, IID_FACTORY);
    revoke("local.revoke", cookie);
    register_("local.single", CLSID_A, &a, 4, 0, &cookie);
    get("local.single.inproc", CLSID_A, 1, IID_FACTORY);
    revoke("local.single.revoke", cookie);
    register_("separate", CLSID_A, &a, 4, 2, &cookie);
    get("separate.get.inproc", CLSID_A, 1, IID_FACTORY);
    revoke("separate.revoke", cookie);
    register_("handler", CLSID_A, &a, 2, 1, &cookie);
    get("handler.get.inproc", CLSID_A, 1, IID_FACTORY);
    get("handler.get.handler", CLSID_A, 2, IID_FACTORY);
    revoke("handler.revoke", cookie);
    register_("both", CLSID_A, &a, 5, 0, &cookie);
    get("both.get.inproc", CLSID_A, 1, IID_FACTORY);
    get("both.get.again", CLSID_A, 1, IID_FACTORY);
    revoke("both.revoke", cookie);
    register_("suspended", CLSID_A, &a, 1, 5, &cookie);
    get("suspended.get", CLSID_A, 1, IID_FACTORY);
    CoResumeClassObjects();
    get("resumed.get", CLSID_A, 1, IID_FACTORY);
    simple("suspend", CoSuspendClassObjects());
    get("suspend.get", CLSID_A, 1, IID_FACTORY);
    register_("while.suspended", CLSID_B, &b, 1, 1, &cookie_b);
    get("while.suspended.get", CLSID_B, 1, IID_FACTORY);
    revoke("while.suspended.revoke", cookie_b);
    revoke("suspended.revoke", cookie);
    register_("older", CLSID_A, &a, 1, 1, &cookie);
    register_("newer", CLSID_A, &b, 1, 1, &cookie_b);
    get("newer.get", CLSID_A, 1, IID_FACTORY);
    revoke("older.revoke", cookie);
    get("older.gone.get", CLSID_A, 1, IID_FACTORY);
    register_("older2", CLSID_A, &a, 1, 0, &cookie);
    get("older2.get", CLSID_A, 1, IID_FACTORY);
    get("older2.used.get", CLSID_A, 1, IID_FACTORY);
    revoke("newer.revoke", cookie_b);
    revoke("older2.revoke", cookie);
    revoke("revoke.unknown", 0x1234);
    register_("same", CLSID_A, &a, 1, 1, &cookie);
    register_("same.other", CLSID_B, &a, 1, 1, &cookie_b);
    add_text("same.cookies: = ");
    add(cookie == cookie_b ? 'y' : 'n');
    finish();
    revoke("same.other.revoke", cookie_b);
    revoke("same.revoke", cookie);
    revoke("same.revoke.again", cookie);
    register_("ctx2.f0", CLSID_A, &a, 2, 0, &cookie);
    get("ctx2.f0.get", CLSID_A, 1, IID_FACTORY);
    revoke("ctx2.f0.revoke", cookie);
    register_("ctx3", CLSID_A, &a, 3, 1, &cookie);
    get("ctx3.get", CLSID_A, 1, IID_FACTORY);
    revoke("ctx3.revoke", cookie);
    register_("ctx8", CLSID_A, &a, 8, 1, &cookie);
    get("ctx8.get", CLSID_A, 1, IID_FACTORY);
    revoke("ctx8.revoke", cookie);
    register_("ctx10", CLSID_A, &a, 0x10, 1, &cookie);
    get("ctx10.get", CLSID_A, 1, IID_FACTORY);
    revoke("ctx10.revoke", cookie);
    register_("ctx11", CLSID_A, &a, 0x11, 1, &cookie);
    get("ctx11.get", CLSID_A, 1, IID_FACTORY);
    revoke("ctx11.revoke", cookie);
    register_("ctx100", CLSID_A, &a, 0x100, 1, &cookie);
    get("ctx100.get", CLSID_A, 1, IID_FACTORY);
    revoke("ctx100.revoke", cookie);
    register_("ctx.high", CLSID_A, &a, 0x80000001u, 1, &cookie);
    get("ctx.high.get", CLSID_A, 1, IID_FACTORY);
    revoke("ctx.high.revoke", cookie);
    register_("ctx0.f0", CLSID_A, &a, 0, 0, &cookie);
    get("ctx0.f0.get", CLSID_A, 1, IID_FACTORY);
    revoke("ctx0.f0.revoke", cookie);
    register_("ctx0.f2", CLSID_A, &a, 0, 2, &cookie);
    get("ctx0.f2.get", CLSID_A, 1, IID_FACTORY);
    revoke("ctx0.f2.revoke", cookie);
    register_("f3", CLSID_A, &a, 1, 3, &cookie);
    get("f3.get", CLSID_A, 1, IID_FACTORY);
    revoke("f3.revoke", cookie);
    register_("f6", CLSID_A, &a, 4, 6, &cookie);
    get("f6.get", CLSID_A, 1, IID_FACTORY);
    revoke("f6.revoke", cookie);
    register_("f8", CLSID_A, &a, 1, 8, &cookie);
    get("f8.get", CLSID_A, 1, IID_FACTORY);
    revoke("f8.revoke", cookie);
    register_("f10", CLSID_A, &a, 1, 0x10, &cookie);
    get("f10.get", CLSID_A, 1, IID_FACTORY);
    revoke("f10.revoke", cookie);
    register_("f20", CLSID_A, &a, 1, 0x20, &cookie);
    get("f20.get", CLSID_A, 1, IID_FACTORY);
    revoke("f20.revoke", cookie);
    register_("f.sep.inproc", CLSID_A, &a, 1, 2, &cookie);
    get("f.sep.inproc.get", CLSID_A, 1, IID_FACTORY);
    revoke("f.sep.inproc.revoke", cookie);
    register_("single.fail", CLSID_A, &a, 1, 0, &cookie);
    get("single.fail.other", CLSID_A, 1, IID_OTHER);
    get("single.fail.then", CLSID_A, 1, IID_FACTORY);
    revoke("single.fail.revoke", cookie);
    register_("running", CLSID_A, &a, 1, 1, &cookie);
    simple("running.suspend", CoSuspendClassObjects());
    get("running.suspended.get", CLSID_A, 1, IID_FACTORY);
    CoResumeClassObjects();
    get("running.resumed.get", CLSID_A, 1, IID_FACTORY);
    revoke("running.revoke", cookie);
    register_("ctx8.f0", CLSID_A, &a, 8, 0, &cookie);
    get("ctx8.f0.get", CLSID_A, 1, IID_FACTORY);
    revoke("ctx8.f0.revoke", cookie);
    register_("ctx10.f2", CLSID_A, &a, 0x10, 2, &cookie);
    get("ctx10.f2.get", CLSID_A, 1, IID_FACTORY);
    revoke("ctx10.f2.revoke", cookie);
    register_("ctx5.f6", CLSID_A, &a, 5, 6, &cookie);
    get("ctx5.f6.get", CLSID_A, 1, IID_FACTORY);
    revoke("ctx5.f6.revoke", cookie);
    register_("local.f3", CLSID_A, &a, 4, 3, &cookie);
    get("local.f3.get", CLSID_A, 1, IID_FACTORY);
    revoke("local.f3.revoke", cookie);
    register_("local.f5", CLSID_A, &a, 4, 5, &cookie);
    get("local.f5.get", CLSID_A, 1, IID_FACTORY);
    revoke("local.f5.revoke", cookie);
    register_("local.f4", CLSID_A, &a, 4, 4, &cookie);
    get("local.f4.get", CLSID_A, 1, IID_FACTORY);
    revoke("local.f4.revoke", cookie);
    whole = 1;
    register_("agile", CLSID_A, &a, 1, 0x10, &cookie);
    whole = 0;
    register_("under", CLSID_A, &a, 1, 1, &cookie);
    register_("over", CLSID_A, &b, 4, 0, &cookie_b);
    get("over.get", CLSID_A, 1, IID_FACTORY);
    make("over.make", CLSID_A, 1);
    revoke("over.revoke", cookie_b);
    revoke("under.revoke", cookie);
    register_("local.only", CLSID_A, &a, 4, 1, &cookie);
    simple("suspend.local", CoSuspendClassObjects());
    revoke("local.only.revoke", cookie);
    register_("plain", CLSID_B, &plain, 1, 1, &cookie);
    get("plain.get", CLSID_B, 1, IID_FACTORY);
    get("plain.get.unknown", CLSID_B, 1, IID_UNKNOWN_);
    make("plain.make", CLSID_B, 1);
    revoke("plain.revoke", cookie);
    register_("kept", CLSID_B, &b, 1, 1, &cookie);
    register_("kept2", CLSID_A, &a, 1, 1, &cookie_b);
    add_text("uninit:");
    CoUninitialize();
    finish();
    simple("init.again", CoInitialize(NULL));
    get("after.get", CLSID_B, 1, IID_FACTORY);
    revoke("after.revoke", cookie);
    CoUninitialize();
    put("cocls: end\r\n");
    ExitProcess(42);
}
