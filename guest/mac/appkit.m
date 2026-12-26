// The first GUI program an implementation has to run: a window with a text field, a button and a
// label. Prints what AppKit answers around them and in which order it calls the delegate, then
// leaves through `terminate:`. Declares what it uses; needs no SDK header.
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
@interface NSArray : NSObject
- (NSUInteger)count;
- (id)objectAtIndex:(NSUInteger)index;
@end
@interface NSView : NSObject
- (instancetype)initWithFrame:(NSRect)frame;
- (void)addSubview:(NSView *)view;
- (NSArray *)subviews;
- (BOOL)isFlipped;
@end
@interface NSControl : NSView
- (NSString *)stringValue;
- (void)setStringValue:(NSString *)value;
- (BOOL)isEnabled;
@end
@interface NSTextField : NSControl
+ (instancetype)labelWithString:(NSString *)text;
+ (instancetype)textFieldWithString:(NSString *)text;
- (BOOL)isEditable;
- (BOOL)isSelectable;
- (BOOL)isBezeled;
@end
@interface NSButton : NSControl
+ (instancetype)buttonWithTitle:(NSString *)title target:(id)target action:(SEL)action;
- (NSString *)title;
- (void)performClick:(id)sender;
@end
@interface NSWindow : NSObject
- (instancetype)initWithContentRect:(NSRect)rect styleMask:(NSUInteger)style backing:(NSUInteger)backing defer:(BOOL)defer;
- (NSView *)contentView;
- (NSString *)title;
- (void)setTitle:(NSString *)title;
- (void)makeKeyAndOrderFront:(id)sender;
- (BOOL)isVisible;
- (void)close;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
- (BOOL)setActivationPolicy:(NSInteger)policy;
- (void)setDelegate:(id)delegate;
- (NSArray *)windows;
- (void)run;
- (void)terminate:(id)sender;
@end

int printf(const char *, ...);
int fflush(void *);

@interface App : NSObject {
    NSWindow *window;
    NSTextField *input;
    NSTextField *output;
}
@end

@implementation App
- (void)convert:(id)sender {
    printf("convert from button %d\n", [[(NSButton *)sender title] UTF8String][0]);
    [output setStringValue:[[input stringValue] uppercaseString]];
}
- (void)applicationWillFinishLaunching:(id)note {
    printf("will finish launching\n");
}
- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(id)sender {
    printf("asked whether to terminate after the last window\n");
    return 1;
}
- (void)applicationWillTerminate:(id)note {
    printf("will terminate\n");
}
- (void)applicationDidFinishLaunching:(id)note {
    printf("did finish launching\n");
    window = [[NSWindow alloc] initWithContentRect:(NSRect){0, 0, 320, 120} styleMask:3 backing:2 defer:0];
    printf("title [%s] visible %d\n", [[window title] UTF8String], [window isVisible]);
    [window setTitle:@"Upper"];
    input = [[NSTextField alloc] initWithFrame:(NSRect){20, 70, 280, 24}];
    printf("field [%s] editable %d selectable %d bezeled %d\n", [[input stringValue] UTF8String], [input isEditable], [input isSelectable], [input isBezeled]);
    output = [NSTextField labelWithString:@""];
    printf("label editable %d selectable %d bezeled %d\n", [output isEditable], [output isSelectable], [output isBezeled]);
    NSButton *button = [NSButton buttonWithTitle:@"Convert" target:self action:@selector(convert:)];
    printf("button [%s] value [%s] enabled %d\n", [[button title] UTF8String], [[button stringValue] UTF8String], [button isEnabled]);
    NSView *content = [window contentView];
    printf("content subviews %lu flipped %d\n", [[content subviews] count], [content isFlipped]);
    [content addSubview:input];
    [content addSubview:button];
    [content addSubview:output];
    printf("content subviews %lu first is input %d\n", [[content subviews] count], [[content subviews] objectAtIndex:0] == input);
    [window makeKeyAndOrderFront:0];
    printf("visible %d\n", [window isVisible]);
    [input setStringValue:@"hello"];
    [button performClick:0];
    printf("output [%s]\n", [[output stringValue] UTF8String]);
    fflush(0);
    [window close];
    printf("closed visible %d\n", [window isVisible]);
}
@end

int main(void) {
    @autoreleasepool {
        NSApplication *app = [NSApplication sharedApplication];
        printf("policy %d\n", [app setActivationPolicy:0]);
        App *delegate = [[App alloc] init];
        [app setDelegate:delegate];
        [app run];
    }
    printf("run returned\n");
    return 0;
}
