#![cfg_attr(all(target_family = "wasm", target_os = "none"), no_std)]

mod app;
mod fut;
mod sub;
mod waker;

#[allow(unused_imports)]
#[macro_use]
extern crate alloc;

use ::log::Log;

#[cfg(all(target_family = "wasm", target_os = "none"))]
use talc::{locking::AssumeUnlockable, *};

#[cfg(all(target_family = "wasm", target_os = "none"))]
#[global_allocator]
static ALLOCATOR: Talck<AssumeUnlockable, ClaimOnOom> = Talc::new(unsafe {
    static mut MEMORY: [u8; 0x1000000] = [0; 0x1000000];
    // if we're in a hosted environment, the Rust runtime may allocate before
    // main() is called, so we need to initialize the arena automatically
    ClaimOnOom::new(Span::from_array(core::ptr::addr_of!(MEMORY).cast_mut()))
})
.lock();

#[cfg(all(target_family = "wasm", target_os = "none"))]
use core::panic::PanicInfo;

#[cfg(all(target_family = "wasm", target_os = "none"))]
#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    crate::host::log(format!("PANIC: {}", info).as_str());
    core::arch::wasm32::unreachable();
}

struct MyLogger {}
impl Log for MyLogger {
    fn enabled(&self, metadata: &::log::Metadata) -> bool {
        metadata.level() <= log::max_level()
    }
    fn log(&self, record: &::log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }

        host::log_record(record);
    }

    fn flush(&self) {}
}
static LOGGER: MyLogger = MyLogger {};

pub mod host {
    use core::ffi::c_void;
    use log::Record;

    pub(crate) mod ffi {
        use core::ffi::c_void;

        unsafe extern "C" {
            pub fn log(ptr: *const c_void, len: usize);
        }
    }
    pub fn log(str: &str) {
        unsafe { ffi::log(str.as_ptr() as *const c_void, str.len()) }
    }
    pub fn log_record(record: &Record) {
        unsafe {
            let s = format!("{}", record.args());
            let str: &str = s.as_str();
            ffi::log(str.as_ptr() as *const c_void, str.len())
        }
    }
}

pub mod callbacks {
    use alloc::boxed::Box;
    use alloc::rc::Rc;
    use core::ffi::c_void;
    use core::{cell::RefCell, task::Waker};

    pub mod ffi {
        use alloc::boxed::Box;
        use alloc::rc::Rc;
        use core::{cell::RefCell, ffi::c_void, task::Waker};

        unsafe extern "C" {
            pub fn register_callback(handle: u32, cb: *const c_void);
            pub fn register_sleep_waker(duration: u32, waker: *const c_void);
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn execute_callback(ptr: *const c_void) {
            unsafe {
                let cb = ptr as *const Box<dyn Fn()>;
                (*cb)();
            }
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn drop_callback(cb: *const c_void) {
            let ptr = cb as *const Box<dyn Fn()>;
            let _ = unsafe { Rc::from_raw(ptr) };
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn wake(waker: *const c_void) {
            let waker = waker as *const RefCell<Option<Waker>>;
            let waker = unsafe { Rc::from_raw(waker) };
            if waker.borrow().is_some() {
                waker.borrow().as_ref().unwrap().wake_by_ref();
            }
        }
    }
    pub fn register_sleep_waker(duration: u32, waker: Rc<RefCell<Option<Waker>>>) {
        //Leaks the Rc and turns it into an opaque pointer that will later be re-created and the strong
        //count will be decreased
        let raw: *const RefCell<Option<Waker>> = Rc::into_raw(waker);
        unsafe {
            ffi::register_sleep_waker(duration, raw as *const c_void);
        }
    }
    pub fn register_callback(handle: u32, cb: Rc<Box<dyn Fn()>>) {
        let raw: *const Box<dyn Fn()> = Rc::into_raw(cb);
        unsafe {
            ffi::register_callback(handle, raw as *const c_void);
        }
    }
}

pub mod allocate {
    pub mod ffi {
        use core::ffi::c_void;

        use alloc::vec::Vec;
        #[unsafe(no_mangle)]
        pub extern "C" fn alloc(size: usize) -> *mut c_void {
            let mut vec = Vec::<u8>::with_capacity(size);
            let ptr = vec.as_mut_ptr();
            core::mem::forget(vec);
            ptr as *mut c_void
        }
        /// Will use the internal allocator to free this section of memory
        ///
        /// # Safety
        /// It is unsafe to use this to bypass rusts borrow checker
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn free(ptr: *mut c_void, size: usize) {
            unsafe {
                let _ = Vec::from_raw_parts(ptr, 0, size);
            }
        }
    }
}

pub mod hello {
    pub mod ffi {
        use crate::{LOGGER, app::App, sub::MySubscriber};
        use core::{ffi::c_void, ptr::slice_from_raw_parts};
        use futures::task::LocalSpawnExt;

        use alloc::{boxed::Box, string::String, vec::Vec};
        use log::{Level, debug, info};

        #[unsafe(no_mangle)]
        #[tracing::instrument]
        pub extern "C" fn greet(ptr: *const c_void, len: usize) {
            let slice = unsafe { &*slice_from_raw_parts(ptr as *const u8, len) };
            let name = str::from_utf8(slice).unwrap();
            let mut s: String = format!("Welcome {}!!!! ", name);

            let v: Vec<u8> = vec![b'B', b'o', b'o', b'm', b'!'];

            s.push_str(str::from_utf8(&v).unwrap());

            info!("INFO: GREET");

            debug!("{}", &s);
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn create() -> *mut c_void {
            log::set_logger(&LOGGER).unwrap();
            log::set_max_level(Level::Trace.to_level_filter());
            tracing::subscriber::set_global_default(MySubscriber::new())
                .expect("setting tracing default failed");
            let app = Box::new(App::new());

            let future = crate::fut::tick_sleeper();

            let _ = app.spawner().spawn_local(future);

            Box::leak(app) as *mut App as *mut c_void
        }

        /// # Safety
        /// dereferences a pointer into an App instance
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn tick(app: *mut c_void) {
            //log_str(format!("App.i: {}, App.f {}", app.i, app.f).as_str())
            let app = app as *mut App;
            let app = unsafe { &mut (*app) };
            app.tick();
        }

        /// # Safety
        /// dereferences a pointer into an App instance
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn destroy(app: *mut c_void) {
            let app = app as *mut App;
            let app = unsafe { &mut (*app) };
            let boxed_app: Box<App> = unsafe { Box::from_raw(app) };
            drop(boxed_app);
        }
    }
}
