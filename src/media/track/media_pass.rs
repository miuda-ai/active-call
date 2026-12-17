use crate::{
    event::{EventSender, SessionEvent},
    media::AudioFrame,
    media::Samples,
    media::TrackId,
    media::{
        processor::{Processor, ProcessorChain},
        track::{Track, TrackConfig, TrackPacketSender},
    },
};
use anyhow::Result;
use async_trait::async_trait;
use audio_codec::{BoxedResampler, bytes_to_samples, samples_to_bytes};
use bytes::BytesMut;
use futures::{SinkExt, Stream, StreamExt, stream::SplitSink};
use serde::{Deserialize, Serialize};
use std::{
    pin::Pin,
    sync::Arc,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
use tokio::{net::TcpStream, sync::Mutex};
use tokio_stream::wrappers::UnboundedReceiverStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, tungstenite::Message};
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};

use super::websocket::WebsocketBytesReceiver;

type WsConn = WebSocketStream<MaybeTlsStream<TcpStream>>;
type WsSink = SplitSink<WsConn, Message>;

#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MediaPassOption {
    /// Websocket URL to dial, e.g. `ws://localhost:8080/`. Optional when
    /// `use_control_ws` is true (the call's own control websocket is used and
    /// no outbound connection is opened).
    #[serde(default)]
    url: Option<String>,
    /// Reuse the call's existing control websocket instead of dialing `url`.
    ///
    /// Only meaningful for call types that have a control websocket carrying
    /// binary audio, i.e. `/call/sip` (and `/call` for inbound SIP attach).
    /// In this mode binary frames from the client are treated exactly like the
    /// media-pass downlink (buffered, then emitted once per `ptime`), and the
    /// call's agent-side audio is emitted back to the client as binary frames
    /// on the same websocket (chunked to `packet_size`). No second websocket
    /// connection is created.
    #[serde(default)]
    use_control_ws: Option<bool>,
    input_sample_rate: u32,  // sample rate of audio receiving from websocket
    output_sample_rate: u32, // sample rate of audio sending to websocket server
    /// Size in bytes of each binary frame sent to the websocket server (uplink
    /// send buffer). Defaults to [`DEFAULT_BUFFER_MS`] worth of audio at
    /// `output_sample_rate`.
    packet_size: Option<u32>,
    /// Fixed interval in milliseconds at which buffered websocket audio is
    /// re-emitted towards the call. Since one frame becomes one RTP packet this
    /// is also the downlink packet duration. Defaults to [`DEFAULT_PTIME_MS`];
    /// longer explicit values are clamped to [`MAX_PTIME_MS`]. `Some(0)`
    /// disables buffering and emits every websocket message as it arrives.
    ptime: Option<u32>,
}

/// Default uplink chunking window, in milliseconds: when the caller does not
/// specify `packet_size`, each binary frame sent to the websocket server
/// carries this much audio.
pub const DEFAULT_BUFFER_MS: u32 = 100;

/// Default downlink emit period, in milliseconds, used when the caller does not
/// specify `ptime`. This doubles as the RTP packet duration, so it follows the
/// 20 ms voice-packet norm; a 100 ms window made every call send 100 ms of
/// audio per RTP packet, which starves the far end's jitter buffer.
pub const DEFAULT_PTIME_MS: u32 = 20;

/// Upper bound applied to an explicit `ptime`. Each tick becomes a single RTP
/// packet, so longer frames reach the peer as bursts with a long gap between
/// them and underrun its jitter buffer.
pub const MAX_PTIME_MS: u32 = 40;

/// Bytes of 16-bit mono PCM covering [`DEFAULT_BUFFER_MS`] at `sample_rate`.
///
/// `sample_rate` samples/s * 0.1 s * 2 bytes/sample == `sample_rate / 5`.
fn default_buffer_bytes(sample_rate: u32) -> u32 {
    (sample_rate / 5).max(1)
}

#[cfg(test)]
mod default_buffer_tests {
    use super::*;

    #[test]
    fn default_buffer_is_100ms_of_pcm16_mono() {
        // 100 ms == sample_rate / 10 samples * 2 bytes.
        assert_eq!(default_buffer_bytes(8000), 1600);
        assert_eq!(default_buffer_bytes(16000), 3200);
        assert_eq!(default_buffer_bytes(48000), 9600);
        // Never zero, even for a degenerate rate.
        assert_eq!(default_buffer_bytes(0), 1);
    }

    #[test]
    fn explicit_packet_size_wins_and_zero_falls_back() {
        let opt = MediaPassOption::new("ws://x".into(), 16000, 16000, Some(640), Some(20));
        let track = MediaPassTrack::new("s".into(), 0, "t".into(), CancellationToken::new(), opt);
        assert_eq!(track.packet_size, 640);
        assert_eq!(track.config.ptime, Duration::from_millis(20));

        let opt = MediaPassOption::new("ws://x".into(), 16000, 16000, Some(0), None);
        let track = MediaPassTrack::new("s".into(), 0, "t".into(), CancellationToken::new(), opt);
        assert_eq!(
            track.packet_size, 3200,
            "0 falls back to the 100ms uplink default"
        );
        assert_eq!(
            track.config.ptime,
            Duration::from_millis(DEFAULT_PTIME_MS as u64)
        );
    }

    #[test]
    fn default_packet_size_tracks_output_sample_rate() {
        let opt = MediaPassOption::new("ws://x".into(), 8000, 8000, None, None);
        let track = MediaPassTrack::new("s".into(), 0, "t".into(), CancellationToken::new(), opt);
        assert_eq!(track.packet_size, 1600);
        assert_eq!(
            track.config.ptime,
            Duration::from_millis(DEFAULT_PTIME_MS as u64)
        );
    }

    #[test]
    fn downlink_defaults_to_a_20ms_rtp_period() {
        // The production shape: caller only sets the uplink packet size.
        let opt = MediaPassOption::new("ws://x".into(), 16000, 16000, Some(2560), None);
        let track = MediaPassTrack::new("s".into(), 0, "t".into(), CancellationToken::new(), opt);
        assert_eq!(track.config.ptime, Duration::from_millis(20));
        assert_eq!(
            track.config.samplerate * track.config.ptime.as_millis() as u32 / 500,
            640,
            "20 ms at 16 kHz/16-bit is one 640 byte frame"
        );
    }

    #[test]
    fn explicit_ptime_is_clamped_and_zero_stays_passthrough() {
        let opt = MediaPassOption::new("ws://x".into(), 16000, 16000, None, Some(100));
        let track = MediaPassTrack::new("s".into(), 0, "t".into(), CancellationToken::new(), opt);
        assert_eq!(
            track.config.ptime,
            Duration::from_millis(MAX_PTIME_MS as u64),
            "long frames would become long RTP packets"
        );

        let opt = MediaPassOption::new("ws://x".into(), 16000, 16000, None, Some(0));
        let track = MediaPassTrack::new("s".into(), 0, "t".into(), CancellationToken::new(), opt);
        assert_eq!(track.config.ptime, Duration::ZERO);
    }

    fn pacer_tick(pacer: &mut DownlinkPacer, buffer: &mut BytesMut) -> Option<usize> {
        let mut out = vec![0u8; pacer.capacity];
        pacer.tick(buffer, &mut out)
    }

    #[test]
    fn pacer_waits_one_tick_for_the_cushion_then_emits_full_frames() {
        let mut pacer = DownlinkPacer::new(640);
        let mut buffer = BytesMut::from(&[1u8; 640][..]);
        assert_eq!(
            pacer_tick(&mut pacer, &mut buffer),
            None,
            "1 frame is not a cushion"
        );
        buffer.extend_from_slice(&[2u8; 640]);
        assert_eq!(pacer_tick(&mut pacer, &mut buffer), Some(640));
        assert_eq!(pacer.stats(), (0, 0, 1));
    }

    #[test]
    fn pacer_stays_silent_until_the_first_audio_arrives() {
        let mut pacer = DownlinkPacer::new(640);
        let mut buffer = BytesMut::new();
        for _ in 0..10 {
            assert_eq!(
                pacer_tick(&mut pacer, &mut buffer),
                None,
                "an empty source must not be padded into the stream"
            );
        }

        // A full 80 ms websocket chunk immediately satisfies the cushion.
        buffer.extend_from_slice(&[4u8; 2560]);
        assert_eq!(pacer_tick(&mut pacer, &mut buffer), Some(640));
        assert_eq!(pacer.stats(), (0, 0, 1));
    }

    #[test]
    fn pacer_pads_and_counts_underruns_once_started() {
        let mut pacer = DownlinkPacer::new(640);
        let mut buffer = BytesMut::from(&[1u8; 1280][..]);
        assert_eq!(pacer_tick(&mut pacer, &mut buffer), Some(640));
        assert_eq!(pacer_tick(&mut pacer, &mut buffer), Some(640));

        let mut out = vec![0u8; 640];
        assert_eq!(pacer.tick(&mut buffer, &mut out), Some(0), "never re-waits");
        assert!(out.iter().all(|b| *b == 0));
        assert_eq!(pacer.stats(), (640, 1, 3));
    }

    #[test]
    fn pacer_gives_up_waiting_so_short_utterances_still_play() {
        let mut pacer = DownlinkPacer::new(640);
        let mut buffer = BytesMut::from(&[7u8; 640][..]);
        assert_eq!(pacer_tick(&mut pacer, &mut buffer), None);
        assert_eq!(pacer_tick(&mut pacer, &mut buffer), None);
        assert_eq!(pacer_tick(&mut pacer, &mut buffer), Some(640));
    }

    #[test]
    fn pacer_never_starves_on_80ms_websocket_chunks() {
        // The production source: 2560 bytes (80 ms) every fourth 20 ms tick.
        let mut pacer = DownlinkPacer::new(640);
        let mut buffer = BytesMut::new();
        let mut emitted = 0;
        for tick in 0..50 {
            if tick % 4 == 0 {
                buffer.extend_from_slice(&[3u8; 2560]);
            }
            if pacer_tick(&mut pacer, &mut buffer).is_some() {
                emitted += 1;
            }
        }
        assert_eq!(emitted, 50, "every tick must emit");
        assert_eq!(
            pacer.stats().0,
            0,
            "an 80 ms source never starves a 20 ms pacer"
        );
    }
}

impl MediaPassOption {
    pub fn new(
        url: String,
        input_sample_rate: u32,
        output_sample_rate: u32,
        packet_size: Option<u32>,
        ptime: Option<u32>,
    ) -> Self {
        Self {
            url: Some(url),
            use_control_ws: None,
            input_sample_rate,
            output_sample_rate,
            packet_size,
            ptime,
        }
    }

    /// Audio over the call's existing control websocket (no outbound dial).
    pub fn control_ws(
        input_sample_rate: u32,
        output_sample_rate: u32,
        packet_size: Option<u32>,
        ptime: Option<u32>,
    ) -> Self {
        Self {
            url: None,
            use_control_ws: Some(true),
            input_sample_rate,
            output_sample_rate,
            packet_size,
            ptime,
        }
    }

    /// Whether this option asks for the control-websocket transport.
    pub fn uses_control_ws(&self) -> bool {
        self.use_control_ws.unwrap_or(false)
    }

    /// The dial-out URL, if any (empty strings count as absent).
    pub fn url(&self) -> Option<&str> {
        self.url.as_deref().filter(|url| !url.is_empty())
    }
}

#[derive(Debug, Clone)]
enum MediaPassTransport {
    /// Dial out to an external websocket (classic mediaPass).
    Url(String),
    /// Use the call's existing control websocket. Bytes come from the
    /// handler's `audio_receiver`; outbound audio is emitted through the
    /// session event channel, which the websocket send loop turns into binary
    /// frames.
    ControlWs,
}

pub struct MediaPassTrack {
    session_id: String,
    track_id: TrackId,
    cancel_token: CancellationToken,
    config: TrackConfig, // input sample rate is here, it is 0 if the ptime is None
    transport: MediaPassTransport,
    /// Client -> call audio source, only used by [`MediaPassTransport::ControlWs`].
    control_rx: Option<WebsocketBytesReceiver>,
    /// Call -> client sink, only used by [`MediaPassTransport::ControlWs`].
    /// Set in `start()` from the event sender the media stream hands us.
    control_event_sender: Option<EventSender>,
    output_sample_rate: u32, // output sample rate
    /// Stateful resampler from the pipeline rate to `output_sample_rate`,
    /// rebuilt when the inbound frame rate changes. Frames are converted
    /// BEFORE buffering so every binary frame sent to the websocket is exactly
    /// `packet_size` bytes at the output rate.
    output_resampler: Option<BoxedResampler>,
    output_resampler_src: u32,
    packet_size: u32,
    // buffer the rtp/webrtc packets, send to websocket server with packet size
    buffer: Mutex<BytesMut>,
    ws_sink: Arc<Mutex<Option<WsSink>>>,
    bytes_sent: Arc<AtomicU64>, // bytes sent to websocket
    ssrc: u32,
    processor_chain: ProcessorChain,
}

/// Downlink pacing state machine for the buffered websocket audio.
///
/// Every tick emits exactly one `ptime` worth of 16-bit mono PCM (and therefore
/// exactly one RTP packet of a regular duration). The first emission waits for
/// a two-tick cushion so a real-time source does not start on a tick-by-tick
/// race; once playout has started the pacer never waits again — it pads with
/// silence and counts the underrun instead, so a late websocket frame cannot
/// stall the stream.
struct DownlinkPacer {
    /// Bytes emitted per tick.
    capacity: usize,
    /// Bytes that must be buffered before the first emission.
    prefill: usize,
    /// Ticks spent waiting for the prefill cushion.
    prefill_ticks: u32,
    started: bool,
    ticks: u64,
    underrun_ticks: u64,
    padded_bytes: u64,
}

impl DownlinkPacer {
    /// Stop waiting for the cushion after this many ticks so a short utterance
    /// is still played instead of being held back forever.
    const MAX_PREFILL_TICKS: u32 = 2;

    fn new(capacity: usize) -> Self {
        Self {
            capacity,
            prefill: capacity.saturating_mul(2),
            prefill_ticks: 0,
            started: false,
            ticks: 0,
            underrun_ticks: 0,
            padded_bytes: 0,
        }
    }

    /// Fill `out` for one tick, returning the number of bytes taken from
    /// buffered audio (`out` is zero padded up to `capacity`). Returns `None`
    /// while the initial prefill cushion is still being accumulated, and while
    /// nothing has arrived yet (a silent tick before the first websocket frame
    /// must not be padded into the stream).
    fn tick(&mut self, buffer: &mut BytesMut, out: &mut [u8]) -> Option<usize> {
        if !self.started {
            if buffer.is_empty() {
                return None;
            }
            if buffer.len() < self.prefill && self.prefill_ticks < Self::MAX_PREFILL_TICKS {
                self.prefill_ticks += 1;
                return None;
            }
            self.started = true;
        }

        out.fill(0);
        let capacity = self.capacity;
        let len = buffer.len().min(capacity).min(out.len());
        if len > 0 {
            let cut = buffer.split_to(len);
            out[..len].copy_from_slice(&cut);
        }

        self.ticks += 1;
        let padded = capacity - len;
        if padded > 0 {
            self.underrun_ticks += 1;
            self.padded_bytes += padded as u64;
        }
        Some(len)
    }

    /// `(padded_bytes, underrun_ticks, ticks)` for the end-of-track summary.
    fn stats(&self) -> (u64, u64, u64) {
        (self.padded_bytes, self.underrun_ticks, self.ticks)
    }
}

impl MediaPassTrack {
    pub fn new(
        session_id: String,
        ssrc: u32,
        track_id: TrackId,
        cancel_token: CancellationToken,
        option: MediaPassOption,
    ) -> Self {
        let url = option.url().unwrap_or_default().to_string();
        Self::build(
            session_id,
            ssrc,
            track_id,
            cancel_token,
            option,
            MediaPassTransport::Url(url),
            None,
        )
    }

    /// Media-pass audio over the call's existing control websocket.
    ///
    /// `rx` is the handler's binary-audio receiver for that websocket. It must
    /// be the only consumer of those frames.
    pub fn for_control_ws(
        session_id: String,
        ssrc: u32,
        track_id: TrackId,
        cancel_token: CancellationToken,
        option: MediaPassOption,
        rx: WebsocketBytesReceiver,
    ) -> Self {
        Self::build(
            session_id,
            ssrc,
            track_id,
            cancel_token,
            option,
            MediaPassTransport::ControlWs,
            Some(rx),
        )
    }

    fn build(
        session_id: String,
        ssrc: u32,
        track_id: TrackId,
        cancel_token: CancellationToken,
        option: MediaPassOption,
        transport: MediaPassTransport,
        control_rx: Option<WebsocketBytesReceiver>,
    ) -> Self {
        let sample_rate = option.output_sample_rate;
        // `inputSampleRate` is sometimes omitted as 0 when ptime is disabled.
        // A 0 here used to flow into the track's frames and make
        // `ProcessorChain` build a 0 Hz resampler, panicking inside the media
        // worker. Fall back to the output rate so the pipeline always has a
        // valid source rate.
        let input_sample_rate = if option.input_sample_rate > 0 {
            option.input_sample_rate
        } else {
            warn!(
                input_sample_rate = option.input_sample_rate,
                output_sample_rate = sample_rate,
                "media pass input sample rate is 0, falling back to output sample rate"
            );
            sample_rate
        };
        let mut config = TrackConfig::default();
        config = config.with_sample_rate(input_sample_rate);
        // Downlink emit period == RTP packet duration. Callers that only set
        // `packet_size` (an *uplink* chunk size) used to inherit the 100 ms
        // buffering window here, so the whole call went out as 100 ms RTP
        // packets. Clamp explicit values for the same reason.
        let ptime_ms = match option.ptime {
            Some(0) => 0,
            Some(ms) => ms.min(MAX_PTIME_MS),
            None => DEFAULT_PTIME_MS,
        };
        config = config.with_ptime(Duration::from_millis(ptime_ms as u64));
        // Uplink send buffer: chunk websocket sends into `packet_size` bytes.
        // Default to a 100 ms window at the output rate (3200 bytes @16 kHz,
        // 1600 bytes @8 kHz); an explicit 0 falls back to the same default.
        let packet_size = match option.packet_size {
            Some(size) if size > 0 => size,
            _ => default_buffer_bytes(sample_rate),
        };
        let buffer: Mutex<BytesMut> = Mutex::new(BytesMut::with_capacity(packet_size as usize * 2));
        Self {
            session_id,
            track_id,
            cancel_token,
            config,
            transport,
            control_rx,
            control_event_sender: None,
            output_sample_rate: sample_rate,
            output_resampler: None,
            output_resampler_src: 0,
            packet_size,
            buffer,
            ssrc,
            ws_sink: Arc::new(Mutex::new(None)),
            bytes_sent: Arc::new(AtomicU64::new(0)),
            // dummy processor chain, will ignore processor
            processor_chain: ProcessorChain::new(sample_rate),
        }
    }

    /// Cheap pre-check so callers never buffer audio that has nowhere to go.
    async fn is_outbound_ready(&self) -> bool {
        match &self.transport {
            MediaPassTransport::Url(_) => self.ws_sink.lock().await.is_some(),
            MediaPassTransport::ControlWs => self.control_event_sender.is_some(),
        }
    }
}

#[async_trait]
impl Track for MediaPassTrack {
    fn ssrc(&self) -> u32 {
        self.ssrc
    }

    fn cancel_token(&self) -> CancellationToken {
        self.cancel_token.clone()
    }
    fn id(&self) -> &TrackId {
        &self.track_id
    }
    fn config(&self) -> &TrackConfig {
        &self.config
    }
    fn processor_chain(&mut self) -> &mut ProcessorChain {
        // The chain is still used to process this track's own frames, and it
        // carries the recorder tap: `MediaStream` attaches the recorder through
        // this accessor so it bypasses the processor-ignoring overrides below.
        &mut self.processor_chain
    }
    fn insert_processor(&mut self, _: Box<dyn Processor>) {
        // Audio processors (denoise/VAD/ASR…) must not touch the passthrough
        // media; the recorder reaches the chain via `processor_chain()`.
        warn!(track_id = %self.track_id, "ignore processor for media pass track");
    }
    fn append_processor(&mut self, _: Box<dyn Processor>) {
        warn!(track_id = %self.track_id, "ignore processor for media pass track");
    }
    async fn handshake(&mut self, _: String, _: Option<Duration>) -> Result<String> {
        Ok("".to_string())
    }
    async fn update_remote_description(&mut self, _answer: &String) -> Result<()> {
        Ok(())
    }

    async fn start(
        &mut self,
        event_sender: EventSender,
        packet_sender: TrackPacketSender,
    ) -> Result<()> {
        let source_label = match &self.transport {
            MediaPassTransport::Url(url) => url.clone(),
            MediaPassTransport::ControlWs => "control-ws".to_string(),
        };
        info!(
            session_id = %self.session_id,
            track_id = %self.track_id,
            transport = %source_label,
            input_sample_rate = self.config.samplerate,
            output_sample_rate = self.output_sample_rate,
            packet_size = self.packet_size,
            ptime_ms = self.config.ptime.as_millis(),
            "Media pass track starting"
        );
        let input_sample_rate = self.config.samplerate;
        let output_sample_rate = self.output_sample_rate;

        // Both transports are reduced to a stream of websocket messages so the
        // pacing/buffering loop below stays identical:
        // - Url: dial the external media server.
        // - ControlWs: consume the call's own control-websocket binary-audio
        //   receiver (no new connection) and emit the return path through the
        //   session event channel, which the handler's WS send loop forwards.
        type Inbound = Pin<
            Box<dyn Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Send>,
        >;
        let mut inbound: Inbound = match &self.transport {
            MediaPassTransport::Url(url) => {
                let mut url = url::Url::parse(url)?;
                {
                    let mut query = url.query_pairs_mut();
                    query.append_pair("sample_rate", self.output_sample_rate.to_string().as_str());
                    query.append_pair("packet_size", self.packet_size.to_string().as_str());
                }
                let (ws_stream, _) = tokio_tungstenite::connect_async(url.as_str()).await?;
                let (sink, source) = ws_stream.split();
                *self.ws_sink.lock().await = Some(sink);
                Box::pin(source)
            }
            MediaPassTransport::ControlWs => {
                let rx = self.control_rx.take().ok_or_else(|| {
                    anyhow::anyhow!("media pass control websocket audio receiver is not available")
                })?;
                self.control_event_sender = Some(event_sender.clone());
                Box::pin(UnboundedReceiverStream::new(rx).map(|bytes| {
                    Ok::<Message, tokio_tungstenite::tungstenite::Error>(Message::Binary(bytes))
                }))
            }
        };
        let ws_sink = self.ws_sink.clone();
        let bytes_sent = self.bytes_sent.clone();
        let session_id = self.session_id.clone();
        let ssrc = self.ssrc;
        let track_id = self.track_id.clone();
        let start_time = crate::media::get_timestamp();
        let cancel_token = self.cancel_token.clone();
        let ptime = self.config.ptime;
        let ptime_ms = ptime.as_millis() as u32;
        let channels = self.config.channels;
        let mut processor_chain = self.processor_chain.clone();
        crate::spawn(async move {
            let mut bytes_received = 0u64;
            let mut bytes_emitted = 0u64;

            // ptimer is polled only if ptime > 0
            let capacity = input_sample_rate as usize * ptime_ms as usize / 500;
            let (mut ptimer, mut samples, mut buffer) = if ptime_ms > 0 {
                (
                    tokio::time::interval(Duration::from_millis(ptime_ms as u64)),
                    vec![0u8; capacity],
                    BytesMut::with_capacity(8 * 1024),
                )
            } else {
                (
                    tokio::time::interval(Duration::MAX),
                    Vec::new(),
                    BytesMut::new(),
                )
            };
            let mut pacer = DownlinkPacer::new(capacity);

            loop {
                tokio::select! {
                    biased;
                    _ = cancel_token.cancelled() => {
                        info!(session_id, "Media pass track cancelled");
                        break;
                    }
                    _ = ptimer.tick(), if ptime_ms > 0 => {
                        // One fixed-size frame per tick; silence-padded if the
                        // websocket is behind. `None` means we are still
                        // building the initial cushion.
                        let Some(filled) = pacer.tick(&mut buffer, &mut samples) else {
                            continue;
                        };

                        // Create frame (will have zeros if not enough data)
                        let samples_vec = bytes_to_samples(&samples[..]);
                        let mut frame = AudioFrame {
                            track_id: track_id.clone(),
                            samples: Samples::PCM { samples: samples_vec.clone() },
                            timestamp: crate::media::get_timestamp(),
                            sample_rate: input_sample_rate,
                            channels,
                            ..Default::default()
                        };

                        if let Err(e) = processor_chain.process_frame(&mut frame) {
                            warn!(track_id, "error processing frame: {}", e);
                        }

                        if let Ok(_) = packet_sender.send(frame) {
                            // only count the actual bytes filled from buffer
                            bytes_emitted += filled as u64;
                        } else {
                            warn!(
                                track_id,
                                "packet sender closed, stopping emit loop"
                            );
                            break;
                        }
                    }
                    msg = inbound.next() => {
                        match msg {
                            Some(Ok(Message::Binary(data))) => {
                                bytes_received += data.len() as u64;
                                if ptime_ms > 0 {
                                    // buffer if ptime was set
                                    buffer.reserve(data.len());
                                    buffer.extend_from_slice(&data);
                                } else {
                                    // send immediately if ptime was not set
                                    let samples_vec = bytes_to_samples(&data);
                                    let mut frame = AudioFrame {
                                        track_id: track_id.clone(),
                                        samples: Samples::PCM { samples: samples_vec.clone() },
                                        timestamp: crate::media::get_timestamp(),
                                        sample_rate: input_sample_rate,
                                        channels,
                            ..Default::default()
                                    };

                                    if let Err(e) = processor_chain.process_frame(&mut frame) {
                                        warn!(track_id, "error processing frame: {}", e);
                                    }

                                    if let Ok(_) = packet_sender.send(frame) {
                                        bytes_emitted += data.len() as u64;
                                    } else {
                                        warn!(
                                            track_id,
                                            "packet sender closed, stopping emit loop"
                                        );
                                        break;
                                    }
                                }
                            }
                            Some(Ok(Message::Close(res))) => {
                                warn!(
                                    track_id,
                                    close_reason = ?res,
                                    bytes_received,
                                    "Media pass track closed by remote"
                                );
                                break;
                            }
                            Some(Err(e)) => {
                                error!(
                                    track_id,
                                    error = %e,
                                    bytes_received,
                                    "Media pass track WebSocket error"
                                );
                                let error = SessionEvent::Error {
                                    track_id: track_id.clone(),
                                    timestamp: crate::media::get_timestamp(),
                                    sender: format!("media_pass: {}", source_label),
                                    error: format!("Media pass track error: {:?}", e),
                                    code: None,
                                };
                                event_sender.send(error).ok();
                                break;
                            }
                            None => {
                                info!(
                                    track_id,
                                    bytes_received,
                                    "Media pass track WebSocket stream ended"
                                );
                                break;
                            }
                            _ => {}
                        }
                    }
                }

                // Break if packet sender is closed
                if packet_sender.is_closed() {
                    break;
                }
            }

            if let Some(mut ws_sink) = ws_sink.lock().await.take() {
                ws_sink.close().await.ok();
            };

            let duration = crate::media::get_timestamp() - start_time;
            let bytes_sent_to_ws = bytes_sent.load(Ordering::Relaxed);
            let (bytes_padded, underrun_ticks, emit_ticks) = pacer.stats();
            info!(
                session_id,
                transport = %source_label,
                duration,
                input_sample_rate,
                output_sample_rate,
                bytes_received,
                bytes_emitted,
                bytes_sent_to_ws,
                bytes_padded,
                underrun_ticks,
                emit_ticks,
                "Media pass track ended"
            );

            event_sender
                .send(SessionEvent::TrackEnd {
                    track_id,
                    timestamp: crate::media::get_timestamp(),
                    duration,
                    ssrc,
                    play_id: None,
                    auto_hangup: None,
                })
                .ok();
        });
        Ok(())
    }

    async fn stop(&self) -> Result<()> {
        if let Some(mut ws_sink) = self.ws_sink.lock().await.take() {
            ws_sink.close().await.ok();
        }
        self.cancel_token.cancel();
        Ok(())
    }

    async fn send_packet(&mut self, packet: &AudioFrame) -> Result<()> {
        let mut packet = packet.clone();
        if let Err(e) = self.processor_chain.process_frame(&mut packet) {
            warn!(track_id=%self.track_id, "processor_chain process_frame error: {:?}", e);
        }

        if !self.is_outbound_ready().await {
            return Ok(());
        }

        if let Samples::PCM { samples } = &packet.samples {
            // Convert to the websocket's rate BEFORE buffering: the buffer then
            // holds audio at `output_sample_rate` and each split is exactly
            // `packet_size` bytes (e.g. 1600 B = 100 ms at 8 kHz). The
            // resampler is stateful, so chunk boundaries stay continuous.
            let samples = if packet.sample_rate == self.output_sample_rate
                || packet.sample_rate == 0
            {
                samples.clone()
            } else {
                if self.output_resampler.is_none() || self.output_resampler_src != packet.sample_rate
                {
                    match BoxedResampler::new(
                        packet.sample_rate as usize,
                        self.output_sample_rate as usize,
                    ) {
                        Ok(resampler) => {
                            self.output_resampler = Some(resampler);
                            self.output_resampler_src = packet.sample_rate;
                        }
                        Err(e) => {
                            warn!(
                                track_id = %self.track_id,
                                from = packet.sample_rate,
                                to = self.output_sample_rate,
                                error = %e,
                                "media pass output resampler creation failed; dropping frame"
                            );
                            return Ok(());
                        }
                    }
                }
                let resampler = self
                    .output_resampler
                    .as_mut()
                    .expect("resampler was just created");
                resampler.resample(samples)
            };
            let bytes = samples_to_bytes(samples.as_slice());
            let mut buffer = self.buffer.lock().await;
            buffer.reserve(bytes.len());
            buffer.extend_from_slice(bytes.as_slice());
            while buffer.len() >= self.packet_size as usize {
                let chunk = buffer.split_to(self.packet_size as usize).freeze();
                let chunk_len = chunk.len();
                match &self.transport {
                    MediaPassTransport::Url(_) => {
                        // Re-check under the sink lock: stop() may have taken it.
                        if let Some(ws_sink) = self.ws_sink.lock().await.as_mut() {
                            ws_sink.send(Message::Binary(chunk)).await?;
                            self.bytes_sent
                                .fetch_add(chunk_len as u64, Ordering::Relaxed);
                        }
                    }
                    MediaPassTransport::ControlWs => {
                        if let Some(sender) = &self.control_event_sender {
                            sender
                                .send(SessionEvent::Binary {
                                    track_id: self.track_id.clone(),
                                    timestamp: crate::media::get_timestamp(),
                                    data: chunk.to_vec(),
                                })
                                .ok();
                            self.bytes_sent
                                .fetch_add(chunk_len as u64, Ordering::Relaxed);
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::Bytes;

    fn new_track(input_sample_rate: u32, output_sample_rate: u32) -> MediaPassTrack {
        MediaPassTrack::new(
            "session".to_string(),
            1,
            "track".to_string(),
            CancellationToken::new(),
            MediaPassOption::new(
                "ws://localhost".to_string(),
                input_sample_rate,
                output_sample_rate,
                None,
                None,
            ),
        )
    }

    #[test]
    fn zero_input_sample_rate_falls_back_to_output() {
        assert_eq!(new_track(0, 16000).config.samplerate, 16000);
    }

    #[test]
    fn explicit_input_sample_rate_is_preserved() {
        assert_eq!(new_track(8000, 16000).config.samplerate, 8000);
    }

    fn pcm16(samples: usize, value: i16) -> AudioFrame {
        AudioFrame {
            samples: Samples::PCM {
                samples: vec![value; samples],
            },
            sample_rate: 16000,
            channels: 1,
            ..Default::default()
        }
    }

    #[test]
    fn control_ws_option_needs_no_url() {
        let opt: MediaPassOption = serde_json::from_str(
            r#"{"useControlWs":true,"inputSampleRate":16000,"outputSampleRate":8000}"#,
        )
        .unwrap();
        assert!(opt.uses_control_ws());
        assert!(opt.url().is_none());

        let url_opt: MediaPassOption = serde_json::from_str(
            r#"{"url":"ws://media.example/audio","inputSampleRate":16000,"outputSampleRate":16000}"#,
        )
        .unwrap();
        assert!(!url_opt.uses_control_ws());
        assert_eq!(url_opt.url(), Some("ws://media.example/audio"));
    }

    /// Control-websocket transport, inbound direction: client PCM is buffered
    /// and emitted towards the call one `ptime` frame at a time (no burst).
    #[tokio::test]
    async fn control_ws_buffers_client_audio_and_paces_it() {
        let (client_tx, client_rx) = tokio::sync::mpsc::unbounded_channel::<Bytes>();
        let (packet_tx, mut packet_rx) = tokio::sync::mpsc::unbounded_channel::<AudioFrame>();
        let events = crate::event::create_event_sender();

        let mut track = MediaPassTrack::for_control_ws(
            "session".to_string(),
            1,
            "server-side-track".to_string(),
            CancellationToken::new(),
            MediaPassOption::control_ws(16000, 16000, Some(640), Some(20)),
            client_rx,
        );
        track.start(events, packet_tx).await.unwrap();

        // 10 x 20 ms of PCM, all delivered at once: the pacer must spread them.
        for _ in 0..10 {
            client_tx.send(Bytes::from(vec![0x11u8; 640])).unwrap();
        }

        let started = tokio::time::Instant::now();
        let mut stamps = Vec::with_capacity(10);
        for _ in 0..10 {
            let frame = tokio::time::timeout(Duration::from_secs(2), packet_rx.recv())
                .await
                .expect("pacer stopped emitting")
                .expect("packet channel closed");
            assert_eq!(frame.track_id, "server-side-track");
            assert_eq!(frame.sample_rate, 16000);
            match frame.samples {
                Samples::PCM { samples } => assert_eq!(samples.len(), 320), // 20 ms @ 16 kHz
                other => panic!("expected PCM frame, got {other:?}"),
            }
            stamps.push(tokio::time::Instant::now());
        }

        let total = stamps[9].duration_since(started);
        assert!(
            total >= Duration::from_millis(80),
            "10 x 20 ms frames were emitted too fast ({total:?}); ptime pacing is not applied"
        );
        assert!(
            stamps[2].duration_since(stamps[1]) >= Duration::from_millis(8),
            "consecutive frames were not paced: {:?}",
            stamps[2].duration_since(stamps[1])
        );

        track.cancel_token().cancel();
    }

    /// Control-websocket transport, outbound direction: call audio is emitted
    /// as raw PCM binary chunks (no `[trackIndex]` header), sized by
    /// `packetSize`.
    #[tokio::test]
    async fn control_ws_emits_call_audio_as_binary_chunks() {
        let (_client_tx, client_rx) = tokio::sync::mpsc::unbounded_channel::<Bytes>();
        let (packet_tx, _packet_rx) = tokio::sync::mpsc::unbounded_channel::<AudioFrame>();
        let events = crate::event::create_event_sender();
        let mut event_rx = events.subscribe();

        let mut track = MediaPassTrack::for_control_ws(
            "session".to_string(),
            1,
            "server-side-track".to_string(),
            CancellationToken::new(),
            MediaPassOption::control_ws(16000, 16000, Some(640), Some(20)),
            client_rx,
        );
        track.start(events, packet_tx).await.unwrap();

        for _ in 0..2 {
            track.send_packet(&pcm16(320, 1234)).await.unwrap();
        }

        for _ in 0..2 {
            let event = tokio::time::timeout(Duration::from_secs(1), event_rx.recv())
                .await
                .expect("no binary event emitted")
                .expect("event channel closed");
            match event {
                SessionEvent::Binary {
                    track_id, data, ..
                } => {
                    assert_eq!(track_id, "server-side-track");
                    assert_eq!(data.len(), 640);
                    assert_eq!(i16::from_le_bytes([data[0], data[1]]), 1234);
                }
                other => panic!("expected binary audio event, got {other:?}"),
            }
        }

        track.cancel_token().cancel();
    }

    /// Regression: the classic dial-out media-pass transport still round-trips
    /// after the control-websocket refactor.
    #[tokio::test]
    async fn url_mode_still_round_trips() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let url = format!("ws://{}/media", listener.local_addr().unwrap());
        let (server_tx, mut server_rx) = tokio::sync::mpsc::unbounded_channel::<Bytes>();
        let (accepted_tx, accepted_rx) = tokio::sync::oneshot::channel::<()>();

        crate::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let ws = tokio_tungstenite::accept_async(stream).await.unwrap();
            let (mut sink, mut source) = ws.split();
            accepted_tx.send(()).ok();
            // Push 640 B (20 ms @ 16 kHz) towards the call.
            sink.send(Message::Binary(Bytes::from(vec![0x07u8; 640])))
                .await
                .ok();
            while let Some(Ok(msg)) = source.next().await {
                if let Message::Binary(data) = msg {
                    let _ = server_tx.send(data);
                }
            }
        });

        let (packet_tx, mut packet_rx) = tokio::sync::mpsc::unbounded_channel::<AudioFrame>();
        let events = crate::event::create_event_sender();
        let mut track = MediaPassTrack::new(
            "session".to_string(),
            1,
            "track".to_string(),
            CancellationToken::new(),
            MediaPassOption::new(url, 16000, 16000, Some(640), Some(20)),
        );
        track.start(events, packet_tx).await.unwrap();
        accepted_rx.await.unwrap();

        // Server -> call.
        let frame = tokio::time::timeout(Duration::from_secs(2), packet_rx.recv())
            .await
            .expect("no packet from the media-pass websocket")
            .expect("packet channel closed");
        match frame.samples {
            Samples::PCM { samples } => {
                assert_eq!(samples.len(), 320);
                assert!(samples.iter().all(|s| *s == 0x0707));
            }
            other => panic!("expected PCM frame, got {other:?}"),
        }

        // Call -> server.
        track.send_packet(&pcm16(320, 4321)).await.unwrap();
        let chunk = tokio::time::timeout(Duration::from_secs(2), server_rx.recv())
            .await
            .expect("track did not send audio to the media-pass websocket")
            .expect("server channel closed");
        assert_eq!(chunk.len(), 640);
        assert_eq!(i16::from_le_bytes([chunk[0], chunk[1]]), 4321);

        track.cancel_token().cancel();
    }

    fn pcm_frame_at(rate: u32, samples: usize, value: i16) -> AudioFrame {
        AudioFrame {
            samples: Samples::PCM {
                samples: vec![value; samples],
            },
            sample_rate: rate,
            channels: 1,
            ..Default::default()
        }
    }

    /// 8 kHz call: frames arrive already at the output rate and every binary
    /// frame sent to the websocket is exactly `packetSize` bytes (e.g.
    /// 1600 B = 100 ms at 8 kHz). No resampling happens on the path.
    #[tokio::test]
    async fn send_packet_8k_pipeline_emits_exact_packet_sizes() {
        let (_client_tx, client_rx) = tokio::sync::mpsc::unbounded_channel::<Bytes>();
        let (packet_tx, _packet_rx) = tokio::sync::mpsc::unbounded_channel::<AudioFrame>();
        let events = crate::event::create_event_sender();
        let mut event_rx = events.subscribe();

        let mut track = MediaPassTrack::for_control_ws(
            "session".to_string(),
            1,
            "server-side-track".to_string(),
            CancellationToken::new(),
            MediaPassOption::control_ws(8000, 8000, Some(1600), Some(20)),
            client_rx,
        );
        // The call registered this track with an 8 kHz pipeline chain.
        track.processor_chain().set_sample_rate(8000);
        track.start(events, packet_tx).await.unwrap();

        // 5 x 20 ms frames at the pipeline rate = 100 ms = exactly one packet.
        for _ in 0..5 {
            track.send_packet(&pcm_frame_at(8000, 160, 777)).await.unwrap();
        }

        let event = tokio::time::timeout(Duration::from_secs(1), event_rx.recv())
            .await
            .expect("no binary event emitted")
            .expect("event channel closed");
        match event {
            SessionEvent::Binary { data, .. } => {
                assert_eq!(data.len(), 1600, "one 100 ms packet at 8 kHz");
                assert_eq!(i16::from_le_bytes([data[0], data[1]]), 777);
            }
            other => panic!("expected binary audio event, got {other:?}"),
        }

        track.cancel_token().cancel();
    }

    /// 16 kHz pipeline frames are resampled to the output rate BEFORE the
    /// buffer is chunked, so every emitted frame is still exactly `packetSize`
    /// bytes at the output rate (the old code chunked first and resampled per
    /// chunk, emitting half-size frames).
    #[tokio::test]
    async fn send_packet_resamples_before_buffering() {
        let (_client_tx, client_rx) = tokio::sync::mpsc::unbounded_channel::<Bytes>();
        let (packet_tx, _packet_rx) = tokio::sync::mpsc::unbounded_channel::<AudioFrame>();
        let events = crate::event::create_event_sender();
        let mut event_rx = events.subscribe();

        let mut track = MediaPassTrack::for_control_ws(
            "session".to_string(),
            1,
            "server-side-track".to_string(),
            CancellationToken::new(),
            MediaPassOption::control_ws(8000, 8000, Some(1600), Some(20)),
            client_rx,
        );
        // 16 kHz pipeline: frames arrive at 16 kHz, the websocket wants 8 kHz.
        track.processor_chain().set_sample_rate(16000);
        track.start(events, packet_tx).await.unwrap();

        // 20 x 20 ms frames at 16 kHz = 400 ms of audio → ~400 ms at 8 kHz
        // = ~6400 bytes = four 1600-byte packets (± resampler rounding).
        for _ in 0..20 {
            track
                .send_packet(&pcm_frame_at(16000, 320, 4242))
                .await
                .unwrap();
        }

        let mut total = 0;
        let mut packets = 0;
        while let Ok(event) = event_rx.try_recv() {
            let SessionEvent::Binary { data, .. } = event else {
                continue;
            };
            assert_eq!(data.len(), 1600, "each packet is packetSize bytes");
            // The resampler's startup transient damps the first samples of the
            // stream; the vast majority of each packet must carry the level.
            let in_level = data[2..]
                .chunks_exact(2)
                .filter(|s| i16::from_le_bytes([s[0], s[1]]) == 4242)
                .count();
            if in_level * 10 < (data.len() / 2) * 9 {
                let preview: Vec<i16> = data[2..40]
                    .chunks_exact(2)
                    .map(|s| i16::from_le_bytes([s[0], s[1]]))
                    .collect();
                panic!(
                    "packet audio lost the input level: {in_level}/{} samples; preview {preview:?}",
                    data.len() / 2
                );
            }
            total += data.len();
            packets += 1;
        }
        assert!(
            (3..=5).contains(&packets),
            "400 ms at 8 kHz = ~four 1600-byte packets, got {packets}"
        );
        assert_eq!(total, packets * 1600);
        // Everything not yet emitted stays buffered (nothing was dropped and
        // nothing larger than packetSize ever left).
        assert!(track.buffer.lock().await.len() < 1600);

        track.cancel_token().cancel();
    }
}
