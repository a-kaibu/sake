/* 音の終端 (MMDevice API) と WASAPI のゲストが使う宣言。SDK のヘッダには依存しない。方法は仮想関数の表の番号
 * (SDK の mmdeviceapi.h・audioclient.h・propsys.h の宣言の順) で呼ぶ。番号の並びは
 * crates/sake/src/win/winmm/wasapi/vtables.rs と同じ (試験 com_vtables が確かめる)。 */
#ifndef SAKE_GUEST_WASAPI_H
#define SAKE_GUEST_WASAPI_H

#include "out.h"

typedef struct { DWORD a; unsigned short b, c; unsigned char d[8]; } GUID;
typedef struct { GUID set; DWORD number; } KEY;

/* PROPVARIANT。文字列は CoTaskMemAlloc の区画。 */
typedef struct {
    unsigned short type, reserved[3];
    union { DWORD word; unsigned short *text; } value;
    DWORD more;
} PROPERTY;

/* WAVEFORMATEXTENSIBLE (詰めて 40 バイト)。 */
#pragma pack(push, 1)
typedef struct {
    unsigned short tag, channels;
    DWORD rate, average;
    unsigned short align, bits, extra, valid;
    DWORD mask;
    GUID kind;
} FORMAT;
#pragma pack(pop)

/* オブジェクト `object` の `slot` 番目の方法を型 `type` で。 */
#define SLOT(type, object, slot) ((type)(*(void ***)(object))[slot])
#define KEPT ((void *)(~(__UINTPTR_TYPE__)0 / 5 * 4))
#define U(text) ((const unsigned short *)L##text)

typedef DWORD(WINAPI *QUERY)(void *object, const GUID *iid, void **out);
typedef DWORD(WINAPI *PLAIN)(void *object);
typedef DWORD(WINAPI *WORD_OUT)(void *object, void *out);
typedef DWORD(WINAPI *TWO_OUT)(void *object, void *first, void *second);
typedef DWORD(WINAPI *PICK)(void *object, DWORD first, DWORD second, void **out);
typedef DWORD(WINAPI *BY_NAME)(void *object, const unsigned short *name, void **out);
typedef DWORD(WINAPI *BY_NUMBER)(void *object, DWORD number, void **out);
typedef DWORD(WINAPI *ACTIVATE)(void *object, const GUID *iid, DWORD context, void *parameters, void **out);
typedef DWORD(WINAPI *VALUE)(void *object, const KEY *key, PROPERTY *out);
typedef DWORD(WINAPI *INITIALIZE)(void *object, DWORD mode, DWORD flags, long long length, long long period, const FORMAT *format, const GUID *session);
typedef DWORD(WINAPI *SUPPORTED)(void *object, DWORD mode, const FORMAT *format, FORMAT **closest);
typedef DWORD(WINAPI *RELEASED)(void *object, DWORD frames, DWORD flags);

IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT DWORD WINAPI CoInitialize(void *reserved);
IMPORT void WINAPI CoUninitialize(void);
IMPORT DWORD WINAPI CoCreateInstance(const GUID *clsid, void *outer, DWORD context, const GUID *iid, void **out);
IMPORT void WINAPI CoTaskMemFree(void *block);
IMPORT DWORD WINAPI PropVariantClear(PROPERTY *value);

/* どのインターフェイスでも同じ最初の番号。 */
enum { QUERY_INTERFACE, ADD_REF, RELEASE };

enum {
    ENUMERATOR_QUERY_INTERFACE,
    ENUMERATOR_ADD_REF,
    ENUMERATOR_RELEASE,
    ENUMERATOR_ENUM_AUDIO_ENDPOINTS,
    ENUMERATOR_GET_DEFAULT_AUDIO_ENDPOINT,
    ENUMERATOR_GET_DEVICE,
    ENUMERATOR_REGISTER_ENDPOINT_NOTIFICATION_CALLBACK,
    ENUMERATOR_UNREGISTER_ENDPOINT_NOTIFICATION_CALLBACK,
}; /* IMMDeviceEnumerator */

enum {
    COLLECTION_QUERY_INTERFACE,
    COLLECTION_ADD_REF,
    COLLECTION_RELEASE,
    COLLECTION_GET_COUNT,
    COLLECTION_ITEM,
}; /* IMMDeviceCollection */

enum {
    DEVICE_QUERY_INTERFACE,
    DEVICE_ADD_REF,
    DEVICE_RELEASE,
    DEVICE_ACTIVATE,
    DEVICE_OPEN_PROPERTY_STORE,
    DEVICE_GET_ID,
    DEVICE_GET_STATE,
}; /* IMMDevice */

enum {
    ENDPOINT_QUERY_INTERFACE,
    ENDPOINT_ADD_REF,
    ENDPOINT_RELEASE,
    ENDPOINT_GET_DATA_FLOW,
}; /* IMMEndpoint */

enum {
    STORE_QUERY_INTERFACE,
    STORE_ADD_REF,
    STORE_RELEASE,
    STORE_GET_COUNT,
    STORE_GET_AT,
    STORE_GET_VALUE,
    STORE_SET_VALUE,
    STORE_COMMIT,
}; /* IPropertyStore */

enum {
    CLIENT_QUERY_INTERFACE,
    CLIENT_ADD_REF,
    CLIENT_RELEASE,
    CLIENT_INITIALIZE,
    CLIENT_GET_BUFFER_SIZE,
    CLIENT_GET_STREAM_LATENCY,
    CLIENT_GET_CURRENT_PADDING,
    CLIENT_IS_FORMAT_SUPPORTED,
    CLIENT_GET_MIX_FORMAT,
    CLIENT_GET_DEVICE_PERIOD,
    CLIENT_START,
    CLIENT_STOP,
    CLIENT_RESET,
    CLIENT_SET_EVENT_HANDLE,
    CLIENT_GET_SERVICE,
    CLIENT_IS_OFFLOAD_CAPABLE,
    CLIENT_SET_CLIENT_PROPERTIES,
    CLIENT_GET_BUFFER_SIZE_LIMITS,
    CLIENT_GET_SHARED_MODE_ENGINE_PERIOD,
    CLIENT_GET_CURRENT_SHARED_MODE_ENGINE_PERIOD,
    CLIENT_INITIALIZE_SHARED_AUDIO_STREAM,
}; /* IAudioClient */

enum {
    RENDER_QUERY_INTERFACE,
    RENDER_ADD_REF,
    RENDER_RELEASE,
    RENDER_GET_BUFFER,
    RENDER_RELEASE_BUFFER,
}; /* IAudioRenderClient */

enum {
    CLOCK_QUERY_INTERFACE,
    CLOCK_ADD_REF,
    CLOCK_RELEASE,
    CLOCK_GET_FREQUENCY,
    CLOCK_GET_POSITION,
    CLOCK_GET_CHARACTERISTICS,
}; /* IAudioClock */

enum {
    CLOCK2_QUERY_INTERFACE,
    CLOCK2_ADD_REF,
    CLOCK2_RELEASE,
    CLOCK2_GET_DEVICE_POSITION,
}; /* IAudioClock2 */

enum {
    SIMPLE_QUERY_INTERFACE,
    SIMPLE_ADD_REF,
    SIMPLE_RELEASE,
    SIMPLE_SET_MASTER_VOLUME,
    SIMPLE_GET_MASTER_VOLUME,
    SIMPLE_SET_MUTE,
    SIMPLE_GET_MUTE,
}; /* ISimpleAudioVolume */

enum {
    LEVELS_QUERY_INTERFACE,
    LEVELS_ADD_REF,
    LEVELS_RELEASE,
    LEVELS_GET_CHANNEL_COUNT,
    LEVELS_SET_CHANNEL_VOLUME,
    LEVELS_GET_CHANNEL_VOLUME,
    LEVELS_SET_ALL_VOLUMES,
    LEVELS_GET_ALL_VOLUMES,
}; /* IAudioStreamVolume */

static const GUID ENUMERATOR = {0xbcde0395u, 0xe52f, 0x467c, {0x8e, 0x3d, 0xc4, 0x57, 0x92, 0x91, 0x69, 0x2e}};
static const GUID IID_UNKNOWN = {0, 0, 0, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID IID_ENUMERATOR = {0xa95664d2u, 0x9614, 0x4f35, {0xa7, 0x46, 0xde, 0x8d, 0xb6, 0x36, 0x17, 0xe6}};
static const GUID IID_COLLECTION = {0x0bd7a1beu, 0x7a1a, 0x44db, {0x83, 0x97, 0xcc, 0x53, 0x92, 0x38, 0x7b, 0x5e}};
static const GUID IID_DEVICE = {0xd666063fu, 0x1587, 0x4e43, {0x81, 0xf1, 0xb9, 0x48, 0xe8, 0x07, 0x36, 0x3f}};
static const GUID IID_ENDPOINT = {0x1be09788u, 0x6894, 0x4089, {0x85, 0x86, 0x9a, 0x2a, 0x6c, 0x26, 0x5a, 0xc5}};
static const GUID IID_STORE = {0x886d8eebu, 0x8cf2, 0x4446, {0x8d, 0x02, 0xcd, 0xba, 0x1d, 0xbd, 0xcf, 0x99}};
static const GUID IID_CLIENT = {0x1cb9ad4cu, 0xdbfa, 0x4c32, {0xb1, 0x78, 0xc2, 0xf5, 0x68, 0xa7, 0x03, 0xb2}};
static const GUID IID_RENDER = {0xf294acfcu, 0x3146, 0x4483, {0xa7, 0xbf, 0xad, 0xdc, 0xa7, 0xc2, 0x60, 0xe2}};
static const GUID IID_CAPTURE = {0xc8adbd64u, 0xe71e, 0x48a0, {0xa4, 0xde, 0x18, 0x5c, 0x39, 0x5c, 0xd3, 0x17}};

static inline DWORD release(void *object) {
    return SLOT(PLAIN, object, RELEASE)(object);
}

/* 答えと、その前に 1234 を据えた最後のエラー。 */
static inline void answer(const char *name, DWORD result) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(result);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(1234u);
}

static inline void pointer(const char *name, void *value) {
    put("  ");
    put(name);
    put(value == NULL ? "=null\r\n" : value == KEPT ? "=kept\r\n" : "=set\r\n");
}

/* 参照の数 (足して引く) と、答える面。 */
static inline void faces(const char *name, void *object) {
    static const GUID *const WANTED[] = {&IID_UNKNOWN, &IID_ENUMERATOR, &IID_COLLECTION, &IID_DEVICE, &IID_ENDPOINT, &IID_STORE, &IID_CLIENT, &IID_RENDER};
    static const char *const NAMES[] = {"unknown", "enumerator", "collection", "device", "endpoint", "store", "client", "render"};
    DWORD i;
    put(name);
    put(".faces\r\n");
    SetLastError(1234u);
    answer("  add", SLOT(PLAIN, object, ADD_REF)(object));
    answer("  release", release(object));
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        void *found = KEPT;
        put("  ");
        answer(NAMES[i], SLOT(QUERY, object, QUERY_INTERFACE)(object, WANTED[i], &found));
        pointer(found == object ? "itself" : "other", found);
        if (found != NULL && found != KEPT) {
            release(found);
        }
    }
}

static inline BOOL usable(void *object) {
    return object != NULL && object != KEPT;
}

/* 既定の出力の終端の、クライアント。 */
static inline void *speaker(void) {
    void *enumerator = NULL, *device = NULL, *client = NULL;
    CoCreateInstance(&ENUMERATOR, NULL, 0x17, &IID_ENUMERATOR, &enumerator);
    SLOT(PICK, enumerator, ENUMERATOR_GET_DEFAULT_AUDIO_ENDPOINT)(enumerator, 0, 0, &device);
    SLOT(ACTIVATE, device, DEVICE_ACTIVATE)(device, &IID_CLIENT, 0x17, NULL, &client);
    release(device);
    release(enumerator);
    SetLastError(1234u);
    return client;
}

#endif
