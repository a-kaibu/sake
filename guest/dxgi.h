/* DXGI と Direct3D 11 のゲストが使う宣言。SDK のヘッダには依存しない。方法は仮想関数の表の番号 (SDK の dxgi.h・d3d11.h の
 * 宣言の順) で呼ぶ。 */
#ifndef SAKE_GUEST_DXGI_H
#define SAKE_GUEST_DXGI_H

#include "out.h"

typedef struct {
    DWORD data1;
    unsigned short data2, data3;
    unsigned char data4[8];
} IID;

/* オブジェクト `object` の `slot` 番目の方法を型 `type` で。 */
#define SLOT(type, object, slot) ((type)(*(void ***)(object))[slot])

typedef DWORD(WINAPI *QUERY)(void *object, const IID *iid, void **out);
typedef DWORD(WINAPI *COUNT)(void *object);
typedef DWORD(WINAPI *GET)(void *object, void *out);
typedef DWORD(WINAPI *ENUM)(void *object, DWORD index, void **out);

enum { QUERY_INTERFACE, ADD_REF, RELEASE };
/* IDXGIObject。 */
enum { SET_PRIVATE_DATA = 3, SET_PRIVATE_DATA_INTERFACE, GET_PRIVATE_DATA, GET_PARENT };
/* IDXGIFactory・IDXGIFactory1。 */
enum { ENUM_ADAPTERS = 7, MAKE_WINDOW_ASSOCIATION, GET_WINDOW_ASSOCIATION, CREATE_SWAP_CHAIN, CREATE_SOFTWARE_ADAPTER, ENUM_ADAPTERS1, IS_CURRENT };
/* IDXGIAdapter・IDXGIAdapter1。 */
enum { ENUM_OUTPUTS = 7, ADAPTER_GET_DESC, CHECK_INTERFACE_SUPPORT, ADAPTER_GET_DESC1 };
/* IDXGIOutput。 */
enum { OUTPUT_GET_DESC = 7 };

static const IID IID_UNKNOWN = {0x00000000, 0x0000, 0x0000, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const IID IID_DXGI_FACTORY = {0x7b7166ec, 0x21c7, 0x44ae, {0xb2, 0x1a, 0xc9, 0xae, 0x32, 0x1a, 0xe3, 0x69}};
static const IID IID_DXGI_FACTORY1 = {0x770aae78, 0xf26f, 0x4dba, {0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87}};
static const IID IID_DXGI_FACTORY2 = {0x50c83a1c, 0xe072, 0x4c48, {0x87, 0xb0, 0x36, 0x30, 0xfa, 0x36, 0xa6, 0xd0}};
static const IID IID_DXGI_ADAPTER = {0x2411e7e1, 0x12ac, 0x4ccf, {0xbd, 0x14, 0x97, 0x98, 0xe8, 0x53, 0x4d, 0xc0}};
static const IID IID_DXGI_ADAPTER1 = {0x29038f61, 0x3839, 0x4626, {0x91, 0xfd, 0x08, 0x68, 0x79, 0x01, 0x1a, 0x05}};
static const IID IID_DXGI_ADAPTER2 = {0x0aa1ae0a, 0xfa0e, 0x4b84, {0x86, 0x44, 0xe0, 0x5f, 0xf8, 0xe5, 0xac, 0xb5}};
static const IID IID_DXGI_OUTPUT = {0xae02eedb, 0xc735, 0x4690, {0x8d, 0x52, 0x5a, 0x8d, 0xc2, 0x02, 0x13, 0xaa}};
static const IID IID_NOTHING = {0x5a5a5a5a, 0x5a5a, 0x5a5a, {0x5a, 0x5a, 0x5a, 0x5a, 0x5a, 0x5a, 0x5a, 0x5a}};

/* 参照の数 (足して戻す)。 */
static inline DWORD count(void *object) {
    SLOT(COUNT, object, ADD_REF)(object);
    return SLOT(COUNT, object, RELEASE)(object);
}

static inline void put_value(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

/* `object` に `iid` を尋ね、答え・同じ番地か・尋ねた後の `object` の数を書いて手放す。 */
static inline void ask(const char *name, void *object, const IID *iid) {
    void *got = (void *)0x11;
    DWORD answer;
    SetLastError(1234u);
    answer = SLOT(QUERY, object, QUERY_INTERFACE)(object, iid, &got);
    put("query.");
    put(name);
    put_value("hr", answer);
    put_value("same", got == object);
    put_value("null", got == NULL);
    put_value("error", GetLastError());
    put_value("count", count(object));
    if (answer == 0) {
        put_value("release", SLOT(COUNT, got, RELEASE)(got));
    }
    put("\r\n");
}

#endif
