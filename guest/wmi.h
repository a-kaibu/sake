/* WMI のゲストが使う宣言。SDK のヘッダには依存しない。方法は仮想関数の表の番号 (SDK の WbemCli.h の宣言の順) で呼ぶ。
 * 番号の並びは crates/sake/src/win/ole32/wmi/vtables.rs と同じ (sake-lint の com-vtables が確かめる)。 */
#ifndef SAKE_GUEST_WMI_H
#define SAKE_GUEST_WMI_H

#include "out.h"

typedef struct { DWORD a; unsigned short b, c; unsigned char d[8]; } GUID;

/* BSTR。前の 4 バイトがバイトの長さ。 */
typedef unsigned short *BSTR;

typedef struct {
    unsigned short type, reserved[3];
    union { DWORD word; BSTR text; } value;
    DWORD more;
} VARIANT;

/* オブジェクト `object` の `slot` 番目の方法を型 `type` で。 */
#define SLOT(type, object, slot) ((type)(*(void ***)(object))[slot])

typedef DWORD(WINAPI *QUERY)(void *object, const GUID *iid, void **out);
typedef DWORD(WINAPI *COUNT)(void *object);
typedef DWORD(WINAPI *CONNECT)(void *object, BSTR path, BSTR user, BSTR password, BSTR locale, LONG flags, BSTR authority, void *context, void **out);
typedef DWORD(WINAPI *INSTANCES)(void *object, BSTR name, LONG flags, void *context, void **out);
typedef DWORD(WINAPI *NEXT)(void *object, LONG timeout, DWORD many, void **out, DWORD *returned);
typedef DWORD(WINAPI *GET)(void *object, const unsigned short *name, LONG flags, VARIANT *value, LONG *type, LONG *flavor);

IMPORT DWORD WINAPI CoInitialize(void *reserved);
IMPORT void WINAPI CoUninitialize(void);
IMPORT DWORD WINAPI CoCreateInstance(const GUID *clsid, void *outer, DWORD context, const GUID *iid, void **out);
IMPORT DWORD WINAPI CoSetProxyBlanket(void *proxy, DWORD authentication, DWORD authorization, void *principal, DWORD level, DWORD impersonation, void *identity, DWORD capabilities);
IMPORT BSTR WINAPI SysAllocString(const unsigned short *text);
IMPORT void WINAPI SysFreeString(BSTR text);
IMPORT DWORD WINAPI VariantClear(VARIANT *value);

/* どのインターフェイスでも同じ最初の番号。 */
enum { QUERY_INTERFACE, ADD_REF, RELEASE };

enum {
    LOCATOR_QUERY_INTERFACE,
    LOCATOR_ADD_REF,
    LOCATOR_RELEASE,
    LOCATOR_CONNECT_SERVER,
}; /* IWbemLocator */

enum {
    SERVICES_QUERY_INTERFACE,
    SERVICES_ADD_REF,
    SERVICES_RELEASE,
    SERVICES_OPEN_NAMESPACE,
    SERVICES_CANCEL_ASYNC_CALL,
    SERVICES_QUERY_OBJECT_SINK,
    SERVICES_GET_OBJECT,
    SERVICES_GET_OBJECT_ASYNC,
    SERVICES_PUT_CLASS,
    SERVICES_PUT_CLASS_ASYNC,
    SERVICES_DELETE_CLASS,
    SERVICES_DELETE_CLASS_ASYNC,
    SERVICES_CREATE_CLASS_ENUM,
    SERVICES_CREATE_CLASS_ENUM_ASYNC,
    SERVICES_PUT_INSTANCE,
    SERVICES_PUT_INSTANCE_ASYNC,
    SERVICES_DELETE_INSTANCE,
    SERVICES_DELETE_INSTANCE_ASYNC,
    SERVICES_CREATE_INSTANCE_ENUM,
    SERVICES_CREATE_INSTANCE_ENUM_ASYNC,
    SERVICES_EXEC_QUERY,
    SERVICES_EXEC_QUERY_ASYNC,
    SERVICES_EXEC_NOTIFICATION_QUERY,
    SERVICES_EXEC_NOTIFICATION_QUERY_ASYNC,
    SERVICES_EXEC_METHOD,
    SERVICES_EXEC_METHOD_ASYNC,
}; /* IWbemServices */

enum {
    ROWS_QUERY_INTERFACE,
    ROWS_ADD_REF,
    ROWS_RELEASE,
    ROWS_RESET,
    ROWS_NEXT,
    ROWS_NEXT_ASYNC,
    ROWS_CLONE,
    ROWS_SKIP,
}; /* IEnumWbemClassObject */

enum {
    ROW_QUERY_INTERFACE,
    ROW_ADD_REF,
    ROW_RELEASE,
    ROW_GET_QUALIFIER_SET,
    ROW_GET,
    ROW_PUT,
    ROW_DELETE,
    ROW_GET_NAMES,
    ROW_BEGIN_ENUMERATION,
    ROW_NEXT,
    ROW_END_ENUMERATION,
    ROW_GET_PROPERTY_QUALIFIER_SET,
    ROW_CLONE,
    ROW_GET_OBJECT_TEXT,
    ROW_SPAWN_DERIVED_CLASS,
    ROW_SPAWN_INSTANCE,
    ROW_COMPARE_TO,
    ROW_GET_PROPERTY_ORIGIN,
    ROW_INHERITS_FROM,
    ROW_GET_METHOD,
    ROW_PUT_METHOD,
    ROW_DELETE_METHOD,
    ROW_BEGIN_METHOD_ENUMERATION,
    ROW_NEXT_METHOD,
    ROW_END_METHOD_ENUMERATION,
    ROW_GET_METHOD_QUALIFIER_SET,
    ROW_GET_METHOD_ORIGIN,
}; /* IWbemClassObject */

#define U(text) ((const unsigned short *)L##text)

static const GUID LOCATOR = {0x4590f811u, 0x1d3a, 0x11d0, {0x89, 0x1f, 0x00, 0xaa, 0x00, 0x4b, 0x2e, 0x24}};
static const GUID IID_LOCATOR = {0xdc12a687u, 0x737f, 0x11cf, {0x88, 0x4d, 0x00, 0xaa, 0x00, 0x4b, 0x2e, 0x24}};

static DWORD release(void *object) {
    return SLOT(COUNT, object, RELEASE)(object);
}

/* 名前の空間 `path` へつなぐ。 */
static DWORD connect(void *locator, const unsigned short *path, void **services) {
    BSTR text = SysAllocString(path);
    DWORD result;
    SetLastError(1234u);
    result = SLOT(CONNECT, locator, LOCATOR_CONNECT_SERVER)(locator, text, NULL, NULL, NULL, 0, NULL, NULL, services);
    return result;
}

/* クラス `name` の全てのインスタンスの列挙。 */
static DWORD instances(void *services, const unsigned short *name, LONG flags, void **rows) {
    BSTR text = SysAllocString(name);
    DWORD result;
    SetLastError(1234u);
    result = SLOT(INSTANCES, services, SERVICES_CREATE_INSTANCE_ENUM)(services, text, flags, NULL, rows);
    return result;
}

static DWORD blanket(void *services) {
    SetLastError(1234u);
    return CoSetProxyBlanket(services, 10, 0, NULL, 3, 3, NULL, 0);
}

static DWORD next(void *rows, void **row, DWORD *many) {
    SetLastError(1234u);
    return SLOT(NEXT, rows, ROWS_NEXT)(rows, -1, 1, row, many);
}

#endif
