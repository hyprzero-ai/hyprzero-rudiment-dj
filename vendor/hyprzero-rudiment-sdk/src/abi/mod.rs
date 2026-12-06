//! Experimental trusted native DSP ABI, not a published Rudiments standard.
//!
//! Only C-layout numbers, pointers and function tables cross this boundary.
//! No Rust ownership, strings, trait objects, JSON, device or UI objects cross it.
//! Entry/describe/create/prepare/destroy are non-realtime. Instances may move between
//! threads but all calls on an instance are exclusive and serialized. Stateless
//! entry/describe/create calls must be safe concurrently for different instances.
//! Nothing may unwind across this ABI. A native fault can terminate the host:
//! validation and a C ABI are NOT a sandbox or a crash-containment boundary.
//!
//! Sources are immutable host-owned PCM OR bounded host frame readers, retained
//! from create until destroy returns. Streaming readers only access prepared
//! pages: no decode, waits, I/O or callback allocation. PENDING means no sample
//! available yet; END means EOF, not failure. Plugins must distinguish these.
//! Process buffers/events/observations are borrowed only for that call. Process
//! must not allocate, free, block, log, do I/O, open devices or retain call data.
//! The caller checks lengths, bounds, finite PCM and continuous device time.
//! Creation/preparation have no device-clock origin. The first valid successful
//! process call binds an instance to its absolute device frame; subsequent calls
//! must be contiguous. Pause, seek, prepare and STOP_ALL never unbind that clock.
//! Activation time belongs to the host's graph plan, not resource preparation.
//! Arrangement time is merely an observation; independent players ignore its
//! pause/seek. Sample-rate/block-capacity changes require a new stopped instance.
//! Any process failure quarantines that instance; no automatic retry/restart.
//! Destroy (off the realtime callback) releases it before its library or PCM.
//!
//! Identity is runtime epoch + instance, not persistent project data. Sources
//! contain no paths; authorization/decoding remains the host owner's job.
//! All numeric reserved fields are zero; unknown versions/features are rejected.
use core::ffi::c_void;
mod meters;
pub use meters::*;

pub const ABI: u32 = 6;
pub const ENTRY: &[u8] = b"ferment_dsp_entry_v6\0";
/// Maximum bounded preparation work units per exclusive call. A unit is defined
/// by the processor (the common stretch consumer uses one 128-frame quantum).
/// No unit may wait for external data. This is not a realtime time guarantee.
pub const MAX_PREPARE_WORK: u32 = 64;
pub const PREPARED: u32 = 0;
pub const PREPARE_WORK: u32 = 1;
pub const PREPARE_SOURCE: u32 = 2;
pub const MAX_TYPES: u32 = 64;
pub const MAX_CHANNELS: u32 = 16;
pub const MAX_SOURCES: u32 = 8;
pub const MAX_PARAMETERS: u32 = 256;
pub const MAX_FRAMES: u32 = 4096;
pub const MAX_EVENTS: u32 = 256;
/// Upper bound per instance across all retained source samples (128 MiB).
pub const MAX_SOURCE_SAMPLES: usize = 32 * 1024 * 1024;

pub type Status = u32;
pub const OK: Status = 0;
pub const INVALID: Status = 1;
pub const UNSUPPORTED: Status = 2;
pub const FAILED: Status = 3;
pub const PENDING: Status = 4;
pub const END: Status = 5;

/// Hard stop ignores audio inputs and every event, emits silence and pauses
/// players without resetting their heads/cues/parameters. Clears signal-derived
/// history so no pre-stop effect tail can reappear. This flag is sent to EVERY
/// processor by the owner; input-history retirement is a separate operation.
pub const STOP_ALL: u32 = 1;
/// Descriptor flag: this processor supports the common independent-head events.
pub const HAS_TRANSPORT: u32 = 1;
/// Accepts sources with a non-null read_frame function instead of resident PCM.
pub const HAS_STREAMING_SOURCES: u32 = 2;
/// Accepts sample-offset note events. Independent of HAS_TRANSPORT: a synth
/// receives notes from its graph input, not an independently playing head.
/// Additive ABI 6 capability; a host must never send these events without it.
pub const HAS_NOTES: u32 = 4;
/// Accepts ALL_NOTES_CHOKE in addition to HAS_NOTES. Additive ABI 6 capability:
/// older instruments may accept normal notes but cannot be a choke destination.
pub const HAS_NOTE_CHOKE: u32 = 8;
/// Accepts input-only NOTE_PULSE, generating its own paired note identity and
/// release on device sample time. Requires HAS_NOTES, not HAS_TRANSPORT.
pub const HAS_NOTE_PULSE: u32 = 16;
/// Supports transient, named module actions. Descriptor.reserved is their count.
pub const HAS_ACTIONS: u32 = 32;
pub const MAX_ACTIONS: u32 = 128;
pub const UNKNOWN_SOURCE_FRAMES: u64 = u64::MAX;
pub const PLAY: u32 = 1;
pub const PAUSE: u32 = 2;
pub const SEEK: u32 = 3;
pub const LOOP: u32 = 4;
pub const CLEAR_LOOP: u32 = 5;
pub const PARAMETER: u32 = 6;
/// index = MIDI channel 0..15, a = nonzero note identity, b = pitch 0..127,
/// value = normalized velocity (0, 1]. Equal-offset order belongs to the caller.
pub const NOTE_ON: u32 = 7;
/// Same identity/channel/pitch as NOTE_ON, value = release velocity [0, 1].
pub const NOTE_OFF: u32 = 8;
/// Release every sounding note. All payload fields are zero. Unlike STOP_ALL,
/// this permits normal release tails and does not stop a source transport.
pub const ALL_NOTES_OFF: u32 = 9;
/// Immediately silence every note, including one-shots and released voices.
/// All payload fields are zero. Does not reset FX/history or stop transport.
pub const ALL_NOTES_CHOKE: u32 = 10;
/// Trigger a bounded note: a = duration in render samples, b = pitch 0..127,
/// index = MIDI channel 0..15, value = velocity (0, 1]. Not a routed output;
/// the accepting processor emits ordinary NOTE_ON/OFF with its own identity.
/// Pause does not freeze the duration. STOP_ALL cancels the pending release.
pub const NOTE_PULSE: u32 = 11;
/// A one-shot packet addressed by manifest action index. a is the phase,
/// value is normalized x, and f64::from_bits(b) is normalized y.
pub const ACTION: u32 = 12;
pub const ACTION_TRIGGER: u64 = 0;
pub const ACTION_DOWN: u64 = 1;
pub const ACTION_MOVE: u64 = 2;
pub const ACTION_UP: u64 = 3;
pub const ACTION_CANCEL: u64 = 4;
/// Ten seconds at the highest supported device sample rate.
pub const MAX_NOTE_PULSE_FRAMES: u64 = 1_920_000;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Identity {
    pub epoch: u64,
    pub instance: u64,
}

/// Creation/preparation format, deliberately independent of activation time.
/// A fresh instance binds its device clock only on successful processing.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub identity: Identity,
    pub sample_rate: u32,
    pub max_frames: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Descriptor {
    /// NUL-terminated ASCII stable type ID; trailing bytes must be zero.
    pub id: [u8; 64],
    /// Fixed interleaved channel layout for this experimental ABI version.
    pub inputs: u32,
    pub outputs: u32,
    pub sources: u32,
    pub parameters: u32,
    pub flags: u32,
    /// Action count with HAS_ACTIONS. Zero for processors without actions.
    pub reserved: u32,
}

impl Descriptor {
    /// Declare the number of named actions, in the module manifest's order.
    /// The host validates the count (at most MAX_ACTIONS) before activation.
    pub const fn with_actions(mut self, count: u32) -> Self {
        self.flags &= !HAS_ACTIONS;
        if count > 0 {
            self.flags |= HAS_ACTIONS;
        }
        self.reserved = count;
        self
    }
}

impl Default for Descriptor {
    fn default() -> Self {
        Self {
            id: [0; 64],
            inputs: 0,
            outputs: 0,
            sources: 0,
            parameters: 0,
            flags: 0,
            reserved: 0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Source {
    pub samples: *const f32,
    pub frames: u64,
    pub channels: u32,
    pub sample_rate: u32,
    /// Resident: both fields null. Streaming: samples null, frames UNKNOWN;
    /// reader and function valid until destroy. Called within process/prepare.
    pub reader: *const c_void,
    pub read_frame: Option<ReadFrame>,
}

/// Read one absolute interleaved frame into caller-owned nonoverlapping output
/// of exactly Source.channels samples. OK writes finite samples. PENDING/END/
/// FAILED write zero. Bounded nonblocking host code; must not unwind or retain
/// output. No ownership crosses this function table. Positions <= i64::MAX.
pub type ReadFrame = unsafe extern "C" fn(
    reader: *const c_void,
    frame: u64,
    output: *mut f32,
    channels: u32,
) -> Status;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Event {
    /// Sample offset in this block. Equal offsets retain caller order.
    pub offset: u32,
    pub kind: u32,
    pub index: u32,
    pub reserved: u32,
    /// SEEK: a = frame; LOOP: half-open a..b; NOTE_ON/OFF: a = nonzero note
    /// identity, b = pitch 0..127. NOTE_PULSE: a = duration, b = pitch.
    /// Otherwise both fields are zero.
    pub a: u64,
    pub b: u64,
    /// PARAMETER: finite processor-specific value. NOTE_ON/OFF: normalized
    /// attack/release velocity. NOTE_PULSE: attack velocity. Otherwise zero.
    pub value: f64,
}

/// A decoded live input. Position is normalized to the emitting control.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActionInput {
    pub index: u32,
    /// One of ACTION_TRIGGER, ACTION_DOWN, ACTION_MOVE, ACTION_UP or ACTION_CANCEL.
    pub phase: u64,
    pub position: [f64; 2],
}

impl Event {
    /// Decode a bounded action packet without allocation in the process callback.
    pub fn action(&self) -> Option<ActionInput> {
        let position = [self.value, f64::from_bits(self.b)];
        (self.kind == ACTION
            && self.reserved == 0
            && self.index < MAX_ACTIONS
            && self.a <= ACTION_CANCEL
            && position.iter().all(|v| (0. ..=1.).contains(v)))
        .then_some(ActionInput {
            index: self.index,
            phase: self.a,
            position,
        })
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Context {
    pub identity: Identity,
    pub device_frame: u64,
    pub project_frame: u64,
    pub frames: u32,
    pub project_playing: u32,
    pub flags: u32,
    pub reserved: u32,
}

#[repr(C)]
pub struct Block {
    pub context: Context,
    pub inputs: *const f32,
    pub input_samples: u32,
    pub outputs: *mut f32,
    pub output_samples: u32,
    pub events: *const Event,
    pub event_count: u32,
}

/// Runtime read-back after rendering, never an authored document update.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Observation {
    /// Source cursor corresponding to emitted output (before device buffering),
    /// NOT a speculative read cursor. A source processor must account for its
    /// time map, including pre-roll/rate/loops. Do not subtract output_latency
    /// again. Non-source effects have no meaningful source position.
    pub position: u64,
    pub playing: u32,
    /// 0/1: playback is requested, but source/DSP preparation is incomplete. Runtime
    /// read-back only, never authored state. A paused/stopped head is not buffering.
    pub buffering: u32,
    /// Required source-domain history/lookahead, not output latency. No device
    /// or graph-wide latency compensation is implied by this observation.
    pub source_lookahead: u32,
    /// Algorithmic output delay in device frames, bounded by one second. This
    /// is runtime read-back, not authored state or a measured device latency.
    pub output_latency: u32,
    /// PREPARED / PREPARE_WORK / PREPARE_SOURCE. Runtime readiness, independent
    /// of playing. A stopped instance may need preparation without buffering.
    pub preparation: u32,
    pub reserved: u32,
}

pub type Describe = unsafe extern "C" fn(index: u32, out: *mut Descriptor) -> Status;
/// On any status, a non-null returned handle is owned and destroyable by host.
/// On success it is non-null and initially stopped. Source PCM may be retained,
/// but config/source descriptors themselves are only borrowed during this call.
pub type Create = unsafe extern "C" fn(
    index: u32,
    config: *const Config,
    sources: *const Source,
    source_count: u32,
    out: *mut *mut c_void,
) -> Status;
pub type Process = unsafe extern "C" fn(
    handle: *mut c_void,
    block: *const Block,
    observation: *mut Observation,
) -> Status;
/// Exclusive stopped-instance work, off the audio callback. Does not change
/// device time or transport position except explicit SEEK/LOOP events. Events
/// have offset zero and may only configure parameters/seek/loops, never PLAY.
/// Apply events once; retries pass an empty slice. OK means a valid observation,
/// whose preparation field distinguishes ready, more work and missing source.
/// The host retains resources and checks authority before AND after this call.
/// At most work units are processed (1..=MAX_PREPARE_WORK); no I/O/waits/JSON,
/// no retained event pointers. Calling on an active instance is invalid.
pub type Prepare = unsafe extern "C" fn(
    handle: *mut c_void,
    events: *const Event,
    event_count: u32,
    work: u32,
    observation: *mut Observation,
) -> Status;
/// Discard signal-derived history dependent on the named input channels before
/// any later process call. Mask is nonzero, with only bits < Descriptor.inputs.
/// Includes delay/filter/analysis/envelope/feedback state and pending output
/// derived from those inputs. A shared nonlinear history must be cleared as a
/// whole when its contributors cannot be separated. Independent input histories
/// may be preserved. Host conservatively propagates this to ALL output channels.
///
/// Preserve current parameter values, targets/ramps, source heads, playback,
/// cues/loops and the bound device clock. Do not consume or replay events. This
/// is NOT Pause/Stop/prepare: ordinary zero input may still produce natural tails.
/// Called exclusively, before process or after a revoked quantum is suppressed;
/// no frames elapse. No allocation/free, wait, I/O, logging or retained arguments.
/// OK means the dependent history is gone. Any other status is terminal: host
/// quarantines the instance rather than retrying or allowing its old tail.
pub type RetireInputs = unsafe extern "C" fn(handle: *mut c_void, channels: u32) -> Status;
pub type Destroy = unsafe extern "C" fn(handle: *mut c_void);

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Api {
    pub abi: u32,
    pub type_count: u32,
    pub describe: Option<Describe>,
    pub create: Option<Create>,
    pub process: Option<Process>,
    pub prepare: Option<Prepare>,
    /// Mandatory in ABI 6, also for inputless/stateless types (reject invalid masks).
    pub retire_inputs: Option<RetireInputs>,
    pub destroy: Option<Destroy>,
}

/// Entry must check BOTH requested version and table size before writing out.
/// Failure writes nothing. Host zero-initializes its own table before the call.
pub type Entry = unsafe extern "C" fn(version: u32, table_size: u32, out: *mut Api) -> Status;

mod services;
pub use services::*;
mod stretch;
pub use stretch::*;
