/* DirectInput 8 のゲストが使う宣言。SDK のヘッダには依存しない。 */
#ifndef SAKE_GUEST_DINPUT_H
#define SAKE_GUEST_DINPUT_H

#include "user.h"
#include "ddraw.h"

typedef struct {
    const GUID *guid;
    DWORD offset;
    DWORD type;
    DWORD flags;
} OBJECTFORMAT;

typedef struct {
    DWORD size;
    DWORD object_size;
    DWORD flags;
    DWORD data_size;
    DWORD count;
    OBJECTFORMAT *objects;
} DATAFORMAT;

static const GUID IID_DI8A = {0xbf798030, 0x483a, 0x4da2, {0xaa, 0x99, 0x5d, 0x64, 0xed, 0x36, 0x97, 0x00}};
static const GUID IID_DI8W = {0xbf798031, 0x483a, 0x4da2, {0xaa, 0x99, 0x5d, 0x64, 0xed, 0x36, 0x97, 0x00}};
static const GUID IID_DEV8A = {0x54d41080, 0xdc15, 0x4833, {0xa4, 0x1b, 0x74, 0x8f, 0x73, 0xa3, 0x81, 0x79}};
static const GUID IID_DEV8W = {0x54d41081, 0xdc15, 0x4833, {0xa4, 0x1b, 0x74, 0x8f, 0x73, 0xa3, 0x81, 0x79}};
static const GUID KEYBOARD = {0x6f1d2b61, 0xd5a0, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID KEY = {0x55728220, 0xd33c, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};

IMPORT HRESULT WINAPI DirectInput8Create(HINSTANCE instance, DWORD version, const GUID *iid, void **out, void *outer);
IMPORT HRESULT WINAPI DirectInputCreateEx(HINSTANCE instance, DWORD version, const GUID *iid, void **out, void *outer);

typedef HRESULT(WINAPI *QIFN)(void *self, const GUID *iid, void **out);
typedef DWORD(WINAPI *REFFN)(void *self);
typedef HRESULT(WINAPI *CREATEDEVICE)(void *self, const GUID *guid, void **out, void *outer);
typedef BOOL(CALLBACK *ENUMPROC)(const void *instance, void *context);
typedef HRESULT(WINAPI *ENUMDEVICES)(void *self, DWORD type, ENUMPROC proc, void *context, DWORD flags);
typedef HRESULT(WINAPI *PLAIN)(void *self);
typedef HRESULT(WINAPI *GETSTATE)(void *self, DWORD size, void *data);
typedef HRESULT(WINAPI *SETFORMAT)(void *self, const DATAFORMAT *format);
typedef HRESULT(WINAPI *SETCOOP)(void *self, HWND hwnd, DWORD flags);

#define SLOT(object, index, type) ((type)(*(void ***)(object))[index])
#define MARK 1234u
#define DIRECTINPUT_VERSION 0x0800u

#endif
