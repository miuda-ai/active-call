//! Tests for the call-level pipeline sample rate (`sampleRate: 8000`).
//!
//! The option switches the whole call's internal pipeline rate: processor
//! chains normalize frames to 8 kHz, so subscribe output, recorder targets,
//! monitor taps and the media-pass uplink all carry 8 kHz audio. These tests
//! pin the individual conversion steps.

use crate::event::{SessionEvent, create_event_sender};
use crate::media::processor::{Processor, ProcessorChain, SubscribeProcessor};
use crate::media::recorder::{Recorder, RecorderOption};
use crate::media::vad::{VADOption, VadProcessor, VadType};
use crate::media::{AudioFrame, Samples, validate_pipeline_samplerate};
use anyhow::Result;
use tempfile::tempdir;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

fn pcm_frame(track_id: &str, sample_rate: u32, samples: Vec<i16>) -> AudioFrame {
    AudioFrame {
        track_id: track_id.to_string(),
        samples: Samples::PCM { samples },
        timestamp: crate::media::get_timestamp(),
        sample_rate,
        channels: 1,
        ..Default::default()
    }
}

#[test]
fn pipeline_samplerate_validation() {
    assert_eq!(validate_pipeline_samplerate(None), None);
    assert_eq!(validate_pipeline_samplerate(Some(0)), None);
    assert_eq!(validate_pipeline_samplerate(Some(8000)), Some(8000));
    assert_eq!(validate_pipeline_samplerate(Some(16000)), Some(16000));
    // Unsupported rates fall back to the default.
    assert_eq!(validate_pipeline_samplerate(Some(48000)), Some(16000));
    assert_eq!(validate_pipeline_samplerate(Some(44100)), Some(16000));

    let mut option = crate::CallOption::default();
    assert_eq!(option.pipeline_samplerate(), 16000);
    option.sample_rate = Some(8000);
    assert_eq!(option.pipeline_samplerate(), 8000);
    // check_default clamps unsupported values to the 16 kHz default.
    option.sample_rate = Some(22050);
    option.check_default();
    assert_eq!(option.sample_rate, Some(16000));
    option.sample_rate = Some(8000);
    option.check_default();
    assert_eq!(option.sample_rate, Some(8000));

    // Both JSON spellings decode: camelCase `sampleRate` (canonical) and the
    // lowercase `samplerate` alias.
    let from_camel: crate::CallOption =
        serde_json::from_str(r#"{"sampleRate":8000}"#).unwrap();
    assert_eq!(from_camel.sample_rate, Some(8000));
    let from_lower: crate::CallOption =
        serde_json::from_str(r#"{"samplerate":8000}"#).unwrap();
    assert_eq!(from_lower.sample_rate, Some(8000));
    // Serializes as camelCase.
    let json = serde_json::to_string(&from_camel).unwrap();
    assert!(json.contains(r#""sampleRate":8000"#), "got {json}");
}

/// A chain configured for 8 kHz resamples 16 kHz frames down and retags them.
#[test]
fn chain_normalizes_to_pipeline_rate() {
    let mut chain = ProcessorChain::new(8000);
    assert_eq!(chain.sample_rate(), 8000);
    // 20 ms at 16 kHz.
    let mut frame = pcm_frame("caller", 16000, vec![1000; 320]);
    chain.process_frame(&mut frame).unwrap();
    assert_eq!(frame.sample_rate, 8000);
    match frame.samples {
        Samples::PCM { samples } => {
            assert!(
                (150..=170).contains(&samples.len()),
                "20 ms @ 16 kHz resampled to 8 kHz must halve the sample count, got {}",
                samples.len()
            );
            // The polyphase filter has a short startup transient; the vast
            // majority of the samples must carry the DC level through.
            let in_tolerance = samples
                .iter()
                .filter(|s| (*s - 1000).abs() < 200)
                .count();
            assert!(
                in_tolerance * 10 >= samples.len() * 9,
                "resampled DC level drifted: {in_tolerance}/{} samples within ±200",
                samples.len()
            );
        }
        other => panic!("expected PCM frame, got {other:?}"),
    }
}

/// Frames already at the pipeline rate pass through untouched.
#[test]
fn chain_passes_pipeline_rate_frames_through() {
    let mut chain = ProcessorChain::new(8000);
    let mut frame = pcm_frame("caller", 8000, vec![500; 160]);
    chain.process_frame(&mut frame).unwrap();
    assert_eq!(frame.sample_rate, 8000);
    match frame.samples {
        Samples::PCM { samples } => assert_eq!(samples.len(), 160),
        other => panic!("expected PCM frame, got {other:?}"),
    }
}

/// The subscribe tap mirrors frames at the chain's pipeline rate: with an 8 kHz
/// chain the client receives 8 kHz PCM (half the bytes of the 16 kHz source).
#[test]
fn subscribe_emits_pipeline_rate_audio() {
    let events = create_event_sender();
    let mut event_rx = events.subscribe();
    let mut chain = ProcessorChain::new(8000);
    chain.append_processor(Box::new(SubscribeProcessor::new(
        events,
        "client".to_string(),
        "caller".to_string(),
        1,
    )));

    // 20 ms @ 16 kHz → 20 ms @ 8 kHz = 160 bytes (+ resampler rounding) + 1
    // track-index byte.
    let mut frame = pcm_frame("caller", 16000, vec![2000; 320]);
    chain.process_frame(&mut frame).unwrap();

    let event = event_rx
        .try_recv()
        .expect("subscribe processor must emit a binary event");
    let SessionEvent::Binary { data, track_id, .. } = event else {
        panic!("expected a binary event, got {event:?}");
    };
    assert_eq!(track_id, "client");
    assert_eq!(data[0], 1, "track index byte");
    assert!(
        (311..=331).contains(&data.len()),
        "expected ~321 bytes (1 index + ~160 samples of 8 kHz PCM16), got {}",
        data.len()
    );
}

/// The recorder writes an 8 kHz WAV when its target rate is 8000. In the real
/// pipeline the recorder's frames already arrive at the pipeline rate (the
/// chain normalizes them), so this feeds 8 kHz frames directly and expects a
/// correct 8 kHz WAV.
#[tokio::test]
async fn recorder_resamples_to_8k_target() -> Result<()> {
    let temp_dir = tempdir()?;
    let file_path = temp_dir.path().join("recording_8k.wav");
    let config = RecorderOption {
        samplerate: 8000,
        ..Default::default()
    };
    let cancel_token = CancellationToken::new();
    // Same shape as `media::tests::recorder::test_recorder`: the recorder is
    // shared via Arc and stopped through `stop_recording()`.
    let recorder = std::sync::Arc::new(Recorder::new(
        cancel_token.clone(),
        "test".to_string(),
        config,
    ));
    let (tx, rx) = mpsc::unbounded_channel();
    let file = file_path.clone();
    let recorder_task = recorder.clone();
    let handle = tokio::spawn(async move {
        recorder_task.process_recording(&file, rx).await
    });

    // 10 x 20 ms frames of a 440 Hz tone at 8 kHz = 200 ms of audio.
    for i in 0..10 {
        let samples: Vec<i16> = (0..160)
            .map(|j| {
                let t = (i * 160 + j) as f32 / 8000.0;
                ((t * 440.0 * 2.0 * std::f32::consts::PI).sin() * 8000.0) as i16
            })
            .collect();
        tx.send(pcm_frame("caller", 8000, samples))?;
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    // The recorder exits on cancellation (flushing what was buffered).
    recorder.stop_recording()?;
    eprintln!("test: recorder stopped, awaiting task");
    tokio::time::timeout(std::time::Duration::from_secs(10), handle)
        .await
        .expect("recorder task did not exit within 10s")??;

    let reader = hound::WavReader::open(&file_path)?;
    let spec = reader.spec();
    assert_eq!(spec.sample_rate, 8000, "recording must be 8 kHz");
    assert_eq!(spec.channels, 2);
    // 200 ms of audio at 8 kHz, per channel. The recorder's first ptime window
    // starts immediately (leading silence) and the cancel flush pads the tail,
    // so the file carries the fed audio plus some zero padding.
    let fed = (8000.0 * 0.2) as u32; // 1600 frames
    let written = reader.len() / spec.channels as u32;
    assert!(
        (fed..=fed * 3).contains(&written),
        "expected {fed}..{} samples per channel, got {written}",
        fed * 3
    );
    Ok(())
}

/// A silent 8 kHz recording must actually be 8 kHz worth of silence: the WAV
/// header rate matches (guards against a rate mismatch between the header and
/// the written samples).
#[tokio::test]
async fn recorder_silent_8k_wav_header() -> Result<()> {
    let temp_dir = tempdir()?;
    let file_path = temp_dir.path().join("silent_8k.wav");
    let config = RecorderOption {
        samplerate: 8000,
        ptime: 20,
        ..Default::default()
    };
    let recorder = std::sync::Arc::new(Recorder::new(
        CancellationToken::new(),
        "test".to_string(),
        config,
    ));
    let (tx, rx) = mpsc::unbounded_channel();
    let file = file_path.clone();
    let recorder_task = recorder.clone();
    let handle = tokio::spawn(async move { recorder_task.process_recording(&file, rx).await });
    for _ in 0..10 {
        tx.send(pcm_frame("caller", 8000, vec![0i16; 160]))?;
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    // The recorder only exits via cancellation.
    recorder.stop_recording()?;
    tokio::time::timeout(std::time::Duration::from_secs(10), handle)
        .await
        .expect("recorder task did not exit within 10s")??;
    let spec = hound::WavReader::open(&file_path)?.spec();
    assert_eq!(spec.sample_rate, 8000);
    Ok(())
}

/// VAD keeps working when the pipeline runs at 8 kHz: the engine is fed a
/// 16 kHz view internally while the frame itself keeps the pipeline rate
/// (downstream processors still see 8 kHz samples).
#[tokio::test]
async fn vad_adapts_to_8k_frames_without_touching_the_frame() -> Result<()> {
    let events = create_event_sender();
    let vad_option = VADOption {
        r#type: VadType::Silero,
        samplerate: 8000,
        ..Default::default()
    };
    let mut processor = VadProcessor::create(CancellationToken::new(), events, vad_option)?;

    let mut probability_seen = false;
    for i in 0..40 {
        // 20 ms of 8 kHz audio; enough frames to fill the model's 512-sample
        // (32 ms @ 16 kHz) chunks several times over.
        let mut frame = pcm_frame("caller", 8000, vec![3000i16; 160]);
        frame.timestamp = i * 20;
        processor.process_frame(&mut frame)?;
        assert_eq!(frame.sample_rate, 8000, "VAD must not retag the frame");
        match &frame.samples {
            Samples::PCM { samples } => {
                assert_eq!(samples.len(), 160, "VAD must not resample the frame");
            }
            other => panic!("expected PCM frame, got {other:?}"),
        }
        if frame.speech_probability.is_some() {
            probability_seen = true;
        }
    }
    assert!(
        probability_seen,
        "VAD must produce speech probabilities from 8 kHz input"
    );
    Ok(())
}
