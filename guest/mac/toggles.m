// Which of editable and selectable the other one's setter moves, and what clicking a button does to
// its value. Declares what it uses; needs no SDK header.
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
+ (instancetype)stringWithFormat:(NSString *)format, ...;
- (const char *)UTF8String;
@end
@interface NSArray : NSObject
- (NSUInteger)count;
@end
@interface NSView : NSObject
- (instancetype)initWithFrame:(NSRect)frame;
- (void)addSubview:(NSView *)view;
- (NSArray *)subviews;
- (void)setAutoresizingMask:(NSUInteger)mask;
@end
@interface NSControl : NSView
- (NSString *)stringValue;
- (void)setStringValue:(NSString *)value;
- (void)setTarget:(id)target;
- (void)setAction:(SEL)action;
- (BOOL)isEnabled;
@end
@interface NSTextField : NSControl
+ (instancetype)labelWithString:(NSString *)string;
- (void)setBezeled:(BOOL)flag;
- (void)setDrawsBackground:(BOOL)flag;
- (void)setEditable:(BOOL)flag;
- (void)setSelectable:(BOOL)flag;
- (BOOL)isBezeled;
- (BOOL)isEditable;
- (BOOL)isSelectable;
@end
@interface NSButton : NSControl
+ (instancetype)buttonWithTitle:(NSString *)title target:(id)target action:(SEL)action;
- (NSString *)title;
- (void)setTitle:(NSString *)title;
- (void)setBezelStyle:(NSUInteger)style;
- (void)performClick:(id)sender;
@end
@interface NSWindow : NSObject
- (instancetype)initWithContentRect:(NSRect)rect styleMask:(NSUInteger)style backing:(NSUInteger)backing defer:(BOOL)defer;
- (NSView *)contentView;
- (NSString *)title;
- (void)setTitle:(NSString *)title;
- (void)center;
- (void)setIsVisible:(BOOL)flag;
- (BOOL)isVisible;
- (void)makeMainWindow;
- (BOOL)isMainWindow;
- (void)performClose:(id)sender;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
- (void)finishLaunching;
- (void)terminate:(id)sender;
@end
extern NSApplication *NSApp;

int printf(const char *, ...);
int fflush(void *);

// Which of editable and selectable the other one's setter moves, and what a button without an action does.
static void flags(const char *step, NSTextField *field) {
    printf("%s: editable %d selectable %d bezeled %d\n", step, [field isEditable], [field isSelectable], [field isBezeled]);
}

@interface Probe : NSObject
- (void)clicked:(id)sender;
@end

@implementation Probe
- (void)clicked:(id)sender {
    printf("in the action value [%s]\n", [[(NSButton *)sender stringValue] UTF8String]);
}
@end

static void toggles(void) {
    NSTextField *field = [[NSTextField alloc] initWithFrame:(NSRect){0, 0, 200, 20}];
    [field setSelectable:0];
    flags("field selectable off", field);
    [field setEditable:1];
    flags("then editable on", field);
    [field setEditable:0];
    flags("then editable off", field);
    [field setSelectable:1];
    flags("then selectable on", field);
    [field setEditable:1];
    [field setSelectable:1];
    [field setEditable:0];
    flags("both on, editable off", field);
    NSTextField *label = [NSTextField labelWithString:@"text"];
    [label setEditable:1];
    flags("label editable on", label);
    [label setBezeled:1];
    flags("label bezeled on", label);
    NSButton *button = [[NSButton alloc] initWithFrame:(NSRect){0, 0, 90, 25}];
    [button performClick:0];
    printf("button without action value [%s]\n", [[button stringValue] UTF8String]);
    [button performClick:0];
    printf("clicked again value [%s]\n", [[button stringValue] UTF8String]);
    Probe *probe = [[Probe alloc] init];
    NSButton *wired = [[NSButton alloc] initWithFrame:(NSRect){0, 0, 90, 25}];
    [wired setBezelStyle:1];
    [wired setTarget:probe];
    [wired setAction:@selector(clicked:)];
    [wired performClick:0];
    printf("after the action value [%s]\n", [[wired stringValue] UTF8String]);
    [wired performClick:0];
    printf("after the second action value [%s]\n", [[wired stringValue] UTF8String]);
    NSButton *titled = [NSButton buttonWithTitle:@"made" target:probe action:@selector(clicked:)];
    [titled performClick:0];
    printf("titled button after the action value [%s]\n", [[titled stringValue] UTF8String]);
}

int main(void) {
    [NSApplication sharedApplication];
    toggles();
    return 0;
}
