/*
 * DirectInput 8 のキーボードとマウスの EnumDevices・GetDeviceInfo・EnumObjects・GetObjectInfo の測定。
 * 答えと、書かれた欄を出す。
 */
#include "out.h"
#include "dinput.h"

typedef struct {
    DWORD size;
    GUID instance, product;
    DWORD type;
    char instance_name[260], product_name[260];
    GUID driver;
    WORD usage_page, usage;
} INSTANCEA;

typedef struct {
    DWORD size;
    GUID instance, product;
    DWORD type;
    WORD instance_name[260], product_name[260];
    GUID driver;
    WORD usage_page, usage;
} INSTANCEW;

typedef struct {
    DWORD size;
    GUID type_guid;
    DWORD offset, type, flags;
    char name[260];
    DWORD force, resolution;
    WORD collection, designator, usage_page, usage;
    DWORD dimension;
    WORD exponent, report;
} OBJECTA;

typedef struct {
    DWORD size;
    GUID type_guid;
    DWORD offset, type, flags;
    WORD name[260];
    DWORD force, resolution;
    WORD collection, designator, usage_page, usage;
    DWORD dimension;
    WORD exponent, report;
} OBJECTW;

typedef HRESULT(WINAPI *ENUMOBJECTS)(void *self, ENUMPROC proc, void *context, DWORD flags);
typedef HRESULT(WINAPI *OBJECTINFO)(void *self, void *info, DWORD object, DWORD how);
typedef HRESULT(WINAPI *DEVICEINFO)(void *self, void *info);

#define ENUM_OF(d, p, f) SLOT(d, 4, ENUMOBJECTS)(d, p, NULL, f)
#define OBJECT_OF(d, i, o, h) SLOT(d, 14, OBJECTINFO)(d, i, o, h)
#define DEVICE_OF(d, i) SLOT(d, 15, DEVICEINFO)(d, i)
#define ENUM_DEVICES(i, k, p, f) SLOT(i, 4, ENUMDEVICES)(i, k, p, NULL, f)

static const GUID SYSMOUSE = {0x6f1d2b60, 0xd5a0, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void guid(const char *name, const GUID *value) {
    const DWORD *words = (const DWORD *)value;
    int i;
    put(" ");
    put(name);
    put("=");
    for (i = 0; i < 4; i++) {
        put_hex(words[i]);
        put(i < 3 ? "," : "");
    }
}

static void text(const char *name, const char *value) {
    put(" ");
    put(name);
    put("=[");
    put(value);
    put("]");
}

static void wide(const char *name, const WORD *value) {
    static char narrow[260];
    int i;
    for (i = 0; i < 259 && value[i] != 0; i++) {
        narrow[i] = (char)(value[i] < 0x80 ? value[i] : '?');
    }
    narrow[i] = 0;
    text(name, narrow);
}

static BOOL wants_wide;
static DWORD seen, limit;

static BOOL CALLBACK instance(const void *data, void *context) {
    const INSTANCEA *a = data;
    const INSTANCEW *w = data;
    (void)context;
    seen++;
    put("device");
    field("size", a->size);
    guid("instance", &a->instance);
    guid("product", &a->product);
    field("type", a->type);
    if (wants_wide) {
        wide("name", w->instance_name);
        wide("product_name", w->product_name);
        guid("driver", &w->driver);
        field("page", w->usage_page);
        field("usage", w->usage);
    } else {
        text("name", a->instance_name);
        text("product_name", a->product_name);
        guid("driver", &a->driver);
        field("page", a->usage_page);
        field("usage", a->usage);
    }
    put("\r\n");
    return seen != limit;
}

static BOOL CALLBACK object(const void *data, void *context) {
    const OBJECTA *a = data;
    const OBJECTW *w = data;
    (void)context;
    seen++;
    put("object");
    field("size", a->size);
    guid("guid", &a->type_guid);
    field("offset", a->offset);
    field("type", a->type);
    field("flags", a->flags);
    if (wants_wide) {
        wide("name", w->name);
        field("force", w->force);
        field("collection", w->collection);
        field("page", w->usage_page);
        field("usage", w->usage);
        field("dimension", w->dimension);
        field("report", w->report);
    } else {
        text("name", a->name);
        field("force", a->force);
        field("collection", a->collection);
        field("page", a->usage_page);
        field("usage", a->usage);
        field("dimension", a->dimension);
        field("report", a->report);
    }
    put("\r\n");
    return seen != limit;
}

static void enumerate(const char *name, void *device, DWORD flags, DWORD stop) {
    seen = 0;
    limit = stop;
    put(name);
    put("\r\n");
    line("result", (DWORD)ENUM_OF(device, object, flags));
    line("count", seen);
}

static void info(const char *name, void *device, DWORD size, DWORD object_id, DWORD how) {
    static OBJECTW w;
    DWORD i;
    BYTE *bytes = (BYTE *)&w;
    for (i = 0; i < sizeof w; i++) {
        bytes[i] = 0xAA;
    }
    w.size = size;
    put(name);
    put("\r\n");
    line("result", (DWORD)OBJECT_OF(device, &w, object_id, how));
    seen = 0;
    limit = 0;
    if (w.offset != 0xAAAAAAAAu) {
        object(&w, NULL);
    }
}

static void device_info(const char *name, void *device, DWORD size) {
    static INSTANCEW w;
    DWORD i;
    BYTE *bytes = (BYTE *)&w;
    for (i = 0; i < sizeof w; i++) {
        bytes[i] = 0xAA;
    }
    w.size = size;
    put(name);
    put("\r\n");
    line("result", (DWORD)DEVICE_OF(device, &w));
    if (w.type != 0xAAAAAAAAu) {
        instance(&w, NULL);
        line("end", size < sizeof w ? bytes[size] : 0);
    }
}

IMPORT HRESULT WINAPI DirectInputCreateA(HINSTANCE instance, DWORD version, void **out, void *outer);

static void enum_case(const char *name, void *input, DWORD kind, DWORD flags) {
    HRESULT hr;
    DWORD error;
    seen = 0;
    limit = 0;
    put(name);
    put("\r\n");
    SetLastError(MARK);
    hr = ENUM_DEVICES(input, kind, instance, flags);
    error = GetLastError();
    line("result", (DWORD)hr);
    line("last_error", error);
}

/* dinput.dll (版 0x500) の装置。 */
static void classic(HINSTANCE module) {
    void *input = NULL, *mouse = NULL, *keys = NULL;
    line("classic", (DWORD)DirectInputCreateA(module, 0x500u, &input, NULL));
    enum_case("c_enum_all", input, 0, 0);
    enum_case("c_enum_attached", input, 0, 1);
    enum_case("c_enum_mouse", input, 2, 1);
    enum_case("c_enum_keyboard", input, 3, 1);
    enum_case("c_enum_game", input, 4, 1);
    enum_case("c_enum_bad", input, 5, 1);
    enum_case("c_alias_all", input, 0, 0x10001);
    line("c_mouse", (DWORD)SLOT(input, 3, CREATEDEVICE)(input, &SYSMOUSE, &mouse, NULL));
    line("c_keys", (DWORD)SLOT(input, 3, CREATEDEVICE)(input, &KEYBOARD, &keys, NULL));
    device_info("c_mouse_info", mouse, 0x244);
    device_info("c_keys_info", keys, 0x244);
    device_info("c_mouse_info_dx3", mouse, 0x230);
    enumerate("c_mouse_all", mouse, 0, 0);
    enumerate("c_keys_all", keys, 0, 0);
    info("c_by_id_x", mouse, 0x13C, 0x001, 2);
    info("c_by_id_button", mouse, 0x13C, 0x304, 2);
    info("c_offset", mouse, 0x13C, 4, 1);
}

static OBJECTFORMAT key_objects[256];
static DATAFORMAT c_keys;

static void key_format(void) {
    DWORD i;
    for (i = 0; i < 256; i++) {
        key_objects[i].guid = &KEY;
        key_objects[i].offset = i;
        key_objects[i].type = 0x8000000Cu | (i << 8);
        key_objects[i].flags = 0;
    }
    c_keys.size = sizeof c_keys;
    c_keys.object_size = sizeof key_objects[0];
    c_keys.flags = 2;
    c_keys.data_size = 256;
    c_keys.count = 256;
    c_keys.objects = key_objects;
}

static OBJECTFORMAT mouse_objects[7];
static DATAFORMAT c_mouse;
static const GUID AXES[3] = {
    {0xa36d02e0, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}},
    {0xa36d02e1, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}},
    {0xa36d02e2, 0xc9f3, 0x11cf, {0xbf, 0xc7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}},
};

/* 軸を Z・X・Y の順の欄に置くマウスの形式。 */
static void formats(void) {
    DWORD i;
    for (i = 0; i < 7; i++) {
        mouse_objects[i].guid = i < 3 ? &AXES[i] : NULL;
        mouse_objects[i].offset = i < 3 ? ((i + 1) % 3) * 4 : 12 + (i - 3);
        mouse_objects[i].type = i < 3 ? (i == 2 ? 0x80FFFF03u : 0x00FFFF03u) : (i < 5 ? 0x00FFFF0Cu : 0x80FFFF0Cu);
        mouse_objects[i].flags = 0;
    }
    c_mouse.size = sizeof c_mouse;
    c_mouse.object_size = sizeof mouse_objects[0];
    c_mouse.flags = 2;
    c_mouse.data_size = 16;
    c_mouse.count = 7;
    c_mouse.objects = mouse_objects;
}

void entry(void) {
    DWORD alias;
    void *input = NULL, *inputw = NULL, *mouse = NULL, *keys = NULL, *mousew = NULL, *keysw = NULL;
    HINSTANCE module = GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    formats();
    line("input", (DWORD)DirectInput8Create(module, 0x800u, &IID_DI8A, &input, NULL));
    line("input_w", (DWORD)DirectInput8Create(module, 0x800u, &IID_DI8W, &inputw, NULL));
    put("enum_all\r\n");
    line("result", (DWORD)ENUM_DEVICES(input, 0, instance, 0));
    put("enum_attached\r\n");
    line("result", (DWORD)ENUM_DEVICES(input, 0, instance, 1));
    put("enum_mouse\r\n");
    line("result", (DWORD)ENUM_DEVICES(input, 2, instance, 1));
    put("enum_keyboard\r\n");
    line("result", (DWORD)ENUM_DEVICES(input, 3, instance, 1));
    put("enum_class_pointer\r\n");
    line("result", (DWORD)ENUM_DEVICES(input, 0x12, instance, 1));
    put("enum_class_keyboard\r\n");
    line("result", (DWORD)ENUM_DEVICES(input, 0x13, instance, 1));
    put("enum_class_device\r\n");
    line("result", (DWORD)ENUM_DEVICES(input, 0x11, instance, 1));
    seen = 0;
    limit = 1;
    put("enum_stop\r\n");
    line("result", (DWORD)ENUM_DEVICES(input, 0, instance, 0));
    line("count", seen);
    limit = 0;
    wants_wide = TRUE;
    put("enum_w\r\n");
    line("result", (DWORD)ENUM_DEVICES(inputw, 0, instance, 0));
    wants_wide = FALSE;
    line("mouse", (DWORD)SLOT(input, 3, CREATEDEVICE)(input, &SYSMOUSE, &mouse, NULL));
    line("keys", (DWORD)SLOT(input, 3, CREATEDEVICE)(input, &KEYBOARD, &keys, NULL));
    line("mouse_w", (DWORD)SLOT(inputw, 3, CREATEDEVICE)(inputw, &SYSMOUSE, &mousew, NULL));
    line("keys_w", (DWORD)SLOT(inputw, 3, CREATEDEVICE)(inputw, &KEYBOARD, &keysw, NULL));

    device_info("mouse_info", mouse, 0x244);
    device_info("keys_info", keys, 0x244);
    device_info("mouse_info_dx3", mouse, 0x230);
    device_info("mouse_info_wide_size", mouse, 0x44c);
    device_info("mouse_info_small", mouse, 0x22c);
    device_info("mouse_info_large", mouse, 0x248);
    line("mouse_info_null", (DWORD)DEVICE_OF(mouse, NULL));
    wants_wide = TRUE;
    device_info("mouse_info_w", mousew, 0x44c);
    device_info("keys_info_w", keysw, 0x44c);
    device_info("keys_info_w_dx3", keysw, 0x438);
    device_info("keys_info_w_narrow_size", keysw, 0x244);
    wants_wide = FALSE;

    enumerate("mouse_all", mouse, 0, 0);
    enumerate("mouse_axes", mouse, 3, 0);
    enumerate("mouse_relative", mouse, 1, 0);
    enumerate("mouse_absolute", mouse, 2, 0);
    enumerate("mouse_buttons", mouse, 0xC, 0);
    enumerate("mouse_toggle", mouse, 8, 0);
    enumerate("mouse_pov", mouse, 0x10, 0);
    enumerate("mouse_collection", mouse, 0x40, 0);
    enumerate("mouse_stop", mouse, 0, 2);
    enumerate("keys_all", keys, 0, 0);
    enumerate("keys_axes", keys, 3, 0);
    enumerate("keys_stop", keys, 0xC, 3);
    wants_wide = TRUE;
    enumerate("mouse_w_all", mousew, 0, 0);
    enumerate("keys_w_stop", keysw, 0, 3);
    wants_wide = FALSE;
    line("mouse_null_callback", (DWORD)ENUM_OF(mouse, NULL, 0));
    enumerate("mouse_bad_flags", mouse, 0x20, 0);

    info("unformatted_offset", mouse, 0x13C, 0, 1);
    info("by_id_x", mouse, 0x13C, 0x001, 2);
    info("by_id_button", mouse, 0x13C, 0x304, 2);
    info("by_id_absent", mouse, 0x13C, 0x901, 2);
    info("by_usage", mouse, 0x13C, 0x00010030, 3);
    info("by_device", mouse, 0x13C, 0, 0);
    info("bad_how", mouse, 0x13C, 0, 4);
    info("dx3_size", mouse, 0x124, 0x001, 2);
    info("wide_size", mouse, 0x240, 0x001, 2);
    info("small_size", mouse, 0x100, 0x001, 2);
    info("keys_by_id", keys, 0x13C, 0x0000100C, 2);
    wants_wide = TRUE;
    info("w_by_id", mousew, 0x240, 0x001, 2);
    wants_wide = FALSE;
    line("info_null", (DWORD)OBJECT_OF(mouse, NULL, 0x001, 2));

    line("format", (DWORD)SLOT(mouse, 11, SETFORMAT)(mouse, &c_mouse));
    enumerate("formatted_all", mouse, 0, 0);
    info("formatted_offset0", mouse, 0x13C, 0, 1);
    info("formatted_offset4", mouse, 0x13C, 4, 1);
    info("formatted_offset12", mouse, 0x13C, 12, 1);
    info("formatted_offset15", mouse, 0x13C, 15, 1);
    info("formatted_offset2", mouse, 0x13C, 2, 1);
    info("formatted_by_id", mouse, 0x13C, 0x001, 2);
    enum_case("enum_kind1", input, 1, 1);
    enum_case("enum_game", input, 4, 1);
    enum_case("enum_kind5", input, 5, 1);
    enum_case("enum_type_hid", input, 0x14, 1);
    enum_case("enum_force", input, 0, 0x101);
    enum_case("enum_aliases", input, 2, 0x10001);
    enum_case("enum_phantoms", input, 2, 0x20000);
    enum_case("enum_hidden", input, 2, 0x40000);
    enum_case("enum_bad_flag", input, 2, 2);
    line("enum_null_callback", (DWORD)ENUM_DEVICES(input, 0, NULL, 0));
    enumerate("mouse_nodata", mouse, 0x80, 0);
    enumerate("mouse_instance_mask", mouse, 0x00FFFF00u, 0);
    enumerate("mouse_instance_one", mouse, 0x00000104u, 0);
    enumerate("mouse_button_instance", mouse, 0x0000030Cu, 0);
    enumerate("mouse_force_actuator", mouse, 0x01000000u, 0);
    enumerate("mouse_alias", mouse, 0x04000000u, 0);
    enumerate("mouse_output", mouse, 0x10000000u, 0);
    enumerate("mouse_high", mouse, 0x80000000u, 0);
    enumerate("keys_instance_one", keys, 0x0000100Cu, 0);
    info("mouse_type_only", mouse, 0x13C, 0x004, 2);
    info("mouse_y_id", mouse, 0x13C, 0x101, 2);
    info("mouse_instance_only", mouse, 0x13C, 0x300, 2);
    info("keys_esc", keys, 0x13C, 0x104, 2);
    info("keys_enter_plain", keys, 0x13C, 0x1C04, 2);
    info("keys_offset_unformatted", keys, 0x13C, 1, 1);
    key_format();
    line("key_format", (DWORD)SLOT(keys, 11, SETFORMAT)(keys, &c_keys));
    info("keys_offset1", keys, 0x13C, 1, 1);
    info("keys_offset84", keys, 0x13C, 0x54, 1);
    info("w_dx3_size", mousew, 0x22C, 0x001, 2);
    wants_wide = TRUE;
    info("w_dx3_exact", mousew, 0x228, 0x001, 2);
    wants_wide = FALSE;
    {
        HRESULT hr;
        DWORD error;
        SetLastError(MARK);
        hr = ENUM_OF(mouse, object, 0);
        error = GetLastError();
        line("objects_result", (DWORD)hr);
        line("objects_last_error", error);
        SetLastError(MARK);
        hr = OBJECT_OF(mouse, NULL, 0x001, 2);
        error = GetLastError();
        line("info_last_error", error);
        SetLastError(MARK);
        hr = DEVICE_OF(mouse, NULL);
        error = GetLastError();
        line("device_last_error", error);
    }
    enumerate("keys_after_format", keys, 0xC, 2);
    enum_case("alias_all", input, 0, 0x10001);
    enum_case("alias_keyboard", input, 3, 0x10001);
    enum_case("alias_pointer_type", input, 0x12, 0x10001);
    enum_case("alias_detached", input, 0, 0x10000);
    for (alias = 0; alias < 4; alias++) {
        static GUID guid_of;
        void *d = NULL;
        guid_of = SYSMOUSE;
        guid_of.data1 = 0x6f1d2b80 + alias;
        line("alias_create", (DWORD)SLOT(input, 3, CREATEDEVICE)(input, &guid_of, &d, NULL));
        if (d != NULL) {
            device_info("alias_info", d, 0x244);
            enumerate("alias_objects", d, 0xC, 2);
        }
    }
    classic(module);
    line("done", 1);
    ExitProcess(42);
}
