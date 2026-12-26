/*
 * Direct2D の新しい版のインターフェイス (ID2D1Factory3 から 8、ID2D1Device2 から 7、ID2D1DeviceContext2 から 7) の照会と、版ごとの
 * CreateDevice・CreateDeviceContext の答え。
 */
#include "d2ddevice.h"

static const struct {
    const char *name;
    DWORD iid[4];
} newer[] = {
    {"factory3", {0x0869759Fu, 0x413F4F00u, 0xDA2B3EB0u, 0x0F4D4045u}},
    {"factory4", {0xBD4EC2D2u, 0x4BEE0662u, 0x296F8EBAu, 0x96E032F0u}},
    {"factory5", {0xC4349994u, 0x4B0F838Eu, 0x9944AB8Cu, 0xCCEA9E7Du}},
    {"factory6", {0xF9976F46u, 0x44C1F642u, 0x32DACA97u, 0x35262AEAu}},
    {"factory7", {0xBDC2BDD3u, 0x4DE6B96Cu, 0xD499F7BDu, 0xDE545474u}},
    {"factory8", {0x677C9311u, 0x4B1FF36Du, 0xD18686AEu, 0x3AFD3F22u}},
    {"device2", {0xA44472E1u, 0x4E608DFBu, 0x286E9284u, 0x8BCAC961u}},
    {"device3", {0x852F2087u, 0x4037802Cu, 0x2EFF60ABu, 0x01FCE67Eu}},
    {"device4", {0xD7BDB159u, 0x4A465683u, 0xDC729CBCu, 0x8B850B72u}},
    {"device5", {0xD55BA0A4u, 0x46946405u, 0xEE08F5AEu, 0xB458431Au}},
    {"device6", {0x7BFEF914u, 0x4BAD2D75u, 0x8DE187BEu, 0x6D7B07DBu}},
    {"device7", {0xF07C8968u, 0x4BA6DD4Eu, 0x6DEBBD9Cu, 0xBBDC5237u}},
    {"context2", {0x394EA6A3u, 0x43210C34u, 0xA26C0B95u, 0xC7E60B0Fu}},
    {"context3", {0x235A7496u, 0x414C8351u, 0x7266D4BCu, 0x008E2DABu}},
    {"context4", {0x8C427831u, 0x44763D90u, 0xFAC447B6u, 0xDBE449E3u}},
    {"context5", {0x7836D248u, 0x4DF668CCu, 0x99DEE8B9u, 0xB72EF61Bu}},
    {"context6", {0x985F7E37u, 0x4A194ED0u, 0xB015A398u, 0x06E3FDEDu}},
    {"context7", {0xEC891CF7u, 0x48519B69u, 0x094EEF9Du, 0x621E7715u}},
};

/* 版ごとの CreateDevice と CreateDeviceContext の番号。 */
static const DWORD factory_slots[] = {27, 28, 29, 30, 31, 32, 33};
static const DWORD device_slots[] = {11, 12, 15, 16, 19, 20, 21};

static void ask(const char *name, void *object) {
    DWORD i;
    all_faces(name, object);
    for (i = 0; i < sizeof newer / sizeof newer[0]; i++) {
        face(name, object, newer[i].name, newer[i].iid);
    }
}

/* 一つの装置の文脈を重ねて作り、放したときの、装置の参照の数。 */
static void several(void) {
    void *device = device_new(), *made[3];
    DWORD i;
    line("device.alone", references(device));
    for (i = 0; i < 3; i++) {
        made[i] = context_new(device, 0);
        line("device.after.made", references(device));
    }
    for (i = 0; i < 3; i++) {
        release_line("context.release", made[i]);
        line("device.after.release", references(device));
    }
    made[0] = context_new(device, 0);
    line("device.again", references(device));
    release_line("context.release", made[0]);
    release_line("device.release", device);
}

/* ウィンドウの描画先と、合わせた描画先の照会。 */
static void targets(void) {
    void *window_target, *compatible = UNTOUCHED;
    DWORD hr;
    target_start("d2dnewiid window");
    window_target = target_new();
    ask("window", window_target);
    hr = SLOT(CALL5, window_target, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(window_target, 0, 0, 0, 0, (DWORD)&compatible);
    made_line("compatible", hr, &compatible);
    if (hr == 0) {
        ask("compatible", compatible);
        release_line("compatible.release", compatible);
    }
    release_line("window.release", window_target);
    target_end("d2dnewiid window");
}

void entry(void) {
    void *made, *device, *context, *other;
    DWORD i, hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dnewiid");
    ask("factory", factory);
    for (i = 0; i < sizeof newer / sizeof newer[0]; i++) {
        made = UNTOUCHED;
        hr = D2D1CreateFactory(0, newer[i].iid, NULL, &made);
        made_line(newer[i].name, hr, &made);
        if (hr == 0) {
            release_line("release", made);
        }
    }
    device = device_new();
    ask("device", device);
    context = context_new(device, 0);
    ask("context", context);
    for (i = 0; i < sizeof factory_slots / sizeof factory_slots[0]; i++) {
        other = UNTOUCHED;
        hr = SLOT(CALL2, factory, factory_slots[i])(factory, (DWORD)dxgi, (DWORD)&other);
        line("slot", factory_slots[i]);
        made_line("factory.device", hr, &other);
        if (hr == 0) {
            line("refs", references(other));
            line("factory.refs", references(factory));
            release_line("release", other);
        }
    }
    for (i = 0; i < sizeof device_slots / sizeof device_slots[0]; i++) {
        other = UNTOUCHED;
        hr = SLOT(CALL2, device, device_slots[i])(device, 0, (DWORD)&other);
        line("slot", device_slots[i]);
        made_line("device.context", hr, &other);
        if (hr == 0) {
            line("refs", references(other));
            line("device.refs", references(device));
            context_state("state", other);
            release_line("release", other);
        }
    }
    release_line("context.release", context);
    release_line("device.release", device);
    several();
    measure_end("d2dnewiid");
    targets();
    ExitProcess(42);
}
