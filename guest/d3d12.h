/* Direct3D 12 のゲストが使う宣言。SDK のヘッダには依存しない。構造体は 32 ビットの d3d12.h の配置。 */
#ifndef SAKE_GUEST_D3D12_H
#define SAKE_GUEST_D3D12_H

#include "win.h"
#include "out.h"

typedef long HRESULT;

typedef struct {
    DWORD data1;
    unsigned short data2, data3;
    unsigned char data4[8];
} GUID;

/* 記述子の範囲 (1.0) */
typedef struct {
    DWORD type, count, base, space, offset;
} RANGE10;

/* 記述子の範囲 (1.1 と 1.2) */
typedef struct {
    DWORD type, count, base, space, flags, offset;
} RANGE11;

/* 根のパラメーター。body は表 (範囲の数・範囲の番地)、定数 (登録・空間・語の数)、記述子 (登録・空間・旗)。 */
typedef struct {
    DWORD type;
    DWORD body[3];
    DWORD visibility;
} PARAMETER;

/* 静的なサンプラー。flags は 1.2 だけにあるので、1.0 と 1.1 には 52 バイトずつ詰めて渡す。 */
typedef struct {
    DWORD filter, u, v, w, bias, anisotropy, comparison, border, min_lod, max_lod, reg, space, visibility;
} SAMPLER;

typedef struct {
    SAMPLER old;
    DWORD flags;
} SAMPLER12;

typedef struct {
    DWORD parameters;
    const void *parameter;
    DWORD samplers;
    const void *sampler;
    DWORD flags;
} ROOT;

typedef struct {
    DWORD version;
    ROOT root;
} VERSIONED;

IMPORT HRESULT WINAPI D3D12CreateDevice(void *adapter, DWORD level, const GUID *iid, void **device);
IMPORT HRESULT WINAPI D3D12CreateRootSignatureDeserializer(const void *data, SIZE_T size, const GUID *iid, void **made);
IMPORT HRESULT WINAPI D3D12CreateVersionedRootSignatureDeserializer(const void *data, SIZE_T size, const GUID *iid, void **made);
IMPORT HRESULT WINAPI D3D12EnableExperimentalFeatures(DWORD count, const GUID *iids, void *configs, DWORD *sizes);
IMPORT HRESULT WINAPI D3D12GetDebugInterface(const GUID *iid, void **out);
IMPORT HRESULT WINAPI D3D12GetInterface(const GUID *clsid, const GUID *iid, void **out);
IMPORT HRESULT WINAPI D3D12SerializeRootSignature(const ROOT *root, DWORD version, void **blob, void **error);
IMPORT HRESULT WINAPI D3D12SerializeVersionedRootSignature(const VERSIONED *root, void **blob, void **error);

typedef HRESULT(WINAPI *CALL0)(void *self);
typedef HRESULT(WINAPI *CALL1)(void *self, DWORD a);
typedef HRESULT(WINAPI *CALL2)(void *self, DWORD a, DWORD b);
typedef HRESULT(WINAPI *CALL3)(void *self, DWORD a, DWORD b, DWORD c);
typedef HRESULT(WINAPI *CALL5)(void *self, DWORD a, DWORD b, DWORD c, DWORD d, DWORD e);

/* オブジェクト `object` の `slot` 番目の方法を型 `type` で。 */
#define SLOT(type, object, slot) ((type)(*(void ***)(object))[slot])
#define UNSET ((void *)0xCCCCCCCCu)

static inline void field(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

/* 出力先の値: NULL は 0、元のままは 2、他は 1。 */
static inline DWORD shown(const void *value) {
    return value == NULL ? 0u : (value == UNSET ? 2u : 1u);
}

static inline DWORD fnv(const void *data, DWORD size) {
    const unsigned char *bytes = data;
    DWORD hash = 0x811C9DC5u, i;
    for (i = 0; i < size; i++) {
        hash = (hash ^ bytes[i]) * 0x01000193u;
    }
    return hash;
}

static inline const void *blob_bytes(void *blob) {
    return (const void *)SLOT(CALL0, blob, 3)(blob);
}

static inline DWORD blob_size(void *blob) {
    return (DWORD)SLOT(CALL0, blob, 4)(blob);
}

static inline DWORD release(void *object) {
    return (DWORD)SLOT(CALL0, object, 2)(object);
}

/* 文を引用符の中に。印字できない字は \xx。 */
static inline void put_text(const char *text, DWORD size) {
    static const char digits[] = "0123456789abcdef";
    char buffer[1024];
    DWORD at = 0, i;
    buffer[at++] = '"';
    for (i = 0; i < size && at < sizeof(buffer) - 8; i++) {
        unsigned char c = (unsigned char)text[i];
        if (c >= 0x20 && c < 0x7F && c != '\\') {
            buffer[at++] = (char)c;
        } else {
            buffer[at++] = '\\';
            buffer[at++] = digits[c >> 4];
            buffer[at++] = digits[c & 15];
        }
    }
    buffer[at++] = '"';
    buffer[at] = 0;
    put(buffer);
}

/* 語を 8 つずつの行に。 */
static inline void put_words(const DWORD *words, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        put(i % 8 == 0 ? "  " : " ");
        put_hex(words[i]);
        if (i % 8 == 7 || i + 1 == count) {
            put("\r\n");
        }
    }
}

#endif
