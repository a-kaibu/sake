// A window an agent operates: type into the field, press the button, read the label. The action
// prints what it was sent so that the test sees it ran. Declares what it uses; needs no SDK header.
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
- (NSString *)uppercaseString;
@end
@interface NSView : NSObject
- (instancetype)initWithFrame:(NSRect)frame;
- (void)addSubview:(NSView *)view;
@end
@interface NSControl : NSView
- (NSString *)stringValue;
- (void)setStringValue:(NSString *)value;
@end
@interface NSTextField : NSControl
+ (instancetype)labelWithString:(NSString *)text;
@end
@interface NSButton : NSControl
+ (instancetype)buttonWithTitle:(NSString *)title target:(id)target action:(SEL)action;
@end
@interface NSWindow : NSObject
- (instancetype)initWithContentRect:(NSRect)rect styleMask:(NSUInteger)style backing:(NSUInteger)backing defer:(BOOL)defer;
- (NSView *)contentView;
- (void)setTitle:(NSString *)title;
- (void)makeKeyAndOrderFront:(id)sender;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
- (void)setDelegate:(id)delegate;
- (void)run;
- (void)terminate:(id)sender;
@end
extern NSApplication *NSApp;

int printf(const char *, ...);
int fflush(void *);

@interface Panel : NSWindow {
    int made;
}
- (int)made;
@end

@implementation Panel
- (instancetype)initWithContentRect:(NSRect)rect styleMask:(NSUInteger)style backing:(NSUInteger)backing defer:(BOOL)defer {
    made = 7;
    self = [super initWithContentRect:rect styleMask:style backing:backing defer:defer];
    ++made;
    return self;
}
- (int)made {
    return made;
}
@end

@interface App : NSObject {
    NSTextField *input;
    NSTextField *output;
}
@end

@implementation App
- (void)applicationDidFinishLaunching:(id)note {
    Panel *window = [[Panel alloc] initWithContentRect:(NSRect){0, 0, 320, 120} styleMask:3 backing:2 defer:0];
    [window setTitle:@"Upper"];
    input = [[NSTextField alloc] initWithFrame:(NSRect){20, 70, 280, 24}];
    output = [NSTextField labelWithString:@""];
    NSView *content = [window contentView];
    [content addSubview:input];
    [content addSubview:[NSButton buttonWithTitle:@"Convert" target:self action:@selector(convert:)]];
    [content addSubview:[NSButton buttonWithTitle:@"Quit" target:self action:@selector(quit:)]];
    [content addSubview:output];
    [window makeKeyAndOrderFront:0];
    printf("window made %d\n", [window made]);
}
- (void)convert:(id)sender {
    [output setStringValue:[[input stringValue] uppercaseString]];
    printf("converted [%s]\n", [[output stringValue] UTF8String]);
    fflush(0);
}
- (void)quit:(id)sender {
    [NSApp terminate:sender];
}
@end

int main(void) {
    NSApplication *app = [NSApplication sharedApplication];
    [app setDelegate:[[App alloc] init]];
    [app run];
    return 0;
}
