/* x64 の WASAPI のポインタの出力先が 8 バイトを書くことと、PROPVARIANT の大きさを尋ねるゲスト。 */
#include "wasapi.h"

static const KEY FULL_NAME = {{0xa45c254eu, 0xdf1c, 0x4efd, {0x80, 0x20, 0x67, 0xd1, 0x46, 0xa8, 0x50, 0xe0}}, 14};

/* 64 ビットのポインタの全部が null か、据えた値のままか、書かれた値か、下の 32 ビットだけが書かれた値か。 */
static void shape(const char *name, void *value) {
    __UINTPTR_TYPE__ bits = (__UINTPTR_TYPE__)value;
    put(name);
    put(value == NULL ? "=null\r\n" : value == KEPT ? "=kept\r\n" : (bits >> 32) == 0xccccccccu ? "=half\r\n" : "=set\r\n");
}

static void dump(const char *name, const unsigned char *bytes, DWORD from, DWORD to) {
    DWORD i;
    put(name);
    put("=");
    for (i = from; i < to; i++) {
        put_hex(bytes[i]);
        put(" ");
    }
    put("\r\n");
}

void entry(void) {
    void *enumerator = KEPT, *device = KEPT, *store = KEPT, *client = KEPT, *render = KEPT, *endpoint = KEPT;
    unsigned short *id = KEPT;
    FORMAT *mix = KEPT, *closest = KEPT;
    unsigned char value[40], *data = KEPT;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64wasapiwidth: start\r\n");
    line("initialize", CoInitialize(NULL));
    line("create", CoCreateInstance(&ENUMERATOR, NULL, 0x17, &IID_ENUMERATOR, &enumerator));
    shape("  enumerator", enumerator);
    line("missing", SLOT(PICK, enumerator, ENUMERATOR_GET_DEFAULT_AUDIO_ENDPOINT)(enumerator, 1, 0, &device));
    shape("  device", device);
    line("default", SLOT(PICK, enumerator, ENUMERATOR_GET_DEFAULT_AUDIO_ENDPOINT)(enumerator, 0, 0, &device));
    shape("  device", device);
    line("endpoint", SLOT(QUERY, device, QUERY_INTERFACE)(device, &IID_ENDPOINT, &endpoint));
    shape("  endpoint", endpoint);
    line("refused", SLOT(QUERY, device, QUERY_INTERFACE)(device, &IID_CLIENT, &client));
    shape("  client", client);
    line("id", SLOT(WORD_OUT, device, DEVICE_GET_ID)(device, &id));
    shape("  id", id);
    CoTaskMemFree(id);
    line("store", SLOT(BY_NUMBER, device, DEVICE_OPEN_PROPERTY_STORE)(device, 0, &store));
    shape("  store", store);
    for (i = 0; i < sizeof value; i++) {
        value[i] = 0xdd;
    }
    line("value", SLOT(VALUE, store, STORE_GET_VALUE)(store, &FULL_NAME, (PROPERTY *)value));
    dump("  head", value, 0, 8);
    shape("  text", *(void **)(value + 8));
    dump("  rest", value, 16, sizeof value);
    PropVariantClear((PROPERTY *)value);
    line("activate", SLOT(ACTIVATE, device, DEVICE_ACTIVATE)(device, &IID_CLIENT, 0x17, NULL, &client));
    shape("  client", client);
    line("mix", SLOT(WORD_OUT, client, CLIENT_GET_MIX_FORMAT)(client, &mix));
    shape("  mix", mix);
    line("closest.same", SLOT(SUPPORTED, client, CLIENT_IS_FORMAT_SUPPORTED)(client, 0, mix, &closest));
    shape("  closest", closest);
    line("prepare", SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, 0, 1000000, 0, mix, NULL));
    line("service.other", SLOT(QUERY, client, CLIENT_GET_SERVICE)(client, &IID_CAPTURE, &render));
    shape("  render", render);
    line("service", SLOT(QUERY, client, CLIENT_GET_SERVICE)(client, &IID_RENDER, &render));
    shape("  render", render);
    line("borrow", SLOT(BY_NUMBER, render, RENDER_GET_BUFFER)(render, 16, (void **)&data));
    shape("  data", data);
    line("return", SLOT(RELEASED, render, RENDER_RELEASE_BUFFER)(render, 16, 2));
    line("borrow.beyond", SLOT(BY_NUMBER, render, RENDER_GET_BUFFER)(render, 0x100000, (void **)&data));
    shape("  data", data);
    CoTaskMemFree(mix);
    release(render);
    release(client);
    release(store);
    release(endpoint);
    release(device);
    release(enumerator);
    CoUninitialize();
    ExitProcess(42);
}
