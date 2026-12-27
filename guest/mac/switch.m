// NSSwitch: the state setState: keeps and clicking gives. The same steps as the start of the record
// appkit-switch. Declares what it uses; needs no SDK header.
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
@interface NSView : NSObject
- (instancetype)initWithFrame:(NSRect)frame;
@end
@interface NSControl : NSView
- (NSString *)stringValue;
- (void)setTarget:(id)target;
- (void)setAction:(SEL)action;
- (void)performClick:(id)sender;
@end
@interface NSSwitch : NSControl
- (NSInteger)state;
- (void)setState:(NSInteger)state;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
@end

int printf(const char *, ...);

static void show(const char *step, NSSwitch *made) {
    printf("%s: state %ld value [%s]\n", step, [made state], [[made stringValue] UTF8String]);
}

@interface Probe : NSObject
- (void)clicked:(id)sender;
@end
@implementation Probe
- (void)clicked:(id)sender {
    show(" in the action", sender);
}
@end

int main(void) {
    [NSApplication sharedApplication];
    Probe *probe = [[Probe alloc] init];
    NSSwitch *made = [[NSSwitch alloc] initWithFrame:(NSRect){50, 50, 38, 25}];
    show("made", made);
    [made setTarget:probe];
    [made setAction:@selector(clicked:)];
    static const NSInteger values[] = {1, 0, -1, 2, -2, 0};
    for (int at = 0; at < 6; at++) {
        printf("set %ld\n", values[at]);
        [made setState:values[at]];
        show(" after", made);
    }
    for (int at = 0; at < 3; at++) {
        [made performClick:0];
        show("clicked", made);
    }
    return 0;
}
