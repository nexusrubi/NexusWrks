//! System clipboard. miniquad handles desktop and Android; on iOS its clipboard is a
//! no-op, so we talk to `UIPasteboard` directly through the Objective-C runtime.

pub fn copy(text: &str) {
    #[cfg(target_os = "ios")]
    ios::copy(text);
    #[cfg(not(target_os = "ios"))]
    macroquad::miniquad::window::clipboard_set(text);
}

/// The clipboard's text, if any.
pub fn paste() -> Option<String> {
    #[cfg(target_os = "ios")]
    return ios::paste();
    #[cfg(not(target_os = "ios"))]
    return macroquad::miniquad::window::clipboard_get().filter(|s| !s.is_empty());
}

#[cfg(target_os = "ios")]
mod ios {
    use std::ffi::{c_char, c_void, CString};

    type Id = *mut c_void;
    type Sel = *const c_void;

    #[link(name = "objc", kind = "dylib")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> Id;
        fn sel_registerName(name: *const c_char) -> Sel;
        fn objc_msgSend();
    }

    #[link(name = "UIKit", kind = "framework")]
    extern "C" {}

    pub fn copy(text: &str) {
        let Ok(c) = CString::new(text) else { return };
        unsafe {
            let send0: extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let send_ptr: extern "C" fn(Id, Sel, *const c_char) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let send_id: extern "C" fn(Id, Sel, Id) = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let ns_string = objc_getClass(c"NSString".as_ptr());
            let pb_class = objc_getClass(c"UIPasteboard".as_ptr());
            if ns_string.is_null() || pb_class.is_null() {
                return;
            }
            let s = send_ptr(ns_string, sel_registerName(c"stringWithUTF8String:".as_ptr()), c.as_ptr());
            let pb = send0(pb_class, sel_registerName(c"generalPasteboard".as_ptr()));
            if !s.is_null() && !pb.is_null() {
                send_id(pb, sel_registerName(c"setString:".as_ptr()), s);
            }
        }
    }

    pub fn paste() -> Option<String> {
        unsafe {
            let send0: extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let send_cstr: extern "C" fn(Id, Sel) -> *const c_char = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let pb_class = objc_getClass(c"UIPasteboard".as_ptr());
            if pb_class.is_null() {
                return None;
            }
            let pb = send0(pb_class, sel_registerName(c"generalPasteboard".as_ptr()));
            if pb.is_null() {
                return None;
            }
            let s = send0(pb, sel_registerName(c"string".as_ptr()));
            if s.is_null() {
                return None;
            }
            let p = send_cstr(s, sel_registerName(c"UTF8String".as_ptr()));
            if p.is_null() {
                return None;
            }
            Some(std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned())
        }
    }
}
