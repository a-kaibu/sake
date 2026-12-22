#include "wasapi.h"
/*
 * 音の終端のオブジェクトの参照と、出力の区画の中身の縦断シナリオ (体験版 35b2 の FMOD): 終端の持つ名前の項目、参照の数を分け合う
 * もう一つのポインタ、返した後の区画の中身。鳴らさないので、区画に置く値は音にならない。
 */

/* `object` のもう一つのポインタ: 同じポインタが返るか、数を分け合うか。 */
static void inner(const char *name, void *object, const GUID *iid, const GUID *other) {
    void *first = NULL, *second = NULL, *back = NULL;
    put(name);
    put("\r\n");
    SLOT(QUERY, object, QUERY_INTERFACE)(object, other, &first);
    line("  object.add", SLOT(PLAIN, object, ADD_REF)(object));
    line("  object.release", release(object));
    line("  inner.add", SLOT(PLAIN, first, ADD_REF)(first));
    line("  inner.release", release(first));
    SLOT(QUERY, object, QUERY_INTERFACE)(object, other, &second);
    line("  same", first == second);
    line("  second.release", release(second));
    line("  back", SLOT(QUERY, first, QUERY_INTERFACE)(first, iid, &back));
    line("  original", back == object);
    line("  back.release", release(back));
    second = NULL;
    SLOT(QUERY, first, QUERY_INTERFACE)(first, other, &second);
    line("  itself", first == second);
    line("  second.release", release(second));
    line("  first.release", release(first));
    line("  object.add", SLOT(PLAIN, object, ADD_REF)(object));
    line("  object.release", release(object));
}

void entry(void) {
    void *enumerator = NULL, *device = NULL, *store = NULL, *again = NULL, *both = NULL, *client, *render = NULL;
    DWORD i;
    FORMAT *mix = NULL;
    DWORD *data = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wasapiface: start\r\n");
    CoInitialize(NULL);
    CoCreateInstance(&ENUMERATOR, NULL, 0x17, &IID_ENUMERATOR, &enumerator);
    SLOT(PICK, enumerator, ENUMERATOR_GET_DEFAULT_AUDIO_ENDPOINT)(enumerator, 0, 0, &device);
    inner("device", device, &IID_DEVICE, &IID_ENDPOINT);
    SLOT(BY_NUMBER, device, DEVICE_OPEN_PROPERTY_STORE)(device, 0, &store);
    SLOT(BY_NUMBER, device, DEVICE_OPEN_PROPERTY_STORE)(device, 0, &again);
    line("store.same", store == again);
    line("again.release", release(again));
    SLOT(BY_NUMBER, device, DEVICE_OPEN_PROPERTY_STORE)(device, 2, &again);
    line("store.both", store == again);
    SLOT(BY_NUMBER, device, DEVICE_OPEN_PROPERTY_STORE)(device, 2, &both);
    line("both.same", both == again);
    line("both.release", release(both));
    SLOT(BY_NUMBER, device, DEVICE_OPEN_PROPERTY_STORE)(device, 1, &both);
    line("write.read", both == store);
    line("write.both", both == again);
    line("both.release", release(both));
    line("again.release", release(again));
    SLOT(BY_NUMBER, device, DEVICE_OPEN_PROPERTY_STORE)(device, 2, &both);
    line("both.kept", both == again);
    line("both.release", release(both));
    SLOT(BY_NUMBER, device, DEVICE_OPEN_PROPERTY_STORE)(device, 1, &both);
    line("write.release", release(both));
    line("store.release", release(store));
    again = NULL;
    SLOT(BY_NUMBER, device, DEVICE_OPEN_PROPERTY_STORE)(device, 0, &again);
    line("store.kept", store == again);
    line("device.add", SLOT(PLAIN, device, ADD_REF)(device));
    line("device.release", release(device));
    line("device.release", release(device));
    line("store.add", SLOT(PLAIN, store, ADD_REF)(store));
    line("store.release", release(store));
    line("store.release", release(store));

    client = speaker();
    SLOT(WORD_OUT, client, CLIENT_GET_MIX_FORMAT)(client, &mix);
    inner("client", client, &IID_CLIENT, &IID_UNKNOWN);
    line("prepare", SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, 0, 400000, 0, mix, NULL));
    SLOT(QUERY, client, CLIENT_GET_SERVICE)(client, &IID_RENDER, &render);
    inner("client.served", client, &IID_CLIENT, &IID_UNKNOWN);
    inner("render", render, &IID_RENDER, &IID_UNKNOWN);
    SLOT(BY_NUMBER, render, RENDER_GET_BUFFER)(render, 480, (void **)&data);
    for (i = 0; i < 480 * 2; i++) {
        data[i] = 0x0D000001u;
    }
    SLOT(RELEASED, render, RENDER_RELEASE_BUFFER)(render, 480, 0);
    SLOT(BY_NUMBER, render, RENDER_GET_BUFFER)(render, 480, (void **)&data);
    line("kept", data[0]);
    line("kept.last", data[959]);
    SLOT(RELEASED, render, RENDER_RELEASE_BUFFER)(render, 480, 2);
    SLOT(BY_NUMBER, render, RENDER_GET_BUFFER)(render, 480, (void **)&data);
    line("silent", data[0]);
    SLOT(RELEASED, render, RENDER_RELEASE_BUFFER)(render, 0, 0);
    line("render.release", release(render));
    line("client.release", release(client));
    line("enumerator.release", release(enumerator));
    CoTaskMemFree(mix);
    CoUninitialize();
    put("wasapiface: end\r\n");
    ExitProcess(42);
}
