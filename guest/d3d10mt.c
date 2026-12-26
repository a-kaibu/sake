/*
 * ID3D10Multithread: 守りの旗の初めの値・戻り値・装置と直ちの文脈の分け合いと、Enter・Leave が他のスレッドを止めるか。
 */
#include "d3d11.h"

IMPORT DWORD WINAPI D3D10CreateDevice(void *adapter, DWORD type, void *software, DWORD flags, DWORD sdk, void **out_device);
IMPORT HANDLE WINAPI CreateThread(void *security, DWORD stack, DWORD(WINAPI *start)(void *), void *value, DWORD flags, DWORD *id);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);
IMPORT HANDLE WINAPI CreateEventA(void *security, int manual, int set, const char *name);
IMPORT int WINAPI SetEvent(HANDLE event);

typedef void(WINAPI *VOID_CALL)(void *object);
typedef DWORD(WINAPI *SET_CALL)(void *object, DWORD value);
typedef DWORD(WINAPI *GET_CALL)(void *object);

enum { ENTER = 3, LEAVE = 4, SET = 5, GET_PROTECTED = 6 };

static const IID MULTITHREAD = {0x9b7e4e00, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}};

static void *multi_of(void *object) {
    void *got = NULL;
    put_value("hr", SLOT(QUERY, object, QUERY_INTERFACE)(object, &MULTITHREAD, &got));
    return got;
}

static DWORD get(void *multi) {
    return SLOT(GET_CALL, multi, GET_PROTECTED)(multi);
}

static void set(const char *name, void *multi, DWORD value) {
    put_value(name, SLOT(SET_CALL, multi, SET)(multi, value));
    put_value("get", get(multi));
}

static void *shared;
static HANDLE started;

static DWORD WINAPI enters(void *unused) {
    (void)unused;
    SetEvent(started);
    SLOT(VOID_CALL, shared, ENTER)(shared);
    SLOT(VOID_CALL, shared, LEAVE)(shared);
    return 7;
}

/* このスレッドが depth 回 Enter した状態で、別のスレッドの Enter が戻るか。戻らなければ Leave の後で戻るか。 */
static void contend(void *multi, DWORD depth) {
    DWORD i;
    HANDLE thread;
    shared = multi;
    for (i = 0; i < depth; i++) {
        SLOT(VOID_CALL, multi, ENTER)(multi);
    }
    started = CreateEventA(NULL, 0, 0, NULL);
    thread = CreateThread(NULL, 0, enters, NULL, 0, NULL);
    WaitForSingleObject(started, 0xFFFFFFFF);
    put_value("depth", depth);
    put_value("first", WaitForSingleObject(thread, 300));
    for (i = 0; i + 1 < depth; i++) {
        SLOT(VOID_CALL, multi, LEAVE)(multi);
    }
    put_value("but.one", WaitForSingleObject(thread, 300));
    if (depth != 0) {
        SLOT(VOID_CALL, multi, LEAVE)(multi);
    }
    put_value("left", WaitForSingleObject(thread, 5000));
    done();
}

static void looked(const char *name, void *made, void *immediate) {
    void *device, *context = NULL;
    put(name);
    device = multi_of(made);
    if (device == NULL) {
        done();
        return;
    }
    put_value("get", get(device));
    if (immediate != NULL) {
        context = multi_of(immediate);
        put_value("same", context == device);
        put_value("context.get", get(context));
    }
    done();
    set("true", device, 1);
    set("again", device, 1);
    set("five", device, 5);
    set("false", device, 0);
    set("minus", device, 0xFFFFFFFF);
    if (context != NULL) {
        put_value("context.get", get(context));
        set("context.false", context, 0);
        put_value("device.get", get(device));
    }
    done();
    set("on", device, 1);
    done();
    contend(device, 0);
    contend(device, 1);
    contend(device, 3);
    set("off", device, 0);
    done();
    contend(device, 1);
    if (context != NULL) {
        set("on", device, 1);
        shared = context;
        SLOT(VOID_CALL, device, ENTER)(device);
        started = CreateEventA(NULL, 0, 0, NULL);
        {
            HANDLE thread = CreateThread(NULL, 0, enters, NULL, 0, NULL);
            WaitForSingleObject(started, 0xFFFFFFFF);
            put_value("context.blocked", WaitForSingleObject(thread, 300));
            SLOT(VOID_CALL, device, LEAVE)(device);
            put_value("context.left", WaitForSingleObject(thread, 5000));
        }
        done();
        /* 守りを入れてから Enter し、守りを切ってから Leave する。 */
        set("on", device, 1);
        SLOT(VOID_CALL, device, ENTER)(device);
        set("off", device, 0);
        SLOT(VOID_CALL, device, LEAVE)(device);
        set("on", device, 1);
        done();
        shared = device;
        contend(device, 0);
    }
}

void entry(void) {
    void *made = NULL, *immediate = NULL, *made10 = NULL;
    DWORD level = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d10mt: start\r\n");
    D3D11CreateDevice(NULL, 5, NULL, 0, NULL, 0, 7, &made, &level, &immediate);
    looked("d3d11", made, immediate);
    D3D10CreateDevice(NULL, 5, NULL, 0, 29, &made10);
    looked("d3d10", made10, NULL);
    ExitProcess(42);
}
