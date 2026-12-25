/*
 * CoCreateInstance で WIC の工場を作って絵を扱った後と、放して CoUninitialize した後に読み込まれている DLL。行の読み方は guest/wicmods.h。
 *
 * factory と factory2 は CLSID_WICImagingFactory1 と CLSID_WICImagingFactory2 の IUnknown を作るだけ。held は、工場を一つ余分に参照したままにして
 * CoUninitialize する。
 */
#include "wic.h"

static const GUID UNKNOWN = {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID FACTORY = {0xcacaf262, 0x9370, 0x4615, {0xa1, 0x3b, 0x9f, 0x55, 0x39, 0xda, 0x4c, 0x0a}};
static const GUID FACTORY2 = {0x317d06e8, 0x5f24, 0x433d, {0xbd, 0xf7, 0x79, 0xce, 0x68, 0xd8, 0xab, 0xc2}};

enum { MADE, MADE2, HELD, FIRST_ACT };
#define FACTORIES "factory", "factory2", "held"
/* ビットマップと絵への動作は、放した後が factory と同じなので書かない。 */
#define RELEASES(which) ((which) <= XMP)
#define ENDING "wicmods: end\r\n"

static HRESULT made_factory(DWORD which, void **object) {
    HRESULT hr;
    CoInitialize(NULL);
    hr = CoCreateInstance(which == MADE2 ? &FACTORY2 : &FACTORY, NULL, 1, which >= FIRST_ACT ? &IID_WICFACTORY : &UNKNOWN, object);
    if (which == HELD) {
        ADDREF(*object);
    }
    return hr;
}

static void finish(void) {
    CoUninitialize();
}

#include "wicmods.h"
