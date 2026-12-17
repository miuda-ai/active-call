use serde::{Deserialize, Serialize};

pub mod agc;
pub mod ambiance;
pub mod asr_processor;
pub mod cache;
pub mod denoiser;
pub mod dtmf;
pub mod engine;
pub mod inactivity;
pub mod loader;
pub mod monitor;
pub mod negotiate;
pub mod processor;
pub mod realtime_processor;
pub mod recorder;
#[cfg(feature = "ringback-detection")]
pub mod ringback_detection;
pub mod stream;
#[cfg(test)]
mod tests;
pub mod track;
pub mod vad;
pub mod volume_control;
pub use audio_codec::PcmBuf;
pub use audio_codec::Sample;
pub const INTERNAL_SAMPLERATE: u32 = 16000;
/// The 8 kHz pipeline rate selectable per call via `CallOption::samplerate`.
pub const PIPELINE_SAMPLERATE_8K: u32 = 8000;

/// Validate a caller-supplied pipeline sample rate. Only 8 kHz and the
/// default 16 kHz are supported; anything else is clamped to the default with
/// a warning. Returns `None` for `None` (unspecified).
pub fn validate_pipeline_samplerate(rate: Option<u32>) -> Option<u32> {
    match rate {
        None | Some(0) => None,
        Some(8000) | Some(16000) => rate,
        Some(other) => {
            tracing::warn!(
                requested = other,
                fallback = INTERNAL_SAMPLERATE,
                "unsupported call samplerate, falling back to {}",
                INTERNAL_SAMPLERATE
            );
            Some(INTERNAL_SAMPLERATE)
        }
    }
}
pub type TrackId = String;
pub type PayloadBuf = Vec<u8>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Samples {
    PCM {
        samples: PcmBuf,
    },
    RTP {
        sequence_number: u16,
        payload_type: u8,
        payload: PayloadBuf,
    },
    /// Transport-agnostic DTMF event update (RFC 4733 semantics). Emitted once
    /// per ptime while a digit is held; `duration_ms` is cumulative since the
    /// event started, `end` marks the final update. RTP tracks map it to the
    /// negotiated telephone-event payload type and clock.
    Dtmf {
        event: u8,
        duration_ms: u32,
        end: bool,
    },
    Empty,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourcePacket {
    pub sequence_number: u16,
    pub payload_type: u8,
    pub payload: PayloadBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioFrame {
    pub track_id: TrackId,
    pub samples: Samples,
    pub src_packet: Option<SourcePacket>,
    pub timestamp: u64,
    pub sample_rate: u32,
    pub channels: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speech_probability: Option<f32>,
}

impl Samples {
    pub fn payload_type(&self) -> Option<u8> {
        match self {
            Samples::RTP { payload_type, .. } => Some(*payload_type),
            _ => None,
        }
    }
}

// get timestamp in milliseconds
pub fn get_timestamp() -> u64 {
    let now = std::time::SystemTime::now();
    now.duration_since(std::time::UNIX_EPOCH)
        .expect("Time went backwards")
        .as_millis() as u64
}
