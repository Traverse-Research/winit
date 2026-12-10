//! `UIScene` lifecycle support.
//!
//! Apps built against the iOS 27 SDK must adopt the scene lifecycle: they declare
//! `UIApplicationSceneManifest` in their `Info.plist`, and UIKit then refuses to show windows
//! that aren't attached to a `UIWindowScene`, and stops calling the application delegate's
//! active/background callbacks. Instead of registering a scene delegate class we observe the
//! scene notifications from the application delegate, which keeps the old lifecycle working
//! unchanged for apps without the manifest.

use std::cell::{Cell, RefCell};
use std::ptr;

use icrate::Foundation::{CGRect, NSArray, NSObject, NSString};
use objc2::rc::Id;
use objc2::runtime::{AnyObject, Sel};
use objc2::{class, msg_send, msg_send_id, sel};

use super::uikit::UIWindow;

#[link(name = "UIKit", kind = "framework")]
extern "C" {
    static UISceneWillConnectNotification: &'static NSString;
    static UISceneDidDisconnectNotification: &'static NSString;
    static UISceneDidActivateNotification: &'static NSString;
    static UISceneWillDeactivateNotification: &'static NSString;
    static UISceneWillEnterForegroundNotification: &'static NSString;
    static UISceneDidEnterBackgroundNotification: &'static NSString;
}

thread_local! {
    static CURRENT_SCENE: RefCell<Option<Id<NSObject>>> = const { RefCell::new(None) };
    static LAUNCH_HANDLED: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn uses_scenes() -> bool {
    unsafe {
        let bundle: Id<NSObject> = msg_send_id![class!(NSBundle), mainBundle];
        let key = NSString::from_str("UIApplicationSceneManifest");
        let manifest: Option<Id<NSObject>> =
            msg_send_id![&bundle, objectForInfoDictionaryKey: &*key];
        manifest.is_some()
    }
}

pub(crate) fn observe_notifications(observer: &NSObject) {
    let observations: [(&NSString, Sel); 6] = unsafe {
        [
            (UISceneWillConnectNotification, sel!(winitSceneWillConnect:)),
            (
                UISceneDidDisconnectNotification,
                sel!(winitSceneDidDisconnect:),
            ),
            (UISceneDidActivateNotification, sel!(winitSceneDidActivate:)),
            (
                UISceneWillDeactivateNotification,
                sel!(winitSceneWillDeactivate:),
            ),
            (
                UISceneWillEnterForegroundNotification,
                sel!(winitSceneWillEnterForeground:),
            ),
            (
                UISceneDidEnterBackgroundNotification,
                sel!(winitSceneDidEnterBackground:),
            ),
        ]
    };

    unsafe {
        let center: Id<NSObject> = msg_send_id![class!(NSNotificationCenter), defaultCenter];
        for (name, selector) in observations {
            let _: () = msg_send![
                &center,
                addObserver: observer,
                selector: selector,
                name: name,
                object: ptr::null::<AnyObject>(),
            ];
        }
    }
}

/// Returns the `UIWindowScene` a scene notification is about, ignoring other kinds of scenes.
pub(crate) fn window_scene(notification: &NSObject) -> Option<Id<NSObject>> {
    let scene: Option<Id<NSObject>> = unsafe { msg_send_id![notification, object] };
    let scene = scene?;
    let is_window_scene: bool = unsafe { msg_send![&scene, isKindOfClass: class!(UIWindowScene)] };
    is_window_scene.then_some(scene)
}

pub(crate) fn set_current(scene: Option<Id<NSObject>>) {
    CURRENT_SCENE.with(|current| *current.borrow_mut() = scene);
}

pub(crate) fn windows(scene: &NSObject) -> Id<NSArray<UIWindow>> {
    unsafe { msg_send_id![scene, windows] }
}

/// The first scene connection finishes launching; returns `false` for later reconnections.
pub(crate) fn take_launch() -> bool {
    !LAUNCH_HANDLED.with(|handled| handled.replace(true))
}

/// Attaches `window` to the connected scene, if there is one, and optionally sizes it to fill the
/// scene. Returns whether the window was attached.
pub(crate) fn attach(window: &UIWindow, fill_scene: bool) -> bool {
    let Some(scene) = CURRENT_SCENE.with(|current| current.borrow().clone()) else {
        return false;
    };
    unsafe {
        let _: () = msg_send![window, setWindowScene: &*scene];
        if fill_scene {
            let space: Id<NSObject> = msg_send_id![&scene, coordinateSpace];
            let bounds: CGRect = msg_send![&space, bounds];
            let _: () = msg_send![window, setFrame: bounds];
        }
    }
    true
}
