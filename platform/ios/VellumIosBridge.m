// Reusable iOS / iPadOS UIKit + UserNotifications native bridge for Vellum.
//
// Compile with ARC (`-fobjc-arc`) via `cc` in your iOS app's `build.rs` and link against:
//   UIKit, Foundation, UniformTypeIdentifiers, UserNotifications
//
// Matches the `extern "C"` declarations in `crates/vellum-platform/src/ios.rs`.

#import <Foundation/Foundation.h>
#import <UIKit/UIKit.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#import <UserNotifications/UserNotifications.h>
#import <objc/runtime.h>
#import <sys/utsname.h>

#include <math.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

// ── Rust callbacks exported by `vellum_platform::ios` ──
extern void vellum_ios_on_insets_changed(
    float top,
    float right,
    float bottom,
    float left,
    float keyboard_bottom
);
extern void vellum_ios_on_text_changed(const char *text, int32_t cursor_utf16);
extern void vellum_ios_on_text_submitted(void);
extern void vellum_ios_on_files_picked(const char *paths_newline);
extern void vellum_ios_on_folder_picked(const char *path);
extern void vellum_ios_on_color_scheme_changed(int32_t code);

// ── Global bridge state (main-thread guarded unless atomic) ──
static __weak UIView *g_vellum_main_view = nil;
static __weak UIViewController *g_vellum_root_vc = nil;
static __weak UIWindow *g_vellum_window = nil;
static UITextField *g_vellum_hidden_field = nil;
static BOOL g_vellum_suppress_text_events = NO;
static BOOL g_vellum_attached = NO;
static BOOL g_vellum_notif_auth_requested = NO;
static float g_vellum_keyboard_inset_px = 0.0f;
static int32_t g_vellum_last_scheme = -1;
static char kVellumPickerDelegateKey = 0;

static void vellum_on_main(dispatch_block_t block) {
    if ([NSThread isMainThread]) {
        block();
    } else {
        dispatch_async(dispatch_get_main_queue(), block);
    }
}

static UIWindow *vellum_active_window(void) {
    if (g_vellum_window != nil) {
        return g_vellum_window;
    }
    if (g_vellum_main_view != nil && g_vellum_main_view.window != nil) {
        g_vellum_window = g_vellum_main_view.window;
        return g_vellum_window;
    }
    for (UIScene *scene in UIApplication.sharedApplication.connectedScenes) {
        if (![scene isKindOfClass:[UIWindowScene class]]) {
            continue;
        }
        UIWindowScene *ws = (UIWindowScene *)scene;
        for (UIWindow *w in ws.windows) {
            if (w.isKeyWindow) {
                return w;
            }
        }
        if (ws.windows.firstObject != nil) {
            return ws.windows.firstObject;
        }
    }
    return nil;
}

static UIViewController *vellum_top_vc(void) {
    UIViewController *vc = g_vellum_root_vc;
    if (vc == nil) {
        vc = vellum_active_window().rootViewController;
    }
    while (vc.presentedViewController != nil && !vc.presentedViewController.isBeingDismissed) {
        vc = vc.presentedViewController;
    }
    return vc;
}

static int32_t vellum_detect_color_scheme_main(void) {
    if (UIAccessibilityDarkerSystemColorsEnabled()) {
        return 2; // ColorScheme::HighContrast
    }
    UIWindow *win = vellum_active_window();
    UITraitCollection *traits = win != nil ? win.traitCollection : UITraitCollection.currentTraitCollection;
    if (traits.userInterfaceStyle == UIUserInterfaceStyleLight) {
        return 1; // ColorScheme::Light
    }
    return 0; // ColorScheme::Dark
}

static void vellum_emit_insets_main(void) {
    UIWindow *win = vellum_active_window();
    UIView *view = g_vellum_main_view;
    CGFloat scale = view != nil ? view.contentScaleFactor : (win != nil ? win.screen.scale : 1.0);
    if (scale < 1.0) {
        scale = 1.0;
    }
    UIEdgeInsets sa = view != nil ? view.safeAreaInsets : (win != nil ? win.safeAreaInsets : UIEdgeInsetsZero);
    vellum_ios_on_insets_changed(
        (float)(sa.top * scale),
        (float)(sa.right * scale),
        (float)(sa.bottom * scale),
        (float)(sa.left * scale),
        g_vellum_keyboard_inset_px
    );
}

static void vellum_configure_text_field(UITextField *tf, int32_t mode) {
    // SoftInputMode discriminants:
    // 0=Text, 1=Chat, 2=Code, 3=Password, 4=Url, 5=Search, 6=Numeric
    switch (mode) {
        case 1: // Chat
            tf.keyboardType = UIKeyboardTypeDefault;
            tf.autocorrectionType = UITextAutocorrectionTypeDefault;
            tf.autocapitalizationType = UITextAutocapitalizationTypeSentences;
            tf.returnKeyType = UIReturnKeySend;
            tf.secureTextEntry = NO;
            break;
        case 2: // Code
            tf.keyboardType = UIKeyboardTypeASCIICapable;
            tf.autocorrectionType = UITextAutocorrectionTypeNo;
            tf.autocapitalizationType = UITextAutocapitalizationTypeNone;
            tf.returnKeyType = UIReturnKeyDone;
            tf.secureTextEntry = NO;
            break;
        case 3: // Password
            tf.keyboardType = UIKeyboardTypeASCIICapable;
            tf.autocorrectionType = UITextAutocorrectionTypeNo;
            tf.autocapitalizationType = UITextAutocapitalizationTypeNone;
            tf.returnKeyType = UIReturnKeyDone;
            tf.secureTextEntry = YES;
            break;
        case 4: // Url
            tf.keyboardType = UIKeyboardTypeURL;
            tf.autocorrectionType = UITextAutocorrectionTypeNo;
            tf.autocapitalizationType = UITextAutocapitalizationTypeNone;
            tf.returnKeyType = UIReturnKeyGo;
            tf.secureTextEntry = NO;
            break;
        case 5: // Search
            tf.keyboardType = UIKeyboardTypeWebSearch;
            tf.autocorrectionType = UITextAutocorrectionTypeDefault;
            tf.autocapitalizationType = UITextAutocapitalizationTypeNone;
            tf.returnKeyType = UIReturnKeySearch;
            tf.secureTextEntry = NO;
            break;
        case 6: // Numeric
            tf.keyboardType = UIKeyboardTypeDecimalPad;
            tf.autocorrectionType = UITextAutocorrectionTypeNo;
            tf.autocapitalizationType = UITextAutocapitalizationTypeNone;
            tf.returnKeyType = UIReturnKeyDone;
            tf.secureTextEntry = NO;
            break;
        default: // Text (0)
            tf.keyboardType = UIKeyboardTypeDefault;
            tf.autocorrectionType = UITextAutocorrectionTypeDefault;
            tf.autocapitalizationType = UITextAutocapitalizationTypeSentences;
            tf.returnKeyType = UIReturnKeyDone;
            tf.secureTextEntry = NO;
            break;
    }
}

// ── 1. Keyboard, Safe-Area, Soft Input & Appearance Observer ──
@interface VellumBridgeObserver : NSObject <UITextFieldDelegate>
@end

@implementation VellumBridgeObserver

- (void)onKeyboardFrameChanged:(NSNotification *)note {
    UIWindow *win = vellum_active_window();
    if (win == nil) {
        return;
    }
    NSValue *val = note.userInfo[UIKeyboardFrameEndUserInfoKey];
    if (val == nil) {
        return;
    }
    CGRect kbScreen = [val CGRectValue];
    CGRect kbInWin = [win convertRect:kbScreen fromWindow:nil];
    CGRect bounds = win.bounds;
    CGRect inter = CGRectIntersection(bounds, kbInWin);
    if (CGRectIsNull(inter) || CGRectIsEmpty(inter) || inter.size.height <= 0.5) {
        g_vellum_keyboard_inset_px = 0.0f;
        vellum_emit_insets_main();
        return;
    }
    BOOL touchesBottom = CGRectGetMaxY(inter) >= (CGRectGetMaxY(bounds) - 2.0);
    BOOL wideEnough = inter.size.width >= (bounds.size.width * 0.5);
    if (!touchesBottom || !wideEnough) {
        g_vellum_keyboard_inset_px = 0.0f;
        vellum_emit_insets_main();
        return;
    }
    CGFloat scale = g_vellum_main_view != nil ? g_vellum_main_view.contentScaleFactor : win.screen.scale;
    if (scale < 1.0) {
        scale = 1.0;
    }
    g_vellum_keyboard_inset_px = (float)(inter.size.height * scale);
    vellum_emit_insets_main();
}

- (void)onKeyboardWillHide:(NSNotification *)note {
    (void)note;
    g_vellum_keyboard_inset_px = 0.0f;
    vellum_emit_insets_main();
}

- (void)onAppDidBecomeActive:(NSNotification *)note {
    (void)note;
    vellum_emit_insets_main();
    int32_t scheme = vellum_detect_color_scheme_main();
    if (scheme != g_vellum_last_scheme) {
        g_vellum_last_scheme = scheme;
        vellum_ios_on_color_scheme_changed(scheme);
    }
}

- (void)onTextFieldEditingChanged:(UITextField *)textField {
    if (g_vellum_suppress_text_events) {
        return;
    }
    NSString *text = textField.text ?: @"";
    int32_t cursor = (int32_t)text.length;
    UITextRange *sel = textField.selectedTextRange;
    if (sel != nil) {
        NSInteger offset = [textField offsetFromPosition:textField.beginningOfDocument toPosition:sel.end];
        if (offset >= 0) {
            cursor = (int32_t)offset;
        }
    }
    vellum_ios_on_text_changed(text.UTF8String, cursor);
}

- (BOOL)textFieldShouldReturn:(UITextField *)textField {
    (void)textField;
    vellum_ios_on_text_submitted();
    return NO;
}

@end

static VellumBridgeObserver *g_vellum_observer = nil;

static void vellum_ensure_hidden_text_field(UIView *view) {
    if (view == nil) {
        return;
    }
    if (g_vellum_observer == nil) {
        g_vellum_observer = [[VellumBridgeObserver alloc] init];
    }
    if (g_vellum_hidden_field == nil) {
        UITextField *tf = [[UITextField alloc] initWithFrame:CGRectMake(0, 0, 1, 1)];
        tf.alpha = 0.01;
        tf.hidden = NO;
        tf.delegate = g_vellum_observer;
        [tf addTarget:g_vellum_observer
               action:@selector(onTextFieldEditingChanged:)
     forControlEvents:UIControlEventEditingChanged];
        g_vellum_hidden_field = tf;
    }
    if (g_vellum_hidden_field.superview != view) {
        [g_vellum_hidden_field removeFromSuperview];
        [view addSubview:g_vellum_hidden_field];
    }
}

void vellum_ios_attach_window(void *ui_view_ptr, void *ui_vc_ptr) {
    UIView *view = (__bridge UIView *)ui_view_ptr;
    UIViewController *vc = (__bridge UIViewController *)ui_vc_ptr;
    vellum_on_main(^{
        if (view != nil) {
            g_vellum_main_view = view;
            if (view.window != nil) {
                g_vellum_window = view.window;
            }
            vellum_ensure_hidden_text_field(view);
        }
        if (vc != nil) {
            g_vellum_root_vc = vc;
        }
        if (g_vellum_observer == nil) {
            g_vellum_observer = [[VellumBridgeObserver alloc] init];
        }
        if (!g_vellum_attached) {
            g_vellum_attached = YES;
            NSNotificationCenter *nc = [NSNotificationCenter defaultCenter];
            [nc addObserver:g_vellum_observer
                   selector:@selector(onKeyboardFrameChanged:)
                       name:UIKeyboardWillChangeFrameNotification
                     object:nil];
            [nc addObserver:g_vellum_observer
                   selector:@selector(onKeyboardFrameChanged:)
                       name:UIKeyboardDidChangeFrameNotification
                     object:nil];
            [nc addObserver:g_vellum_observer
                   selector:@selector(onKeyboardWillHide:)
                       name:UIKeyboardWillHideNotification
                     object:nil];
            [nc addObserver:g_vellum_observer
                   selector:@selector(onKeyboardWillHide:)
                       name:UIKeyboardDidHideNotification
                     object:nil];
            [nc addObserver:g_vellum_observer
                   selector:@selector(onAppDidBecomeActive:)
                       name:UIApplicationDidBecomeActiveNotification
                     object:nil];
            [nc addObserver:g_vellum_observer
                   selector:@selector(onAppDidBecomeActive:)
                       name:UIAccessibilityDarkerSystemColorsStatusDidChangeNotification
                     object:nil];
        }
        g_vellum_last_scheme = vellum_detect_color_scheme_main();
        vellum_emit_insets_main();
    });
}

// ── 2. Soft Keyboard Controls ──
void vellum_ios_show_soft_keyboard(int32_t mode) {
    vellum_on_main(^{
        UIView *host = g_vellum_main_view ?: vellum_active_window();
        vellum_ensure_hidden_text_field(host);
        if (g_vellum_hidden_field == nil) {
            return;
        }
        vellum_configure_text_field(g_vellum_hidden_field, mode);
        if (g_vellum_hidden_field.isFirstResponder) {
            [g_vellum_hidden_field reloadInputViews];
        } else {
            [g_vellum_hidden_field becomeFirstResponder];
        }
    });
}

void vellum_ios_sync_soft_keyboard_state(const char *text_c, int32_t cursor_utf16, int32_t mode) {
    NSString *text = text_c ? [NSString stringWithUTF8String:text_c] : @"";
    if (text == nil) {
        text = @"";
    }
    vellum_on_main(^{
        UIView *host = g_vellum_main_view ?: vellum_active_window();
        vellum_ensure_hidden_text_field(host);
        UITextField *tf = g_vellum_hidden_field;
        if (tf == nil) {
            return;
        }
        g_vellum_suppress_text_events = YES;
        vellum_configure_text_field(tf, mode);
        if (![(tf.text ?: @"") isEqualToString:text]) {
            tf.text = text;
        }
        NSInteger clamped = cursor_utf16 < 0 ? 0 : MIN((NSInteger)cursor_utf16, (NSInteger)text.length);
        UITextPosition *pos = [tf positionFromPosition:tf.beginningOfDocument offset:clamped];
        if (pos != nil) {
            tf.selectedTextRange = [tf textRangeFromPosition:pos toPosition:pos];
        }
        g_vellum_suppress_text_events = NO;
    });
}

void vellum_ios_hide_soft_keyboard(void) {
    vellum_on_main(^{
        if (g_vellum_hidden_field != nil && g_vellum_hidden_field.isFirstResponder) {
            [g_vellum_hidden_field resignFirstResponder];
        }
    });
}

// ── 3. Haptics ──
void vellum_ios_haptic(int32_t kind) {
    vellum_on_main(^{
        switch (kind) {
            case 0: { // HapticKind::Tap
                UIImpactFeedbackGenerator *g =
                    [[UIImpactFeedbackGenerator alloc] initWithStyle:UIImpactFeedbackStyleLight];
                [g prepare];
                [g impactOccurred];
                break;
            }
            case 1: { // HapticKind::Heavy
                UIImpactFeedbackGenerator *g =
                    [[UIImpactFeedbackGenerator alloc] initWithStyle:UIImpactFeedbackStyleHeavy];
                [g prepare];
                [g impactOccurred];
                break;
            }
            case 2: { // HapticKind::Confirm
                UINotificationFeedbackGenerator *g = [[UINotificationFeedbackGenerator alloc] init];
                [g prepare];
                [g notificationOccurred:UINotificationFeedbackTypeSuccess];
                break;
            }
            case 3: { // HapticKind::Reject
                UINotificationFeedbackGenerator *g = [[UINotificationFeedbackGenerator alloc] init];
                [g prepare];
                [g notificationOccurred:UINotificationFeedbackTypeError];
                break;
            }
            default: { // HapticKind::Selection (4)
                UISelectionFeedbackGenerator *g = [[UISelectionFeedbackGenerator alloc] init];
                [g prepare];
                [g selectionChanged];
                break;
            }
        }
    });
}

// ── 4. Clipboard Image (PNG) via UIPasteboard ──
uint8_t *vellum_ios_clipboard_get_image_png(size_t *out_len) {
    if (out_len != NULL) {
        *out_len = 0;
    }
    UIPasteboard *pb = [UIPasteboard generalPasteboard];
    if (pb == nil || !pb.hasImages) {
        return NULL;
    }
    NSData *png = [pb dataForPasteboardType:@"public.png"];
    if (png == nil || png.length == 0) {
        UIImage *img = pb.image;
        if (img != nil) {
            png = UIImagePNGRepresentation(img);
        }
    }
    if (png == nil || png.length == 0) {
        return NULL;
    }
    uint8_t *buf = (uint8_t *)malloc(png.length);
    if (buf == NULL) {
        return NULL;
    }
    memcpy(buf, png.bytes, png.length);
    if (out_len != NULL) {
        *out_len = png.length;
    }
    return buf;
}

uint8_t vellum_ios_clipboard_set_image_png(const uint8_t *data, size_t len) {
    if (data == NULL || len == 0) {
        return 0;
    }
    NSData *nsData = [NSData dataWithBytes:data length:len];
    UIImage *img = [UIImage imageWithData:nsData];
    if (img == nil) {
        return 0;
    }
    UIPasteboard *pb = [UIPasteboard generalPasteboard];
    if (pb == nil) {
        return 0;
    }
    pb.image = img;
    return 1;
}

// ── 5. Document & Folder Picker (UIDocumentPickerViewController) ──
@interface VellumDocumentPickerDelegate : NSObject <UIDocumentPickerDelegate>
@property (nonatomic, copy) NSString *cacheDir;
@property (nonatomic, assign) BOOL folderMode;
@end

@implementation VellumDocumentPickerDelegate

- (void)documentPicker:(UIDocumentPickerViewController *)controller
didPickDocumentsAtURLs:(NSArray<NSURL *> *)urls {
    (void)controller;
    if (self.folderMode) {
        NSURL *first = urls.firstObject;
        NSString *path = first.path ?: @"";
        vellum_ios_on_folder_picked(path.UTF8String);
        return;
    }
    NSString *cacheDir = self.cacheDir ?: NSTemporaryDirectory();
    NSFileManager *fm = [NSFileManager defaultManager];
    [fm createDirectoryAtPath:cacheDir withIntermediateDirectories:YES attributes:nil error:nil];

    NSMutableArray<NSString *> *stagedPaths = [NSMutableArray arrayWithCapacity:urls.count];
    for (NSURL *url in urls) {
        BOOL scoped = [url startAccessingSecurityScopedResource];
        NSString *baseName = url.lastPathComponent.length > 0 ? url.lastPathComponent : @"file";
        NSString *uuid = [[NSUUID UUID].UUIDString substringToIndex:8];
        NSString *dest = [cacheDir stringByAppendingPathComponent:
            [NSString stringWithFormat:@"pick-%@-%@", uuid, baseName]];
        [fm removeItemAtPath:dest error:nil];
        NSError *err = nil;
        BOOL copied = [fm copyItemAtURL:url toURL:[NSURL fileURLWithPath:dest] error:&err];
        if (!copied) {
            NSData *raw = [NSData dataWithContentsOfURL:url];
            copied = (raw != nil && [raw writeToFile:dest atomically:YES]);
        }
        if (scoped) {
            [url stopAccessingSecurityScopedResource];
        }
        if (copied) {
            [stagedPaths addObject:dest];
        }
    }
    NSString *joined = [stagedPaths componentsJoinedByString:@"\n"];
    vellum_ios_on_files_picked(joined.UTF8String);
}

- (void)documentPickerWasCancelled:(UIDocumentPickerViewController *)controller {
    (void)controller;
    if (self.folderMode) {
        vellum_ios_on_folder_picked("");
    } else {
        vellum_ios_on_files_picked("");
    }
}

@end

static NSArray<UTType *> *vellum_uttypes_from_csv(const char *csv_c) {
    if (csv_c == NULL || csv_c[0] == '\0') {
        return @[UTTypeItem];
    }
    NSString *csv = [NSString stringWithUTF8String:csv_c];
    if (csv.length == 0) {
        return @[UTTypeItem];
    }
    NSMutableArray<UTType *> *types = [NSMutableArray array];
    for (NSString *part in [csv componentsSeparatedByString:@","]) {
        NSString *ext = [part stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
        if (ext.length == 0) {
            continue;
        }
        UTType *t = [UTType typeWithFilenameExtension:ext];
        if (t != nil && ![types containsObject:t]) {
            [types addObject:t];
        }
    }
    return types.count > 0 ? types : @[UTTypeItem];
}

void vellum_ios_pick_document(
    const char *cache_dir_c,
    const char *extensions_csv_c,
    uint8_t allow_multiple
) {
    NSString *cacheDir = cache_dir_c ? [NSString stringWithUTF8String:cache_dir_c] : NSTemporaryDirectory();
    NSArray<UTType *> *types = vellum_uttypes_from_csv(extensions_csv_c);
    vellum_on_main(^{
        UIViewController *host = vellum_top_vc();
        if (host == nil) {
            vellum_ios_on_files_picked("");
            return;
        }
        UIDocumentPickerViewController *picker =
            [[UIDocumentPickerViewController alloc] initForOpeningContentTypes:types asCopy:YES];
        picker.allowsMultipleSelection = (allow_multiple != 0);

        VellumDocumentPickerDelegate *del = [[VellumDocumentPickerDelegate alloc] init];
        del.cacheDir = cacheDir;
        del.folderMode = NO;
        picker.delegate = del;
        objc_setAssociatedObject(picker, &kVellumPickerDelegateKey, del, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
        [host presentViewController:picker animated:YES completion:nil];
    });
}

void vellum_ios_pick_folder(void) {
    vellum_on_main(^{
        UIViewController *host = vellum_top_vc();
        if (host == nil) {
            vellum_ios_on_folder_picked("");
            return;
        }
        UIDocumentPickerViewController *picker =
            [[UIDocumentPickerViewController alloc] initForOpeningContentTypes:@[UTTypeFolder]];
        picker.allowsMultipleSelection = NO;

        VellumDocumentPickerDelegate *del = [[VellumDocumentPickerDelegate alloc] init];
        del.folderMode = YES;
        picker.delegate = del;
        objc_setAssociatedObject(picker, &kVellumPickerDelegateKey, del, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
        [host presentViewController:picker animated:YES completion:nil];
    });
}

// ── 6. Local Notifications (UNUserNotificationCenter) ──
static void vellum_ensure_notif_auth(void) {
    if (!g_vellum_notif_auth_requested) {
        g_vellum_notif_auth_requested = YES;
        UNUserNotificationCenter *center = [UNUserNotificationCenter currentNotificationCenter];
        [center requestAuthorizationWithOptions:(UNAuthorizationOptionAlert | UNAuthorizationOptionSound | UNAuthorizationOptionBadge)
                              completionHandler:^(BOOL granted, NSError *error) {
            (void)granted;
            (void)error;
        }];
    }
}

void vellum_ios_send_notification(
    const char *id_c,
    const char *tag_c,
    const char *title_c,
    const char *body_c,
    uint8_t silent
) {
    NSString *ident = (id_c && id_c[0] != '\0')
        ? [NSString stringWithUTF8String:id_c]
        : [NSUUID UUID].UUIDString;
    NSString *tag = (tag_c && tag_c[0] != '\0') ? [NSString stringWithUTF8String:tag_c] : @"";
    NSString *title = title_c ? [NSString stringWithUTF8String:title_c] : @"";
    NSString *body = body_c ? [NSString stringWithUTF8String:body_c] : @"";

    vellum_on_main(^{
        vellum_ensure_notif_auth();
        UNMutableNotificationContent *content = [[UNMutableNotificationContent alloc] init];
        content.title = title;
        content.body = body;
        content.sound = silent ? nil : [UNNotificationSound defaultSound];
        if (tag.length > 0) {
            content.threadIdentifier = tag;
            content.userInfo = @{@"vellum_tag": tag};
        }
        UNNotificationRequest *req = [UNNotificationRequest requestWithIdentifier:ident
                                                                          content:content
                                                                          trigger:nil];
        [[UNUserNotificationCenter currentNotificationCenter] addNotificationRequest:req
                                                               withCompletionHandler:nil];
    });
}

void vellum_ios_clear_notifications(const char *tag_c) {
    NSString *tag = (tag_c && tag_c[0] != '\0') ? [NSString stringWithUTF8String:tag_c] : @"";
    vellum_on_main(^{
        UNUserNotificationCenter *center = [UNUserNotificationCenter currentNotificationCenter];
        if (tag.length == 0) {
            [center removeAllDeliveredNotifications];
            [center removeAllPendingNotificationRequests];
            return;
        }
        [center getDeliveredNotificationsWithCompletionHandler:^(NSArray<UNNotification *> *notifications) {
            NSMutableArray<NSString *> *ids = [NSMutableArray array];
            for (UNNotification *n in notifications) {
                if ([n.request.content.threadIdentifier isEqualToString:tag] ||
                    [n.request.content.userInfo[@"vellum_tag"] isEqualToString:tag]) {
                    [ids addObject:n.request.identifier];
                }
            }
            if (ids.count > 0) {
                [center removeDeliveredNotificationsWithIdentifiers:ids];
            }
        }];
    });
}

// ── 7. Preferences, Environment & Shell ──
uint8_t vellum_ios_is_reduced_motion(void) {
    return UIAccessibilityIsReduceMotionEnabled() ? 1 : 0;
}

int32_t vellum_ios_color_scheme(void) {
    if ([NSThread isMainThread]) {
        return vellum_detect_color_scheme_main();
    }
    __block int32_t scheme = 0;
    dispatch_sync(dispatch_get_main_queue(), ^{
        scheme = vellum_detect_color_scheme_main();
    });
    return scheme;
}

uint8_t vellum_ios_open_url(const char *url_c) {
    if (url_c == NULL || url_c[0] == '\0') {
        return 0;
    }
    NSString *urlStr = [NSString stringWithUTF8String:url_c];
    NSURL *url = urlStr.length > 0 ? [NSURL URLWithString:urlStr] : nil;
    if (url == nil) {
        return 0;
    }
    vellum_on_main(^{
        [UIApplication.sharedApplication openURL:url options:@{} completionHandler:nil];
    });
    return 1;
}

char *vellum_ios_local_timezone(void) {
    NSString *name = NSTimeZone.localTimeZone.name;
    if (name == nil || name.length == 0) {
        return strdup("UTC");
    }
    return strdup(name.UTF8String);
}

char *vellum_ios_device_label(void) {
    struct utsname info;
    if (uname(&info) == 0 && info.machine[0] != '\0') {
        return strdup(info.machine);
    }
    NSString *model = UIDevice.currentDevice.model ?: @"iOS";
    return strdup(model.UTF8String);
}

uint8_t vellum_ios_is_tablet(void) {
    return UIDevice.currentDevice.userInterfaceIdiom == UIUserInterfaceIdiomPad ? 1 : 0;
}

void vellum_ios_free_string(char *ptr) {
    if (ptr != NULL) {
        free(ptr);
    }
}

void vellum_ios_free_bytes(uint8_t *ptr) {
    if (ptr != NULL) {
        free(ptr);
    }
}
