//! The general native boundary between HyprZero and a Rudiment library.
//!
//! A Rudiment is a native program. HyprZero loads its library, looks up
//! [`ENTRY`] and receives a [`Program`] table. It then creates the package's
//! single instance on a thread that belongs to the package and delivers
//! messages to it. The instance reaches HyprZero through [`Host::call`].
//!
//! Both directions carry UTF-8 JSON. A new capability is a new message kind,
//! so the tables keep their layout. Only C-layout numbers, pointers and
//! function tables cross this boundary. Nothing may unwind across it.
//!
//! `create`, `message` and `destroy` run on the package thread, one at a
//! time. `Host::call` may be used from that thread and from threads the
//! package starts itself. It must not be used from an audio or picture
//! callback.
use core::ffi::c_void;

pub const ABI: u32 = 1;
pub const ENTRY: &[u8] = b"hypr_rudiment_entry_v1\0";

pub type Status = u32;
pub const OK: Status = 0;
pub const INVALID: Status = 1;
pub const UNSUPPORTED: Status = 2;
pub const FAILED: Status = 3;

/// Borrowed bytes, valid until the function that received them returns.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Slice {
    pub ptr: *const u8,
    pub len: usize,
}

impl Slice {
    pub fn new(bytes: &[u8]) -> Self {
        Self {
            ptr: bytes.as_ptr(),
            len: bytes.len(),
        }
    }
    /// # Safety
    /// `ptr` must address `len` initialized bytes that outlive the returned slice.
    pub unsafe fn bytes<'a>(self) -> &'a [u8] {
        if self.ptr.is_null() || self.len == 0 {
            &[]
        } else {
            // SAFETY: forwarded caller requirement.
            unsafe { core::slice::from_raw_parts(self.ptr, self.len) }
        }
    }
}

/// Receives the reply of one call. The bytes are borrowed for that call only.
/// A sink is invoked at most once, before the function it was passed to returns.
pub type Sink = unsafe extern "C" fn(context: *mut c_void, reply: Slice);

/// What HyprZero gives the package. The context stays valid for the process lifetime. Calls after stop return failure.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Host {
    pub abi: u32,
    pub size: u32,
    pub context: *mut c_void,
    /// One request to HyprZero. The reply is written to `sink` before return.
    pub call: Option<
        unsafe extern "C" fn(
            context: *mut c_void,
            request: Slice,
            sink: Sink,
            sink_context: *mut c_void,
        ) -> Status,
    >,
}

/// What the package gives HyprZero.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Program {
    pub abi: u32,
    pub size: u32,
    /// Create the package's single instance. `host` is copied by the callee.
    pub create: Option<unsafe extern "C" fn(host: *const Host, out: *mut *mut c_void) -> Status>,
    /// Deliver one message. The reply is written to `sink` before return.
    pub message: Option<
        unsafe extern "C" fn(
            instance: *mut c_void,
            message: Slice,
            sink: Sink,
            sink_context: *mut c_void,
        ) -> Status,
    >,
    pub destroy: Option<unsafe extern "C" fn(instance: *mut c_void)>,
}

/// The entry checks the requested version and table size before it writes.
pub type Entry = unsafe extern "C" fn(version: u32, size: u32, out: *mut Program) -> Status;
