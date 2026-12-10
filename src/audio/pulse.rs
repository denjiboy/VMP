//! Minimal runtime binding to libpulse-simple. Loading at runtime avoids a
//! build-time dependency on PulseAudio development headers.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr;

use anyhow::{anyhow, Result};
use libloading::Library;

const PA_STREAM_PLAYBACK: c_int = 1;
const PA_SAMPLE_FLOAT32LE: c_int = 5;
const PA_USEC_PER_SEC: u64 = 1_000_000;

#[repr(C)]
struct PaSampleSpec {
    format: c_int,
    rate: u32,
    channels: u8,
}

#[repr(C)]
struct PaBufferAttr {
    maxlength: u32,
    tlength: u32,
    prebuf: u32,
    minreq: u32,
    fragsize: u32,
}

type PaSimpleNew = unsafe extern "C" fn(
    server: *const c_char,
    name: *const c_char,
    dir: c_int,
    dev: *const c_char,
    stream_name: *const c_char,
    ss: *const PaSampleSpec,
    map: *const c_void,
    attr: *const PaBufferAttr,
    error: *mut c_int,
) -> *mut c_void;

type PaSimpleWrite =
    unsafe extern "C" fn(s: *mut c_void, data: *const c_void, bytes: usize, error: *mut c_int) -> c_int;
type PaSimpleFlush = unsafe extern "C" fn(s: *mut c_void, error: *mut c_int) -> c_int;
type PaSimpleGetLatency = unsafe extern "C" fn(s: *mut c_void, error: *mut c_int) -> u64;
type PaSimpleFree = unsafe extern "C" fn(s: *mut c_void);
type PaStrError = unsafe extern "C" fn(error: c_int) -> *const c_char;

struct Fns {
    new: PaSimpleNew,
    write: PaSimpleWrite,
    flush: PaSimpleFlush,
    latency: PaSimpleGetLatency,
    free: PaSimpleFree,
    strerror: Option<PaStrError>,
}

pub struct PulseSink {
    _library: Library,
    fns: Fns,
    handle: *mut c_void,
    device: Option<String>,
}

// The sink is owned by the audio output thread and never shared.
unsafe impl Send for PulseSink {}

impl PulseSink {
    pub fn open(device: Option<&str>) -> Result<Self> {
        let library = unsafe {
            Library::new("libpulse-simple.so.0")
                .or_else(|_| Library::new("libpulse-simple.so"))
                .map_err(|e| anyhow!("PulseAudio client library not found: {e}"))?
        };

        let fns = unsafe {
            let new = *library
                .get::<PaSimpleNew>(b"pa_simple_new\0")
                .map_err(|e| anyhow!("pa_simple_new missing: {e}"))?;
            let write = *library
                .get::<PaSimpleWrite>(b"pa_simple_write\0")
                .map_err(|e| anyhow!("pa_simple_write missing: {e}"))?;
            let flush = *library
                .get::<PaSimpleFlush>(b"pa_simple_flush\0")
                .map_err(|e| anyhow!("pa_simple_flush missing: {e}"))?;
            let latency = *library
                .get::<PaSimpleGetLatency>(b"pa_simple_get_latency\0")
                .map_err(|e| anyhow!("pa_simple_get_latency missing: {e}"))?;
            let free = *library
                .get::<PaSimpleFree>(b"pa_simple_free\0")
                .map_err(|e| anyhow!("pa_simple_free missing: {e}"))?;
            let strerror = library
                .get::<PaStrError>(b"pa_strerror\0")
                .ok()
                .map(|symbol| *symbol);
            Fns {
                new,
                write,
                flush,
                latency,
                free,
                strerror,
            }
        };

        let name = CString::new("VMP").unwrap();
        let stream_name = CString::new("Playback").unwrap();
        let device_c = device.and_then(|d| CString::new(d).ok());
        let spec = PaSampleSpec {
            format: PA_SAMPLE_FLOAT32LE,
            rate: 48_000,
            channels: 2,
        };
        // Keep the server-side buffer modest (~200 ms) so seeking feels responsive.
        let attr = PaBufferAttr {
            maxlength: u32::MAX,
            tlength: 76_800,
            prebuf: u32::MAX,
            minreq: 3_840,
            fragsize: u32::MAX,
        };

        let mut error: c_int = 0;
        let handle = unsafe {
            (fns.new)(
                ptr::null(),
                name.as_ptr(),
                PA_STREAM_PLAYBACK,
                device_c.as_ref().map_or(ptr::null(), |d| d.as_ptr()),
                stream_name.as_ptr(),
                &spec,
                ptr::null(),
                &attr,
                &mut error,
            )
        };

        if handle.is_null() {
            let message = unsafe { Self::error_string(&fns, error) };
            return Err(anyhow!("could not open PulseAudio stream: {message}"));
        }

        log::info!(
            "audio output ready (PulseAudio{}), 48000 Hz stereo float",
            device.map(|d| format!(", device {d}")).unwrap_or_default()
        );

        Ok(Self {
            _library: library,
            fns,
            handle,
            device: device.map(str::to_string),
        })
    }

    pub fn device(&self) -> Option<&str> {
        self.device.as_deref()
    }

    /// Writes interleaved stereo f32 samples. Blocks until the server accepts them.
    pub fn write(&mut self, samples: &[f32]) -> Result<()> {
        if samples.is_empty() {
            return Ok(());
        }
        let bytes = std::mem::size_of_val(samples);
        let mut error: c_int = 0;
        let rc = unsafe {
            (self.fns.write)(
                self.handle,
                samples.as_ptr() as *const c_void,
                bytes,
                &mut error,
            )
        };
        if rc < 0 {
            let message = unsafe { Self::error_string(&self.fns, error) };
            return Err(anyhow!("PulseAudio write failed: {message}"));
        }
        Ok(())
    }

    pub fn flush(&mut self) -> Result<()> {
        let mut error: c_int = 0;
        let rc = unsafe { (self.fns.flush)(self.handle, &mut error) };
        if rc < 0 {
            let message = unsafe { Self::error_string(&self.fns, error) };
            return Err(anyhow!("PulseAudio flush failed: {message}"));
        }
        Ok(())
    }

    /// Server-reported latency in seconds.
    pub fn latency_secs(&mut self) -> f64 {
        let mut error: c_int = 0;
        let usec = unsafe { (self.fns.latency)(self.handle, &mut error) };
        if error != 0 {
            0.0
        } else {
            usec as f64 / PA_USEC_PER_SEC as f64
        }
    }

    unsafe fn error_string(fns: &Fns, code: c_int) -> String {
        if let Some(strerror) = fns.strerror {
            let ptr = unsafe { strerror(code) };
            if !ptr.is_null() {
                return unsafe { CStr::from_ptr(ptr) }
                    .to_string_lossy()
                    .into_owned();
            }
        }
        format!("error {code}")
    }
}

impl Drop for PulseSink {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { (self.fns.free)(self.handle) };
            self.handle = ptr::null_mut();
        }
    }
}
