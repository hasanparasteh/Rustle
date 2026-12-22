//! The Rustle guest ABI. A fresh WebAssembly instance handles one event.
//! The host owns the instance lifetime and never receives a native pointer.
pub use serde_json::{self, Value, json};

#[macro_export]
macro_rules! register {
    ($handler:path) => {
        #[cfg(target_arch="wasm32")]
        mod rustle_exports {
            use super::*;
            std::thread_local!(static BUFFER: std::cell::RefCell<Vec<u8>> = const {std::cell::RefCell::new(Vec::new())});

            #[unsafe(no_mangle)]
            pub extern "C" fn allocate(len: u32) -> u32 {
                BUFFER.with_borrow_mut(|b| {
                    b.resize(len as usize, 0);
                    b.as_mut_ptr() as u32
                })
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn handle() -> u64 {
                BUFFER.with_borrow_mut(|b| {
                    let event = $crate::serde_json::from_slice::<$crate::Value>(b).expect("event");
                    let patch = $handler(&event);
                    b.clear();
                    $crate::serde_json::to_writer(&mut *b, &patch).expect("response");
                    ((b.as_ptr() as u64) << 32) | b.len() as u64
                })
            }
        }
    };
}
