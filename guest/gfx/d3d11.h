/* Direct3D 11 の表の番号・構造と、「Microsoft Basic Render Driver」の装置を作る手順 (SDK の d3d11.h の宣言の順)。 */
#ifndef SAKE_GUEST_D3D11_H
#define SAKE_GUEST_D3D11_H

#include "dxgi.h"

IMPORT DWORD WINAPI CreateDXGIFactory1(const IID *iid, void **out);
IMPORT DWORD WINAPI D3D11CreateDevice(void *adapter, DWORD type, HANDLE software, DWORD flags, const DWORD *levels, DWORD count, DWORD sdk, void **device, DWORD *level, void **context);

/* ID3D11Device。 */
enum {
    CREATE_BUFFER = 3, CREATE_TEXTURE1D, CREATE_TEXTURE2D, CREATE_TEXTURE3D, CREATE_SRV, CREATE_UAV, CREATE_RTV, CREATE_DSV, CREATE_INPUT_LAYOUT,
    CREATE_VERTEX_SHADER, CREATE_GEOMETRY_SHADER, CREATE_GEOMETRY_SHADER_SO, CREATE_PIXEL_SHADER, CREATE_HULL_SHADER, CREATE_DOMAIN_SHADER,
    CREATE_COMPUTE_SHADER, CREATE_CLASS_LINKAGE, CREATE_BLEND, CREATE_DEPTH_STENCIL, CREATE_RASTERIZER, CREATE_SAMPLER, CREATE_QUERY
};
/* ID3D11DeviceChild・ID3D11Resource・ID3D11View・ID3D11Asynchronous。 */
enum { CHILD_DEVICE = 3, CHILD_GET_PRIVATE, CHILD_SET_PRIVATE, CHILD_SET_PRIVATE_INTERFACE, RESOURCE_TYPE, RESOURCE_SET_PRIORITY, RESOURCE_GET_PRIORITY, RESOURCE_DESC };
enum { VIEW_RESOURCE = 7, VIEW_DESC };
enum { STATE_DESC = 7 };
enum { ASYNC_SIZE = 7, QUERY_DESC };
/* ID3D11DeviceContext。 */
enum {
    VS_SET_CB = 7, PS_SET_SRV, PS_SET_SHADER, PS_SET_SAMPLERS, VS_SET_SHADER, DRAW_INDEXED, DRAW, MAP, UNMAP, PS_SET_CB, IA_SET_LAYOUT, IA_SET_VB,
    IA_SET_IB, DRAW_INDEXED_INSTANCED, DRAW_INSTANCED, GS_SET_CB, GS_SET_SHADER, IA_SET_TOPOLOGY, VS_SET_SRV, VS_SET_SAMPLERS, BEGIN, END, GET_DATA,
    SET_PREDICATION, GS_SET_SRV, GS_SET_SAMPLERS, OM_SET_RT, OM_SET_RT_UAV, OM_SET_BLEND, OM_SET_DEPTH, SO_SET, DRAW_AUTO, DRAW_INDEXED_INDIRECT,
    DRAW_INDIRECT, DISPATCH, DISPATCH_INDIRECT, RS_SET_STATE, RS_SET_VIEWPORTS, RS_SET_SCISSORS, COPY_REGION, COPY_RESOURCE, UPDATE, COPY_COUNT,
    CLEAR_RTV, CLEAR_UAV_UINT, CLEAR_UAV_FLOAT, CLEAR_DSV, GENERATE_MIPS, SET_MIN_LOD, GET_MIN_LOD, RESOLVE, EXECUTE, HS_SET_SRV, HS_SET_SHADER,
    HS_SET_SAMPLERS, HS_SET_CB, DS_SET_SRV, DS_SET_SHADER, DS_SET_SAMPLERS, DS_SET_CB, CS_SET_SRV, CS_SET_UAV, CS_SET_SHADER, CS_SET_SAMPLERS,
    CS_SET_CB, VS_GET_CB, PS_GET_SRV, PS_GET_SHADER, PS_GET_SAMPLERS, VS_GET_SHADER, PS_GET_CB, IA_GET_LAYOUT, IA_GET_VB, IA_GET_IB, GS_GET_CB,
    GS_GET_SHADER, IA_GET_TOPOLOGY, VS_GET_SRV, VS_GET_SAMPLERS, GET_PREDICATION, GS_GET_SRV, GS_GET_SAMPLERS, OM_GET_RT, OM_GET_RT_UAV,
    OM_GET_BLEND, OM_GET_DEPTH, SO_GET, RS_GET_STATE, RS_GET_VIEWPORTS, RS_GET_SCISSORS, CLEAR_STATE = 110, FLUSH = 111
};

typedef DWORD(WINAPI *MAKE)(void *device, const void *desc, void **out);
typedef DWORD(WINAPI *MAKE_DATA)(void *device, const void *desc, const void *data, void **out);
typedef DWORD(WINAPI *MAKE_VIEW)(void *device, void *resource, const void *desc, void **out);
typedef void(WINAPI *TAKE)(void *object, void **out);
typedef void(WINAPI *DESC)(void *object, void *out);

typedef struct {
    const void *memory;
    DWORD pitch, slice;
} INITIAL;

typedef struct {
    void *data;
    DWORD row, depth;
} MAPPED;

enum { USAGE_DEFAULT, USAGE_IMMUTABLE, USAGE_DYNAMIC, USAGE_STAGING };
enum { BIND_VB = 1, BIND_IB = 2, BIND_CB = 4, BIND_SRV = 8, BIND_SO = 0x10, BIND_RTV = 0x20, BIND_DSV = 0x40, BIND_UAV = 0x80 };
enum { CPU_WRITE = 0x10000, CPU_READ = 0x20000 };
enum { MISC_MIPS = 1, MISC_SHARED = 2, MISC_CUBE = 4 };

static void *device, *context;

/* 装置を作る。作れなければ終わる。 */
static void open_device(void) {
    static const DWORD levels[] = {0xB100, 0xB000, 0xA100, 0xA000};
    void *factory = NULL, *adapter = NULL;
    DWORD i, level = 0, answer;
    CreateDXGIFactory1(&IID_DXGI_FACTORY1, &factory);
    for (i = 0; SLOT(ENUM, factory, ENUM_ADAPTERS)(factory, i, &adapter) == 0; i++) {
        static DWORD desc[80];
        SLOT(GET, adapter, ADAPTER_GET_DESC)(adapter, desc);
        if (desc[64] == 0x1414) {
            break;
        }
        SLOT(COUNT, adapter, RELEASE)(adapter);
        adapter = NULL;
    }
    answer = D3D11CreateDevice(adapter, 0, NULL, 1, levels, 4, 7, &device, &level, &context);
    line("device", answer);
    if (answer != 0) {
        ExitProcess(1);
    }
    SLOT(COUNT, adapter, RELEASE)(adapter);
    SLOT(COUNT, factory, RELEASE)(factory);
}

static inline void put_words(const DWORD *words, DWORD many) {
    DWORD i;
    put(" [");
    for (i = 0; i < many; i++) {
        if (i != 0) {
            put(" ");
        }
        put_hex(words[i]);
    }
    put("]");
}

static inline void fill(void *into, DWORD size, unsigned char byte) {
    DWORD i;
    for (i = 0; i < size; i++) {
        ((unsigned char *)into)[i] = byte;
    }
}

static inline void done(void) {
    put("\r\n");
}

#endif
