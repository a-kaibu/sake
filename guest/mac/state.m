// The state of a button: what setState: keeps and what clicking turns it into, for the button made
// by initWithFrame: and for the switch and on/off types, with and without a mixed state. Declares
// what it uses; needs no SDK header.
typedef struct {
    double x, y, width, height;
} NSRect;
typedef long NSInteger;
typedef unsigned long NSUInteger;
typedef signed char BOOL;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
@end
@interface NSString : NSObject
- (const char *)UTF8String;
@end
@interface NSButton : NSObject
- (instancetype)initWithFrame:(NSRect)frame;
+ (instancetype)buttonWithTitle:(NSString *)title target:(id)target action:(SEL)action;
- (NSString *)title;
- (NSString *)stringValue;
- (NSInteger)state;
- (void)setState:(NSInteger)state;
- (BOOL)allowsMixedState;
- (void)setAllowsMixedState:(BOOL)flag;
- (void)setButtonType:(NSUInteger)type;
- (void)setTarget:(id)target;
- (void)setAction:(SEL)action;
- (void)performClick:(id)sender;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
@end

int printf(const char *, ...);

static void show(const char *step, NSButton *button) {
    printf("  %s: state %ld value [%s] mixed %d\n", step, [button state], [[button stringValue] UTF8String], [button allowsMixedState]);
}

@interface Probe : NSObject
- (void)clicked:(id)sender;
@end
@implementation Probe
- (void)clicked:(id)sender {
    show("in the action", sender);
}
@end

static void sets(NSButton *button) {
    static const NSInteger values[] = {1, 0, -1, 2, -2, 0, -1};
    for (int at = 0; at < 7; at++) {
        printf("  set %ld", values[at]);
        [button setState:values[at]];
        show("", button);
    }
}

static void clicks(NSButton *button) {
    for (int at = 0; at < 4; at++) {
        [button performClick:0];
        show("clicked", button);
    }
}

int main(void) {
    [NSApplication sharedApplication];
    Probe *probe = [[Probe alloc] init];
    // 100 keeps the type initWithFrame: gives.
    static const NSUInteger types[] = {100, 0, 1, 2, 3, 4, 5, 6, 7};
    for (int type = 0; type < 9; type++) {
        for (int mixed = 0; mixed < 2; mixed++) {
            printf("type %lu mixed %d\n", types[type], mixed);
            NSButton *button = [[NSButton alloc] initWithFrame:(NSRect){0, 0, 105, 20}];
            if (mixed) {
                [button setAllowsMixedState:1];
            }
            if (types[type] != 100) {
                [button setButtonType:types[type]];
            }
            show("made", button);
            sets(button);
            [button setTarget:probe];
            [button setAction:@selector(clicked:)];
            [button setState:0];
            clicks(button);
            [button setState:1];
            [button setAllowsMixedState:0];
            show("mixed off while on", button);
            [button setAllowsMixedState:1];
            [button setState:-1];
            [button setAllowsMixedState:0];
            show("mixed off while mixed", button);
        }
    }
    printf("titled\n");
    NSButton *titled = [NSButton buttonWithTitle:@"made" target:probe action:@selector(clicked:)];
    show("made", titled);
    sets(titled);
    [titled setState:0];
    clicks(titled);
    printf("type changed after state\n");
    NSButton *button = [[NSButton alloc] initWithFrame:(NSRect){0, 0, 105, 20}];
    [button setState:1];
    [button setButtonType:3];
    show("switch", button);
    [button setButtonType:0];
    show("momentary light", button);
    return 0;
}
