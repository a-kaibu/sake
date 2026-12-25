/*
 * IDXGIFactory2 の画面の状態の知らせ (窓とイベントの登録・取り消し・知らせ方) と、IDXGIDevice の資源の手放しと取り戻しの組み合わせ。
 */
#include "d3d11.h"

IMPORT HANDLE WINAPI CreateWindowExA(DWORD ex, const char *cls, const char *title, DWORD style, int x, int y, int w, int h, HANDLE parent, HANDLE menu, HANDLE instance, void *param);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);

typedef struct {
    HANDLE hwnd;
    DWORD message;
    DWORD wParam;
    LONG lParam;
    DWORD time;
    LONG x, y;
} MSG;
IMPORT BOOL WINAPI PeekMessageA(MSG *msg, HANDLE hwnd, DWORD first, DWORD last, DWORD remove);
IMPORT LONG WINAPI DispatchMessageA(const MSG *msg);
IMPORT void WINAPI Sleep(DWORD ms);

static const IID IID_DEVICE_ = {0x54ec77fa, 0x1377, 0x44e6, {0x8c, 0x32, 0x88, 0xfd, 0x5f, 0x44, 0xc8, 0x4c}};
static const IID IID_RES = {0x035f3ab4, 0x482e, 0x4e50, {0xb4, 0x1f, 0x8a, 0x7f, 0x8b, 0xd8, 0x96, 0x0b}};

typedef DWORD(WINAPI *OFFER)(void *object, DWORD many, void **resources, DWORD priority);
typedef DWORD(WINAPI *RECLAIM)(void *object, DWORD many, void **resources, DWORD *discarded);
typedef DWORD(WINAPI *REG_WINDOW)(void *object, HANDLE hwnd, DWORD msg, DWORD *cookie);
typedef DWORD(WINAPI *REG_EVENT)(void *object, HANDLE event, DWORD *cookie);
typedef DWORD(WINAPI *MAKE_SURFACE)(void *object, const DWORD *desc, DWORD many, DWORD usage, const void *shared, void **out);
typedef void(WINAPI *UNREG)(void *object, DWORD cookie);

static void say(const char *name, DWORD answer) {
    put(name);
    put_value("hr", answer);
}

static void *factory;

static void *fresh(void) {
    void *made = NULL;
    CreateDXGIFactory1(&IID_DXGI_FACTORY1, &made);
    return made;
}

static void window_status(const char *name, void *object, DWORD slot, HANDLE window) {
    DWORD cookie = 0xCCCCCCCC;
    say(name, SLOT(REG_WINDOW, object, slot)(object, window, 0x400, &cookie));
    put_value("cookie", cookie);
    done();
}

static void event_status(const char *name, void *object, DWORD slot, HANDLE event) {
    DWORD cookie = 0xCCCCCCCC;
    say(name, SLOT(REG_EVENT, object, slot)(object, event, &cookie));
    put_value("cookie", cookie);
    put_value("set", WaitForSingleObject(event, 100) == 0);
    ResetEvent(event);
    put_value("again", WaitForSingleObject(event, 100) == 0);
    done();
}

static void status(void) {
    HANDLE window = CreateWindowExA(0, "static", "w", 0x00CF0000, 0, 0, 100, 80, NULL, NULL, GetModuleHandleA(NULL), NULL);
    HANDLE event = CreateEventA(NULL, 1, 0, NULL), other = CreateEventA(NULL, 1, 0, NULL);
    DWORD i;
    static const DWORD SLOTS[2][3] = {
        {FACTORY2_REGISTER_STEREO_STATUS_WINDOW, FACTORY2_REGISTER_STEREO_STATUS_EVENT, FACTORY2_UNREGISTER_STEREO_STATUS},
        {FACTORY2_REGISTER_OCCLUSION_STATUS_WINDOW, FACTORY2_REGISTER_OCCLUSION_STATUS_EVENT, FACTORY2_UNREGISTER_OCCLUSION_STATUS},
    };
    for (i = 0; i < 2; i++) {
        void *f = fresh(), *g = fresh();
        put_value("kind", i);
        done();
        event_status("event.first", f, SLOTS[i][1], event);
        event_status("event.second", f, SLOTS[i][1], event);
        event_status("event.other", f, SLOTS[i][1], other);
        window_status("window.after.event", f, SLOTS[i][0], window);
        SLOT(UNREG, f, SLOTS[i][2])(f, 1);
        event_status("event.reregister", f, SLOTS[i][1], event);
        SLOT(UNREG, f, SLOTS[i][2])(f, 2);
        SLOT(UNREG, f, SLOTS[i][2])(f, 1);
        window_status("window.after.unregister", f, SLOTS[i][0], window);
        window_status("window.other.factory", g, SLOTS[i][0], window);
        event_status("event.other.factory", g, SLOTS[i][1], event);
        SLOT(COUNT, f, RELEASE)(f);
        SLOT(COUNT, g, RELEASE)(g);
    }
    {
        void *f = fresh();
        put("both");
        done();
        event_status("stereo", f, SLOTS[0][1], event);
        event_status("occlusion", f, SLOTS[1][1], other);
        put_value("count", count(f));
        done();
    }
}

static void messages(void) {
    HANDLE window = CreateWindowExA(0, "static", "m", 0x00CF0000, 0, 0, 100, 80, NULL, NULL, GetModuleHandleA(NULL), NULL);
    HANDLE event = CreateEventA(NULL, 1, 0, NULL);
    DWORD i, cookie;
    MSG msg;
    void *f = fresh();
    static const DWORD SLOTS[2] = {FACTORY2_REGISTER_STEREO_STATUS_WINDOW, FACTORY2_REGISTER_OCCLUSION_STATUS_WINDOW};
    static const DWORD EVENTS[2] = {FACTORY2_REGISTER_STEREO_STATUS_EVENT, FACTORY2_REGISTER_OCCLUSION_STATUS_EVENT};
    for (i = 0; i < 2; i++) {
        while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
            DispatchMessageA(&msg);
        }
        window_status("message.window", f, SLOTS[i], window);
        Sleep(100);
        while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
            if (msg.message >= 0x400) {
                put("  posted");
                put_value("msg", msg.message);
                put_value("own", msg.hwnd == window);
                put_value("wparam", msg.wParam);
                put_value("lparam", (DWORD)msg.lParam);
                done();
            }
            DispatchMessageA(&msg);
        }
        put("message.done");
        done();
    }
    for (i = 0; i < 2; i++) {
        event_status("shared.event", f, EVENTS[i], event);
        say("event.junk", SLOT(REG_EVENT, f, EVENTS[i])(f, (HANDLE)0x1234, &cookie));
        put_value("error", GetLastError());
        done();
        say("event.nullout", SLOT(REG_EVENT, f, EVENTS[i])(f, event, NULL));
        done();
    }
}

static void surfaces(void) {
    void *dxgi = NULL, *made[2];
    static const DWORD GOOD[5] = {16, 8, 28, 4, 0};
    DWORD got[5];
    SLOT(QUERY, device, QUERY_INTERFACE)(device, &IID_DEVICE_, &dxgi);
    made[0] = NULL;
    say("surface.msaa", SLOT(MAKE_SURFACE, dxgi, DXGI_DEVICE3_CREATE_SURFACE)(dxgi, GOOD, 1, 0x20, NULL, made));
    done();
    if (made[0] != NULL) {
        put_value("desc", SLOT(GET, made[0], DXGI_SURFACE2_GET_DESC)(made[0], got));
        put_words(got, 5);
        done();
    }
}

static void offers(void) {
    static const DWORD plane[] = {4, 4, 1, 1, 28, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    void *made[3] = {NULL, NULL, NULL}, *asked[3], *dxgi = NULL, *mixed[3];
    DWORD discarded[4], i;
    SLOT(QUERY, device, QUERY_INTERFACE)(device, &IID_DEVICE_, &dxgi);
    for (i = 0; i < 3; i++) {
        SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D)(device, plane, NULL, &made[i]);
        SLOT(QUERY, made[i], QUERY_INTERFACE)(made[i], &IID_RES, &asked[i]);
    }
    say("offer.first", SLOT(OFFER, dxgi, DXGI_DEVICE3_OFFER_RESOURCES)(dxgi, 1, asked, 1));
    done();
    say("offer.mixed", SLOT(OFFER, dxgi, DXGI_DEVICE3_OFFER_RESOURCES)(dxgi, 3, asked, 1));
    done();
    say("reclaim.second", SLOT(RECLAIM, dxgi, DXGI_DEVICE3_RECLAIM_RESOURCES)(dxgi, 1, asked + 1, NULL));
    done();
    say("reclaim.first.nullout", SLOT(RECLAIM, dxgi, DXGI_DEVICE3_RECLAIM_RESOURCES)(dxgi, 1, asked, NULL));
    done();
    say("offer.one", SLOT(OFFER, dxgi, DXGI_DEVICE3_OFFER_RESOURCES)(dxgi, 1, asked + 1, 2));
    done();
    fill(discarded, sizeof discarded, 0xCC);
    say("reclaim.mixed", SLOT(RECLAIM, dxgi, DXGI_DEVICE3_RECLAIM_RESOURCES)(dxgi, 3, asked, discarded));
    put_words(discarded, 4);
    done();
    say("reclaim.one", SLOT(RECLAIM, dxgi, DXGI_DEVICE3_RECLAIM_RESOURCES)(dxgi, 1, asked + 1, discarded));
    done();
    mixed[0] = made[0];
    say("offer.d3d11", SLOT(OFFER, dxgi, DXGI_DEVICE3_OFFER_RESOURCES)(dxgi, 1, mixed, 1));
    done();
    say("offer.twice.same", SLOT(OFFER, dxgi, DXGI_DEVICE3_OFFER_RESOURCES)(dxgi, 1, asked, 1));
    done();
    mixed[0] = asked[2];
    mixed[1] = asked[2];
    say("offer.duplicate", SLOT(OFFER, dxgi, DXGI_DEVICE3_OFFER_RESOURCES)(dxgi, 2, mixed, 1));
    done();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_device();
    status();
    messages();
    offers();
    surfaces();
    put("dxginotify: end\r\n");
    ExitProcess(42);
}
