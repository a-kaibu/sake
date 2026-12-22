/*
 * 仮想の Xbox 360 コントローラ (ViGEmBus) を差して動かす書き方 (guest/padx.c・guest/padd.c)。
 * ViGEmClient.dll は実行ファイルの隣に置く。
 */
typedef struct {
    unsigned short buttons;
    BYTE left_trigger;
    BYTE right_trigger;
    short lx;
    short ly;
    short rx;
    short ry;
} REPORT;

typedef void *(__cdecl *VG_ALLOC)(void);
typedef DWORD(__cdecl *VG_ONE)(void *client);
typedef DWORD(__cdecl *VG_TWO)(void *client, void *target);
typedef DWORD(__cdecl *VG_UPDATE)(void *client, void *target, REPORT report);
typedef DWORD(__cdecl *VG_USER)(void *client, void *target, DWORD *user);

static HANDLE bus_dll;
static void *bus;

static BOOL bus_open(void) {
    DWORD got;
    bus_dll = LoadLibraryA("ViGEmClient.dll");
    line("vigem.dll", bus_dll != NULL);
    if (bus_dll == NULL) {
        return 0;
    }
    bus = ((VG_ALLOC)GetProcAddress(bus_dll, "vigem_alloc"))();
    got = ((VG_ONE)GetProcAddress(bus_dll, "vigem_connect"))(bus);
    line("vigem.connect", got);
    return got == 0x20000000u;
}

static void *pad_plug(void) {
    void *target = ((VG_ALLOC)GetProcAddress(bus_dll, "vigem_target_x360_alloc"))();
    line("vigem.add", ((VG_TWO)GetProcAddress(bus_dll, "vigem_target_add"))(bus, target));
    return target;
}

static void pad_unplug(void *target) {
    line("vigem.remove", ((VG_TWO)GetProcAddress(bus_dll, "vigem_target_remove"))(bus, target));
}

static DWORD pad_send(void *target, unsigned short buttons, BYTE lt, BYTE rt, short lx, short ly, short rx, short ry) {
    REPORT report;
    report.buttons = buttons;
    report.left_trigger = lt;
    report.right_trigger = rt;
    report.lx = lx;
    report.ly = ly;
    report.rx = rx;
    report.ry = ry;
    return ((VG_UPDATE)GetProcAddress(bus_dll, "vigem_target_x360_update"))(bus, target, report);
}

static void hex_bytes(const char *name, const BYTE *bytes, DWORD count) {
    static const char digits[] = "0123456789abcdef";
    char text[3];
    DWORD i;
    text[2] = 0;
    put(name);
    put("=");
    for (i = 0; i < count; i++) {
        text[0] = digits[bytes[i] >> 4];
        text[1] = digits[bytes[i] & 15];
        put(text);
        if ((i & 3) == 3) {
            put(" ");
        }
    }
    put("\r\n");
}
