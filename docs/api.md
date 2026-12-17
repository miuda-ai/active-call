# Active Call API Documentation

This document describes the WebSocket and REST API endpoints provided by Active Call.

## Base URL

All API endpoints are relative to the server base URL.

## Authentication

Most endpoints require WebSocket upgrade for real-time communication.

## WebSocket Call Endpoints

The following three endpoints establish WebSocket connections for different voice communication protocols:

### 1. WebSocket Call Handler

**Endpoint:** `GET /call`

**Description:** Establishes a WebSocket connection for voice call handling with audio stream transmitted via WebSocket.

**Parameters:**
- `id` (optional, string): Session ID. If not provided, a new UUID will be generated (prefixed with `s.`).
- `dump_events` (optional, boolean): Enable event dumping to file. Default: `true`.
- `ping_interval` (optional, number): Interval in seconds to send Ping events. Default: `20`. Set to `0` to disable.
- `server_side_track` (optional, string): Override server-side track ID.

**Response:** WebSocket connection upgrade

**Usage:**
```javascript
const ws = new WebSocket('ws://localhost:8080/call?id=session123&dump_events=true&ping_interval=20');
```

### 2. WebRTC Call Handler

**Endpoint:** `GET /call/webrtc`

**Description:** Establishes a WebSocket connection for WebRTC call handling with audio stream transmitted via WebRTC RTP.

> **Note**: WebRTC requires a Secure Context. Ensure you are accessing your web client via **HTTPS** or **127.0.0.1**, otherwise the browser will not enable WebRTC functionality.

**Parameters:**
- `id` (optional, string): Session ID. If not provided, a new UUID will be generated (prefixed with `s.`).
- `dump_events` (optional, boolean): Enable event dumping to file. Default: `true`.
- `ping_interval` (optional, number): Interval in seconds to send Ping events. Default: `20`. Set to `0` to disable.
- `server_side_track` (optional, string): Override server-side track ID.

**Response:** WebSocket connection upgrade

**Usage:**
```javascript
const ws = new WebSocket('ws://localhost:8080/call/webrtc?id=session123&dump_events=true');
```

### 3. SIP Call Handler

**Endpoint:** `GET /call/sip`

**Description:** Establishes a WebSocket connection for SIP call handling with audio stream transmitted via SIP/RTP.

**Parameters:**
- `id` (optional, string): Session ID. If not provided, a new UUID will be generated (prefixed with `s.`).
- `dump_events` (optional, boolean): Enable event dumping to file. Default: `true`.
- `ping_interval` (optional, number): Interval in seconds to send Ping events. Default: `20`. Set to `0` to disable.
- `server_side_track` (optional, string): Override server-side track ID.

**Response:** WebSocket connection upgrade

**Usage:**
```javascript
const ws = new WebSocket('ws://localhost:8080/call/sip?id=session123&dump_events=true');
```

## WebSocket Communication Flow

```mermaid
sequenceDiagram
    participant Client
    participant RustPBX
    participant MediaEngine
    participant ASR/TTS

    Client->>RustPBX: WebSocket Connect
    RustPBX->>Client: Connection Established
    
    Client->>RustPBX: Send Command (JSON)
    RustPBX->>MediaEngine: Process Command
    MediaEngine->>ASR/TTS: Audio Processing
    
    ASR/TTS->>MediaEngine: Processing Results
    MediaEngine->>RustPBX: Generate Events
    RustPBX->>Client: Send Events (JSON)
    
    Note over Client,RustPBX: Audio Stream Flow
    Client->>RustPBX: Audio Data (Binary/WebRTC/SIP)
    RustPBX->>MediaEngine: Process Audio
    MediaEngine->>Client: Audio Response
```

## WebRTC Call Flow

```mermaid
sequenceDiagram
    participant Client
    participant RustPBX
    participant WebRTC Engine
    participant ICE Servers

    Client->>RustPBX: WebSocket Connect (/call/webrtc)
    RustPBX->>Client: Connection Established
    
    Client->>RustPBX: Send Invite Command with SDP Offer
    RustPBX->>WebRTC Engine: Create PeerConnection
    RustPBX->>ICE Servers: Get ICE Servers
    WebRTC Engine->>RustPBX: Generate SDP Answer
    
    RustPBX->>Client: Send Answer Event with SDP
    Client->>RustPBX: Set Remote Description
    
    Note over Client,RustPBX: WebRTC Media Flow
    Client->>RustPBX: RTP Audio Packets (PCM/PCMA/PCMU/G722)
    RustPBX->>Client: RTP Audio Response
    
    Client->>RustPBX: Send TTS/Play Commands
    RustPBX->>Client: Send Audio Events
```

## SIP Call Flow

```mermaid
sequenceDiagram
    participant Client
    participant RustPBX
    participant SIP UA
    participant SIP Server

    Client->>RustPBX: WebSocket Connect (/call/sip)
    RustPBX->>Client: Connection Established
    
    Client->>RustPBX: Send Invite Command with Caller/Callee
    RustPBX->>SIP UA: Create SIP Dialog
    SIP UA->>SIP Server: Send INVITE Request
    SIP Server->>SIP UA: Send 200 OK with SDP Answer
    
    RustPBX->>Client: Send Answer Event with SDP
    Client->>RustPBX: Set Remote Description
    
    Note over SIP UA,SIP Server: SIP/RTP Media Flow
    SIP UA->>SIP Server: RTP Audio Packets (PCM/PCMA/PCMU/G722)
    SIP Server->>SIP UA: RTP Audio Response
    
    Client->>RustPBX: Send TTS/Play Commands
    RustPBX->>Client: Send Audio Events
```

## Voice Stream Communication Methods

### 1. WebSocket Audio Stream (`/call`)
- **Audio Format:** PCM, PCMA, PCMU, G722
- **Transport:** WebSocket binary messages
- **Usage:** Direct audio streaming over WebSocket connection
- **Advantages:** Simple, low latency, works through firewalls

### 2. WebRTC Audio Stream (`/call/webrtc`)
- **Audio Format:** PCM, PCMA, PCMU, G722
- **Transport:** WebRTC RTP over UDP
- **Usage:** Browser-compatible, NAT traversal
- **Advantages:** Browser native support, adaptive bitrate

### 3. SIP Audio Stream (`/call/sip`)
- **Audio Format:** PCM, PCMA, PCMU, G722
- **Transport:** SIP/RTP over UDP
- **Usage:** Traditional telephony integration
- **Advantages:** Standard telephony protocol, PBX integration

## MediaPass Feature

MediaPass allows for bidirectional audio streaming between RustPBX and an external WebSocket server. This feature enables another side to receive and send audio streams during a call.

### MediaPass Configuration

The `mediaPass` option in `CallOption` configures the WebSocket connection for audio streaming:

```json
{
  "mediaPass": {
    "url": "ws://localhost:9090/media",
    "inputSampleRate": 16000,
    "outputSampleRate": 16000,
    "packetSize": 2560
  }
}
```

**MediaPass Fields:**
- `url` (string): WebSocket URL to connect to for media streaming. Optional when `useControlWs` is true.
- `useControlWs` (boolean, optional): Reuse the call's existing control WebSocket (`/call/sip`) instead of dialing `url`. No second WebSocket connection is opened. Client → call binary frames are buffered and played at `ptime`; call → client audio is emitted on the same WebSocket as raw PCM binary chunks of `packetSize` bytes (no track-index header). `subscribe` is ignored while this is enabled. Uses the `server-side-track` (agent leg), so sending `tts`/`play`/`interrupt` replaces it just like the dial-out mediaPass.
- `inputSampleRate` (number): Sample rate of audio received from the WebSocket server (also the sample rate of the track)
- `outputSampleRate` (number): Sample rate of audio sent to the WebSocket server
- `packetSize` (number, optional): Packet size sent to WebSocket server, default is 100 ms of PCM (3200 bytes at 16 kHz). Every binary frame is exactly `packetSize` bytes at `outputSampleRate`: call audio is resampled to the output rate before chunking, so at 8 kHz a 1600-byte `packetSize` is 100 ms.
- `ptime` (numer, optional): if ptime is set, server will buffering the input audio, and playing it with `ptime` period (default 20 ms, max 40 ms)

**8 kHz calls:** set the call-level `sampleRate: 8000` together with `inputSampleRate`/`outputSampleRate` `8000` to run the entire call at 8 kHz — an 8 kHz PCMU trunk then flows through the pipeline with zero resampling, and `subscribe` output and the recording are 8 kHz as well.

### MediaPass over the control WebSocket

For `/call/sip` (and inbound SIP attach) the control WebSocket already exists. Setting `useControlWs` moves the media pass onto it:

```json
{
  "command": "invite",
  "option": {
    "caller": "sip:bot@rustpbx.com",
    "callee": "sip:+15551234567@carrier.example",
    "mediaPass": {
      "useControlWs": true,
      "inputSampleRate": 16000,
      "outputSampleRate": 16000,
      "packetSize": 640,
      "ptime": 20
    }
  }
}
```

Frame format on the control WebSocket:
- client → server: raw PCM16LE (mono) at `inputSampleRate`; any frame size is accepted (it is buffered internally).
- server → client: raw PCM16LE at `outputSampleRate`, chunked to `packetSize` bytes (default 100 ms).
- There is **no** `[trackIndex]` prefix; that format belongs to `subscribe` and is suppressed when `useControlWs` is active.

8 kHz example (`sampleRate` switches the whole call — subscribe, recording, VAD/denoise — to 8 kHz):

```json
{
  "command": "invite",
  "option": {
    "caller": "sip:bot@rustpbx.com",
    "callee": "sip:+15551234567@carrier.example",
    "sampleRate": 8000,
    "recorder": { "recorderFile": "/recordings/call" },
    "mediaPass": {
      "useControlWs": true,
      "inputSampleRate": 8000,
      "outputSampleRate": 8000,
      "packetSize": 320,
      "ptime": 20
    }
  }
}
```

Here `packetSize: 320` is 20 ms of 8 kHz PCM16, and the recording WAV carries an 8000 Hz header.


### MediaPass Example Usage

#### Example 1: Basic MediaPass Setup

```json
{
  "command": "invite",
  "option": {
    "caller": "sip:alice@rustpbx.com",
    "callee": "sip:bob@rustpbx.com",
    "codec": "g722",
    "mediaPass": {
      "url": "ws://ai-server.rustpbx.com:9090/audio",
      "inputSampleRate": 16000,
      "outputSampleRate": 16000,
      "packetSize": 1280
    },
    "asr": {
      "provider": "tencent",
      "language": "zh-CN",
      "secretId": "your_secret_id",
      "secretKey": "your_secret_key",
      "modelType": "16k_zh",
      "samplerate": 16000
    }
  }
}
```

#### Example 2: MediaPass with AI Voice Processing

```json
{
  "command": "accept",
  "option": {
    "caller": "sip:caller@rustpbx.com",
    "callee": "sip:agent@rustpbx.com",
    "codec": "pcmu",
    "denoise": true,
    "agc": {},
    "mediaPass": {
      "url": "ws://ai-voice-processor.rustpbx.com:8090/stream",
      "inputSampleRate": 8000,
      "outputSampleRate": 16000,
      "packetSize": 2560
    },
    "vad": {
      "type": "webrtc",
      "samplerate": 16000,
      "speechPadding": 250,
      "silencePadding": 100,
      "voiceThreshold": 0.5
    },
    "recorder": {
      "recorderFile": "/recordings/call_with_ai.wav",
      "samplerate": 16000,
      "ptime": 200
    }
  }
}
```

### MediaPass WebSocket Protocol

The external WebSocket server should handle binary audio data in PCM format:

1. **Receiving Audio:** RustPBX sends PCM audio data as binary WebSocket messages at the configured `outputSampleRate`
2. **Sending Audio:** The WebSocket server can send PCM audio data back to RustPBX at the configured `inputSampleRate`
3. **Audio Format:** Raw PCM data, signed 16-bit little-endian
4. **Packet Size:** Configurable via `packetSize` parameter (default: 2560 bytes)

### MediaPass Flow Diagram

```mermaid
sequenceDiagram
    participant Caller
    participant RustPBX
    participant AI_Server
    participant Callee

    Caller->>RustPBX: Audio Stream
    RustPBX->>AI_Server: PCM Audio (WebSocket)
    AI_Server->>AI_Server: Process Audio (ASR/AI/TTS)
    AI_Server->>RustPBX: Processed Audio (WebSocket)
    RustPBX->>Callee: Processed Audio Stream
    
    Note over Caller,Callee: Bidirectional AI-enhanced communication
```

## WebSocket Commands

Commands are sent as JSON messages through the WebSocket connection. All timestamps are in milliseconds. Each command follows a common structure with the `command` field indicating the operation type.

### Core Call Management Commands

#### Invite Command
**Purpose:** Initiates a new outbound call.

**Fields:**
- `command` (string): Always "invite"
- `option` (CallOption): Call configuration parameters

```json
{
  "command": "invite",
  "option": {
    "caller": "sip:alice@rustpbx.com",
    "callee": "sip:bob@rustpbx.com",
    "offer": "v=0\r\no=- 1234567890 2 IN IP4 127.0.0.1\r\n...",
    "codec": "g722",
    "denoise": true,
    "asr": {
      "provider": "tencent",
      "language": "zh-CN",
      "appId": "app_id",
      "secretId": "your_secret_id",
      "secretKey": "your_secret_key",
      "modelType": "16k_zh",
      "samplerate": 16000,
      "startWhenAnswer": true
    },
    "tts": {
      "provider": "tencent",
      "speaker": "xiaoyan",
      "volume": 5,
      "speed": 1.0,
      "emotion": "neutral"
    }
  }
}
```

#### Accept Command
**Purpose:** Accepts an incoming call.

**Fields:**
- `command` (string): Always "accept"
- `option` (CallOption): Call configuration parameters

```json
{
  "command": "accept",
  "option": {
    "caller": "sip:alice@rustpbx.com",
    "callee": "sip:bob@rustpbx.com",
    "codec": "g722",
    "recorder": {
      "recorderFile": "/path/to/recording.wav",
      "samplerate": 16000,
      "ptime": 200
    }
  }
}
```

#### Reject Command
**Purpose:** Rejects an incoming call.

**Fields:**
- `command` (string): Always "reject"
- `reason` (string): Reason for rejection
- `code` (number, optional): SIP response code

```json
{
  "command": "reject",
  "reason": "Busy",
  "code": 486
}
```

#### Ringing Command
**Purpose:** Sends ringing response for incoming call.
> **Note:** If a `recorder` is set in the ringing command, the `recorder` option in the subsequent accept command will **not** override the recorder settings from the ringing phase.
> 
**Fields:**
- `command` (string): Always "ringing"
- `recorder` (RecorderOption, optional): Call recording configuration
  - `recorderFile` (string): Path to the recording file
  - `samplerate` (number): Recording sample rate in Hz (default: 16000)
  - `ptime` (number): Packet time in milliseconds (default: 200)
  - `nativeSamplerate` (boolean, optional): Record at the source's native sample rate instead of 16 kHz
  - `swapChannels` (boolean, optional): Put the session's own leg on the right channel and everything else (bridged peer, TTS, playback) on the left. Default layout is own leg left.
  - `followBridge` (boolean, optional): Keep recording after this call ends while it is bridged; see [Recording across a bridge](#recording-across-a-bridge)
- `earlyMedia` (boolean): Enable early media during ringing
- `ringtone` (string, optional): Custom ringtone URL

```json
{
  "command": "ringing",
  "recorder": {
      "recorderFile": "/path/to/recording.wav",
      "samplerate": 16000,
      "ptime": 200
  },
  "earlyMedia": true,
  "ringtone": "http://rustpbx.com/ringtone.wav"
}
```

### Media Control Commands

#### TTS Command
**Purpose:** Converts text to speech and plays audio.

**Fields:**
- `command` (string): Always "tts"
- `text` (string): Text to synthesize
- `speaker` (string, optional): Speaker voice name
- `playId` (string, optional): **Unique identifier for this TTS session. If the same playId is used, it will not interrupt the previous playback.**
- `autoHangup` (boolean, optional): **If true, the call will be automatically hung up after TTS playback is finished.**
- `streaming` (boolean, optional): **If true, indicates streaming text input (like LLM streaming output).**
- `endOfStream` (boolean, optional): **If true, indicates the input text is finished (used with streaming).**
- `waitInputTimeout` (number, optional): Maximum time to wait for user input in seconds
- `option` (SynthesisOption, optional): TTS provider specific options
- `base64` (bool, optional): If true, text is base64 encoded PCM samples of sample rate 16000 hz, **DO NOT use this feature in Streaming TTS**
- `cacheKey` (string, optional): Custom cache key for TTS audio. If set and the key exists in cache, returns cached audio instead of re-synthesizing.
```json
{
  "command": "tts",
  "text": "Hello, this is a test message",
  "speaker": "xiaoyan",
  "playId": "unique_play_id",
  "autoHangup": false,
  "streaming": false,
  "endOfStream": false,
  "waitInputTimeout": 30,
  "option": {
    "provider": "tencent",
    "speaker": "xiaoyan",
    "volume": 5,
    "speed": 1.0
  }
}
```

#### Play Command
**Purpose:** Plays audio from a URL.

**Fields:**
- `command` (string): Always "play"
- `url` (string): **URL of audio file to play (supports HTTP/HTTPS URLs). This URL will be returned as playId in the trackEnd event.**
- `autoHangup` (boolean, optional): **If true, the call will be automatically hung up after playback is finished.**
- `waitInputTimeout` (number, optional): Maximum time to wait for user input in seconds

```json
{
  "command": "play",
  "url": "http://rustpbx.com/audio.mp3",
  "autoHangup": false,
  "waitInputTimeout": 30
}
```

#### DTMF Command
**Purpose:** Sends one DTMF digit to the remote party.

On SIP/WebRTC legs the digit is sent as an RFC 4733 telephone-event using the payload type negotiated in SDP. If no telephone-event was negotiated, the digit is dropped. Outgoing audio (TTS, playback, bridged audio) is muted while the digit is on the wire and resumes afterwards. DTMF runs on its own track, so it does not interrupt playback and `interrupt` does not stop it. A new `dtmf` command replaces one that is still in progress, so to send several digits, wait for each digit's `trackEnd` before sending the next. To signal the other side of a bridge, send the command to that call's session.

Telephone-event is negotiated automatically and does not need to be listed in `codecs`: `telephone-event/8000` is offered when any 8 kHz codec (PCMU, PCMA, G.722, G.729) is enabled, and `telephone-event/48000` when Opus is. The digit is sent with the telephone-event that shares the negotiated audio codec's clock rate; if the remote side accepted none at that rate, it is dropped.

The digit's progress is reported as `trackStart` and `trackEnd` events with `trackId` `dtmf-track` and the given `playId`. `trackEnd` is sent once the final packet of the digit has been handed to the media layer.

**Fields:**
- `command` (string): Always "dtmf"
- `digit` (string): A single digit: `0-9`, `*`, `#`, `A-D`
- `durationMs` (number, optional): Duration of the digit in milliseconds. Default: `100`.
- `playId` (string, optional): Returned in the `trackStart`/`trackEnd` events of the DTMF track.

```json
{
  "command": "dtmf",
  "digit": "5",
  "durationMs": 100,
  "playId": "notify-answered"
}
```

#### Interrupt Command
**Purpose:** Interrupts current TTS or audio playback.

**Fields:**
- `command` (string): Always "interrupt"
- `graceful` (boolean, optional): If true, waits for the current TTS command to finish playing before stopping. Default: `false`.
- `fadeOutMs` (number, optional): Fade-out duration in milliseconds before stopping playback.

```json
{
  "command": "interrupt",
  "graceful": false
}
```

#### Pause Command
**Purpose:** Pauses current server-side file/TTS playback without ending the track.

Pause targets the current server-side playback track. It freezes playback progress; it does not emit `trackEnd` while paused.

```json
{
  "command": "pause"
}
```

#### Resume Command
**Purpose:** Resumes paused playback.

Resume continues paused server-side file/TTS playback from the paused playback position.

```json
{
  "command": "resume"
}
```

### Call Transfer Commands

#### Refer Command
**Purpose:** Transfers the call to another party (SIP REFER).

**Fields:**
- `command` (string): Always "refer"
- `caller` (string): Caller identity for the transfer
- `callee` (string): Address of Record (AOR) of the transfer target (e.g., sip:bob@rustpbx.com)
- `options` (ReferOption, optional): Transfer configuration
  - `denoise` (boolean, optional): Enable noise reduction
  - `agc` (AGCOption, optional): Enable Automatic Gain Control (AGC); use `{}` for defaults
  - `timeout` (number, optional): Transfer timeout in seconds
  - `moh` (string, optional): Music on hold URL to play during transfer
  - `asr` (TranscriptionOption, optional): Automatic Speech Recognition configuration
    - `provider` (string): ASR provider (e.g., "tencent", "aliyun", "openai")
    - `secretId` (string): Provider secret ID
    - `secretKey` (string): Provider secret key
    - `region` (string, optional): Provider region
    - `model` (string, optional): ASR model to use
  - `autoHangup` (boolean, optional): Automatically hang up after transfer completion
  - `sip` (SipOption, optional): SIP configuration
    - `username` (string): SIP username
    - `password` (string): SIP password
    - `realm` (string): SIP realm/domain
    - `headers` (object, optional): Additional SIP headers

```json
{
  "command": "refer",
  "caller": "sip:alice@rustpbx.com",
  "callee": "sip:charlie@rustpbx.com",
  "options": {
    "denoise": true,
    "agc": {},
    "timeout": 30,
    "moh": "http://rustpbx.com/hold_music.wav",
    "asr": {
      "provider": "tencent",
      "language": "zh-CN",
      "appId": "app_id",
      "secretId": "your_secret_id",
      "secretKey": "your_secret_key",
      "modelType": "16k_zh",
      "bufferSize": 4000,
      "samplerate": 16000,
      "endpoint": "https://api.rustpbx.com",
      "extra": {
        "custom_param": "value"
      },
      "startWhenAnswer": true
    },
    "autoHangup": true,
    "sip": {
      "username": "transfer_user",
      "password": "transfer_password",
      "realm": "rustpbx.com",
      "headers": {
        "X-Transfer-Source": "pbx"
      }
    }
  }
}
```

#### Message Command
**Purpose:** Sends an in-dialog SIP MESSAGE with a MIME body. This is useful for metadata that needs to reach the operator side during an active SIP call; some SIP proxies can forward these messages as SMS.

**Fields:**
- `command` (string): Always "message"
- `body` (string): SIP MESSAGE body to send. `text` is accepted as a deprecated alias.
- `contentType` (string, optional): SIP message content type. Default: `text/plain;charset=utf-8`
- `headers` (object, optional): Additional SIP headers
- `refer` (boolean, optional): If true, send on the active refer dialog instead of the main call dialog

```json
{
  "command": "message",
  "body": "customer_id=12345 status=verified",
  "contentType": "text/plain;charset=utf-8",
  "headers": {
    "X-Meta-Source": "active-call"
  }
}
```

### Audio Bridge Commands

#### Bridge Command
**Purpose:** Connects audio between this active call session and another active call session.

The bridge is a media-only operation. It creates separate internal bridge tracks for the two sessions and forwards audio packets between them. It does not replace the normal server-side track used by TTS/play/refer, and it does not send SIP signaling or hang up either call. Call lifecycle remains controlled by each call's own WebSocket client, SIP peer, or explicit `hangup` command.

**Fields:**
- `command` (string): Always "bridge"
- `targetSessionId` (string): Session ID of the other active call

```json
{
  "command": "bridge",
  "targetSessionId": "session-b"
}
```

**Notes:**
- Send the command on either session's WebSocket after both sessions are established.
- The target session must still be active and must not be the same session.
- Re-sending `bridge` for the same pair replaces the existing bridge tracks for that pair.
- If either call ends, its bridge track stops and the peer bridge task exits; the other call remains active until its own client or SIP peer ends it.

##### Recording across a bridge

A call records its own leg on one channel and everything else (bridged peer, TTS, playback) on the other: own leg left by default, right with `recorder.swapChannels`. By default the recording ends with the call. With `recorder.followBridge: true`, if the call ends while it is still bridged to a live call that is bridged back to it, the recording is handed to that peer and continues:

- the peer's own leg is recorded on the other channel, where the bridged audio was;
- the peer's TTS and playback are recorded on the own channel, in place of the ended call.

The recording ends when the peer ends, or when the peer is bridged to another call. The ended call's call record is sent only once the recording is complete, so its `recorder` entry points to the full file.

#### Unbridge Command
**Purpose:** Removes the audio bridge between this active call session and another active call session.

`unbridge` removes the internal bridge tracks from both sessions when both sessions are active. If the target session has already ended, it removes the local bridge track only. It is safe to send after one side has already hung up.

**Fields:**
- `command` (string): Always "unbridge"
- `targetSessionId` (string): Session ID of the other call

```json
{
  "command": "unbridge",
  "targetSessionId": "session-b"
}
```

### Audio Track Control Commands

#### Mute Command
**Purpose:** Mutes a specific audio track.

**Fields:**
- `command` (string): Always "mute"
- `trackId` (string, optional): Track ID to mute (if not specified, mutes all tracks)

```json
{
  "command": "mute",
  "trackId": "track-123"
}
```

#### Unmute Command
**Purpose:** Unmutes a specific audio track.

**Fields:**
- `command` (string): Always "unmute"
- `trackId` (string, optional): Track ID to unmute (if not specified, unmutes all tracks)

```json
{
  "command": "unmute",
  "trackId": "track-123"
}
```

### Session Management Commands

#### Hangup Command
**Purpose:** Ends the call.

**Fields:**
- `command` (string): Always "hangup"
- `reason` (string, optional): Reason for hanging up
- `initiator` (string, optional): Who initiated the hangup (user, system, etc.)
- `headers` (object, optional): Additional SIP headers to include in the BYE request (SIP calls only)
- `refer` (boolean, optional): If true, hangs up only the referred call instead of the main call

```json
{
  "command": "hangup",
  "reason": "user_requested",
  "initiator": "user",
  "headers": {
    "X-Hangup-Cause": "normal"
  }
}
```

#### History Command
**Purpose:** Adds a conversation history entry.

**Fields:**
- `command` (string): Always "history"
- `speaker` (string): Speaker identifier
- `text` (string): Conversation text

```json
{
  "command": "history",
  "speaker": "user",
  "text": "Hello, I need help with my account"
}
```

### ICE Commands

#### Add Ice Candidate Command
**Purpose:** Trickle ICE - feeds a remote ICE candidate into an already-established WebRTC session, instead of waiting for the caller to gather all candidates before sending the offer.

Client -> server only. The server always answers with a fully-gathered candidate set (server-side gathering is fast), so there's no matching server -> client event; this command exists purely so a WebRTC caller can send its offer immediately and stream candidates in as they're found.

**Fields:**
- `command` (string): Always "addIceCandidate"
- `candidate` (string): ICE candidate string (as produced by `RTCIceCandidate.candidate` in the browser)
- `sdpMid` (string, optional): Media stream identification
- `sdpMLineIndex` (number, optional): Index of the media description this candidate is associated with

```json
{
  "command": "addIceCandidate",
  "candidate": "candidate:842163049 1 udp 1677729535 10.0.0.1 54321 typ host",
  "sdpMid": "0",
  "sdpMLineIndex": 0
}
```

**Notes:**
- Only meaningful once the initial offer/answer has already been exchanged (i.e. after `invite`/`accept`).
- Applies to whichever track on the session is WebRTC-backed; a no-op on other track types.

#### Renegotiate Command
**Purpose:** Applies a new SDP offer to an already-established WebRTC session without recreating its track - e.g. an ICE restart (`RTCPeerConnection.restartIce()` + `createOffer()`) after the caller's network changed. DTLS/SRTP state is kept, so media resumes on the new path once ICE reconnects.

The new answer is delivered as an [`answer`](#answer-event) event, same as for the initial `invite`.

**Fields:**
- `command` (string): Always "renegotiate"
- `offer` (string): SDP offer

```json
{
  "command": "renegotiate",
  "offer": "v=0\r\no=- 123456789 3 IN IP4 127.0.0.1\r\n..."
}
```

**Notes:**
- Only valid once the initial offer/answer has already been exchanged; fails otherwise.
- An offer carrying new `ice-ufrag`/`ice-pwd` restarts ICE on the server side too, so the answer carries fresh credentials.
- A candidate sent before the PeerConnection exists is rejected with an error.

### CallOption Object Structure

The `CallOption` object is used in `invite` and `accept` commands and contains the following fields:

```json
{
  "denoise": true,
  "agc": {},
  "offer": "SDP offer string",
  "callee": "sip:callee@rustpbx.com",
  "caller": "sip:caller@rustpbx.com",
  "recorder": {
    "recorderFile": "/path/to/recording.wav",
    "samplerate": 16000,
    "ptime": 200
  },
  "asr": {
    "provider": "tencent",
    "language": "zh-CN",
    "appId": "app_id",
    "secretId": "your_secret_id",
    "secretKey": "your_secret_key",
    "modelType": "16k_zh",
    "bufferSize": 4000,
    "samplerate": 16000,
    "endpoint": "https://api.rustpbx.com",
    "extra": {
      "custom_param": "value"
    },
    "startWhenAnswer": true
  },
  "vad": {
    "type": "webrtc",
    "samplerate": 16000,
    "speechPadding": 250,
    "silencePadding": 100,
    "ratio": 0.5,
    "voiceThreshold": 0.5,
    "minLevelDbfs": null,
    "maxBufferDurationSecs": 50,
    "silenceTimeout": null,
    "endpoint": null,
    "secretKey": null,
    "secretId": null
  },
  "tts": {
    "samplerate": 16000,
    "provider": "tencent",
    "speed": 1.0,
    "appId": "app_id",
    "secretId": "your_secret_id",
    "secretKey": "your_secret_key",
    "volume": 5,
    "speaker": "1345",
    "codec": "pcm",
    "subtitle": true,
    "emotion": "neutral",
    "endpoint": "https://api.rustpbx.com",
    "extra": {
      "custom_param": "value"
    },
    "cacheKey": "cache_key_example"
  },
  "mediaPass": {
    "url": "ws://localhost:9090/media",
    "inputSampleRate": 16000,
    "outputSampleRate": 16000,
    "packetSize": 2560
  },
  "handshakeTimeout": 30,
  "enableIpv6": false,
  "enableIceLite": false,
  "inactivityTimeout": 50,
  "ambiance": {
    "path": "./config/office.wav",
    "duckLevel": 0.1,
    "normalLevel": 0.3
  },
  "ringbackDetection": {
    "enabled": true,
    "confidenceThreshold": 0.8
  },
  "sampleRate": 8000,
  "sip": {
    "username": "user",
    "password": "password",
    "realm": "rustpbx.com",
    "headers": {
      "X-Custom-Header": "value"
    }
  },
  "extra": {
    "custom_field": "custom_value"
  },
  "codec": "g722",
  "eou": {
    "type": "tencent",
    "endpoint": "https://api.rustpbx.com",
    "secretKey": "your_secret_key",
    "secretId": "your_secret_id",
    "timeout": 5000
  }
}
```

**CallOption Fields:**
- `denoise` (boolean, optional): Enable noise reduction for audio processing
- `sampleRate` (number, optional): Internal pipeline sample rate for the whole call. `8000` runs the media pipeline — subscribe output, recording, monitor taps, VAD/denoise/AGC/ASR input and the media-pass uplink — at 8 kHz (an 8 kHz PCMU call then has zero resampling end to end). Anything else uses the default 16 kHz. Only `8000` and `16000` are accepted; VAD and the offline sensevoice ASR resample to their own 16 kHz model rate internally, other components consume the pipeline rate directly. Set it consistently on `ringing`/`accept`/`invite`.
- `agc` (AGCOption, optional): Enable Automatic Gain Control (AGC); use `{}` for defaults or specify fields
- `offer` (string, optional): SDP offer string for WebRTC/SIP negotiation
- `callee` (string, optional): Callee's SIP URI or phone number (e.g., "sip:bob@rustpbx.com")
- `caller` (string, optional): Caller's SIP URI or phone number (e.g., "sip:alice@rustpbx.com")
- `recorder` (RecorderOption, optional): Call recording configuration
  - `recorderFile` (string): Path to the recording file
  - `samplerate` (number): Recording sample rate in Hz (default: follows the call's `sampleRate`, i.e. 16000 or 8000)
  - `ptime` (number): Packet time in milliseconds (default: 200)
  - `nativeSamplerate` (boolean, optional): Record at the source's native sample rate instead of 16 kHz
  - `swapChannels` (boolean, optional): Put the session's own leg on the right channel and everything else (bridged peer, TTS, playback) on the left. Default layout is own leg left.
  - `followBridge` (boolean, optional): Keep recording after this call ends while it is bridged; see [Recording across a bridge](#recording-across-a-bridge)
- `asr` (TranscriptionOption, optional): Automatic Speech Recognition configuration
  - `provider` (string): ASR provider ("tencent", "aliyun", "deepgram", "sensevoice")
  - `language` (string, optional): Language code (e.g., "zh-CN", "en-US")
  - `appId` (string, optional): Application ID for the ASR service
  - `secretId` (string, optional): Secret ID for authentication
  - `secretKey` (string, optional): Secret key for authentication
  - `modelType` (string, optional): ASR model type (e.g., "16k_zh", "8k_en"). With `sampleRate: 8000` pick an 8 kHz model (e.g. `8k_zh`) so the provider receives the pipeline audio without resampling; the offline `sensevoice` provider resamples to 16 kHz internally.
  - `bufferSize` (number, optional): Audio buffer size in bytes
  - `samplerate` (number, optional): Audio sample rate for ASR processing
  - `endpoint` (string, optional): Custom ASR service endpoint URL
  - `extra` (object, optional): Additional provider-specific parameters
  - `startWhenAnswer` (boolean, optional): Start ASR when call is answered
- `agc` (AGCOption, optional): Automatic Gain Control configuration (WebRTC AGC2); use `{}` for defaults. Requires `vad` to be configured upstream — AGC reads the per-frame speech probability written by the VAD.
  - `headroomDb` (number, optional): Target headroom below 0 dBFS in dB (default: 5.0)
  - `maxGainDb` (number, optional): Maximum gain in dB (default: 50.0)
  - `initialGainDb` (number, optional): Initial gain in dB applied before the speech-level estimator is confident (default: 15.0)
  - `maxGainChangeDbPerSecond` (number, optional): Maximum gain change in dB per second — controls both attack and release (default: 6.0)
  - `maxOutputNoiseLevelDbfs` (number, optional): Noise floor cap in dBFS above which AGC will not amplify (default: -50.0)
  - `adjacentSpeechFramesThreshold` (number, optional): Number of consecutive 10 ms speech sub-frames required before gain increase is allowed (default: 12, ≈120 ms)
  - `enableLimiter` (boolean, optional): Run the soft-knee limiter after the adaptive gain stage (default: true)
- `vad` (VADOption, optional): Voice Activity Detection configuration
  - `type` (string): VAD algorithm type ("silero")
  - `samplerate` (number): Audio sample rate for VAD processing (default: 16000)
  - `speechPadding` (number): Padding before speech detection in milliseconds (default: 250)
  - `silencePadding` (number): Padding after silence detection in milliseconds (default: 100)
  - `ratio` (number): Voice detection ratio threshold (default: 0.5)
  - `voiceThreshold` (number): Voice energy threshold (default: 0.5)
  - `minLevelDbfs` (number, optional): Minimum RMS audio level in dBFS (e.g., `-40`) below which audio is never treated as speech; held over the last ~320 ms so quiet word endings are kept (`"silero"` only, disabled by default)
  - `maxBufferDurationSecs` (number): Maximum buffer duration in seconds (default: 50)
  - `silenceTimeout` (number, optional): Timeout for silence detection in milliseconds
  - `endpoint` (string, optional): Custom VAD service endpoint
  - `secretKey` (string, optional): Secret key for VAD service authentication
  - `secretId` (string, optional): Secret ID for VAD service authentication
- `tts` (SynthesisOption, optional): Text-to-Speech configuration
  - `samplerate` (number, optional): TTS output sample rate in Hz
  - `provider` (string, optional): TTS provider ("tencent", "tencent_basic", "aliyun", "deepgram", "60db", "supertonic", "voiceapi"). Default: "aliyun" for Chinese (zh), "supertonic" for English (en).
  - `speed` (number, optional): Speech speed multiplier (default: 1.0)
  - `appId` (string, optional): Application ID for TTS service
  - `secretId` (string, optional): Secret ID for authentication
  - `secretKey` (string, optional): Secret key for authentication
  - `volume` (number, optional): Speech volume level (1-10)
  - `speaker` (string, optional): Voice speaker name (e.g., "xiaoyan", "xiaoyun")
  - `codec` (string, optional): Audio codec for TTS output
  - `subtitle` (boolean, optional): Enable subtitle generation
  - `emotion` (string, optional): Speech emotion ("neutral", "sad", "happy", "angry", "fear", "news", "story", "radio", "poetry", "call", "sajiao", "disgusted", "amaze", "peaceful", "exciting", "aojiao", "jieshuo")
  - `endpoint` (string, optional): Custom TTS service endpoint URL
  - `extra` (object, optional): Additional provider-specific parameters
  - `maxConcurrentTasks` (number,optional): Max Concurrent tasks for non streaming tts cmd
- `mediaPass` (MediaPassOption, optional): Media pass-through configuration for external audio processing
  - `url` (string): WebSocket URL for media streaming
  - `inputSampleRate` (number): Sample rate of audio received from WebSocket server
  - `outputSampleRate` (number): Sample rate of audio sent to WebSocket server
  - `packetSize` (number, optional): Packet size sent to WebSocket server in bytes (default: 2560)
- `subscribe` (boolean, optional): Enable real-time audio subscription for non-WebSocket calls (SIP/WebRTC). If true, audio will be pushed via the control WebSocket using binary frames with a 1-byte track header (0x00 for caller, 0x01 for callee).
- `monitor` (MonitorOption, optional): Side-path audio distribution. Dials out to an external WebSocket and mirrors **both legs' audio** (caller uplink + agent downlink) as one-way binary frames. Works with or without `mediaPass`, and never touches the main media path. See `docs/features/monitor.zh.md`.
  - `url` (string): WebSocket URL to dial out to (e.g. `ws://asr-server:9000/audio`). A `session_id` query parameter is appended automatically.
  - `bufferSize` (number, optional): Target size in bytes of each pushed binary frame (PCM16, excluding the 1-byte leg prefix). Omitted/0 forwards each tapped frame as-is (~20 ms).
  - `ptime` (number, optional): Interval in milliseconds at which partially filled buffers are flushed. Omitted/0 disables the timer.
  - `headers` (object, optional): Extra HTTP headers for the WebSocket handshake (e.g. `Authorization`).
- `handshakeTimeout` (number, optional): Timeout for connection handshake in seconds (e.g., 30)
- `enableIpv6` (boolean, optional): Enable IPv6 support for networking
- `enableIceLite` (boolean, optional): Enable ICE lite mode for WebRTC media
- `inactivityTimeout` (number, optional): Timeout for audio inactivity in seconds
- `rtpTimeout` (number, optional): Incoming RTC audio sample timeout in seconds, shared by Invite and Accept. Omitted, `null`, or `0` disables it (default). Starts once the call is answered (by us or by the peer), emits an informational `rtpTimeout` event, and does not hang up.
- `ambiance` (AmbianceOption, optional): Background audio mixing configuration
  - `path` (string): Path to background audio file
  - `duckLevel` (number, optional): Volume reduction when AI speaks (default: 0.1)
  - `normalLevel` (number, optional): Default background volume (default: 0.3)
  - `transitionSpeed` (number, optional): Speed of volume transition (default: 0.01)
- `ringbackDetection` (RingbackDetectionOption, optional): Ringback tone detection configuration
  - `enabled` (boolean): Enable ringback detection
  - `modelWeightsPath` (string, optional): Path to classifier weights (default: "./telcoclassifier_weights.bin"). The file is loaded and shared process-wide once per path, not per call.
  - `confidenceThreshold` (number, optional): Detection confidence threshold (default: 0.5)
  - `minBufferSecs` (number, optional): Audio to accumulate before the first inference (default: 6.0). Detection only starts once the call reports early media; the model input is a fixed 6 s window, so values below 6 s behave like 6 s.
  - `detectionIntervalSecs` (number, optional): Seconds between two inferences (default: 2.0)
  - `onStateChangeOnly` (boolean, optional): Only emit `ringbackState` when the state changes (default: true)
  - `slidingWindowSize` (number, optional): Results kept for majority voting (default: 6)
  - `finalConfidenceThreshold` (number, optional): Confidence that finalizes the detection immediately (default: 0.9)
  - `inferenceThreads` (number, optional): Upper bound for inference worker threads (process-wide, first initialization wins; default half the available cores, also settable with `RINGBACK_INFERENCE_THREADS`). All calls share this pool: lanes are spawned on demand and retired after ~30 s idle, so this caps ringback detection at that many cores; when the pool is saturated, older detection intervals are skipped instead of queueing.
- `realtime` (RealtimeOption, optional): Realtime API configuration for full-duplex streaming
  - `provider` (string): Realtime provider ("openai", "azure")
  - `model` (string, optional): Model name
  - `apiKey` (string, optional): API key for the realtime provider
  - `turnDetection` (object, optional): Turn detection configuration (passed through to provider)
  - `tools` (array, optional): Function tools for the realtime session
- `sip` (SipOption, optional): SIP protocol configuration
  - `username` (string): SIP username for authentication
  - `password` (string): SIP password for authentication
  - `realm` (string): SIP realm/domain
  - `headers` (object, optional): Additional SIP headers as key-value pairs
- `extra` (object, optional): Additional custom parameters as key-value pairs
- `codec` (string, optional): Audio codec for WebSocket calls ("pcmu", "pcma", "g722", "pcm")
- `eou` (EouOption, optional): End of Utterance detection configuration
  - `type` (string, optional): EOU detection provider
  - `endpoint` (string, optional): Custom EOU service endpoint URL
  - `secretKey` (string, optional): Secret key for EOU service authentication
  - `secretId` (string, optional): Secret ID for EOU service authentication
  - `timeout` (number, optional): Maximum timeout for EOU detection in milliseconds

### ReferOption Object Structure

The `ReferOption` object is used in the `refer` command and contains the following fields:

```json
{
  "denoise": true,
  "timeout": 30,
  "moh": "http://rustpbx.com/hold_music.wav",
  "asr": {
    "provider": "tencent",
    "language": "zh-CN",
    "appId": "app_id",
    "secretId": "your_secret_id",
    "secretKey": "your_secret_key",
    "modelType": "16k_zh",
    "bufferSize": 4000,
    "samplerate": 16000,
    "endpoint": "https://api.rustpbx.com",
    "extra": {
      "custom_param": "value"
    },
    "startWhenAnswer": true
  },
  "autoHangup": true,
  "sip": {
    "username": "transfer_user",
    "password": "transfer_password",
    "realm": "rustpbx.com",
    "headers": {
      "X-Transfer-Source": "pbx"
    }
  }
}
```

**Fields:**
- `denoise` (boolean, optional): Enable noise reduction during transfer
- `agc` (AGCOption, optional): Enable Automatic Gain Control (AGC); use `{}` for defaults or specify fields
- `timeout` (number, optional): Transfer timeout in seconds
- `moh` (string, optional): Music on hold URL to play during transfer
- `asr` (TranscriptionOption, optional): Automatic Speech Recognition configuration
- `autoHangup` (boolean, optional): Automatically hang up after transfer completion
- `sip` (SipOption, optional): SIP configuration for the transfer

## WebSocket Events

Events are received as JSON messages from the server. All timestamps are in milliseconds. Each event contains an `event` field that indicates the event type, and most events include a `trackId` field to identify the associated audio track.

### Call Lifecycle Events

#### Incoming Event
**Triggered when:** An incoming call is received (SIP calls only).

**Fields:**
- `event` (string): Always "incoming"
- `trackId` (string): **Unique identifier for the audio track. Used to identify which track generated this event.**
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `caller` (string): Caller's SIP URI or phone number
- `callee` (string): Callee's SIP URI or phone number
- `sdp` (string): SDP offer from the caller

```json
{
  "event": "incoming",
  "trackId": "track-abc123",
  "timestamp": 1640995200000,
  "caller": "sip:alice@rustpbx.com",
  "callee": "sip:bob@rustpbx.com",
  "sdp": "v=0\r\no=- 1234567890 2 IN IP4 127.0.0.1\r\n..."
}
```

#### Answer Event
**Triggered when:** Call is answered and SDP negotiation is complete.

**Fields:**
- `event` (string): Always "answer"
- `trackId` (string): **Unique identifier for the audio track.**
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `sdp` (string): SDP answer from the server

```json
{
  "event": "answer",
  "trackId": "track-abc123",
  "timestamp": 1640995200000,
  "sdp": "v=0\r\no=- 1234567890 2 IN IP4 127.0.0.1\r\n..."
}
```

#### Reject Event
**Triggered when:** Call is rejected.

**Fields:**
- `event` (string): Always "reject"
- `trackId` (string): **Unique identifier for the audio track.**
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `reason` (string): Reason for rejection
- `code` (number, optional): SIP response code

```json
{
  "event": "reject",
  "trackId": "track-abc123",
  "timestamp": 1640995200000,
  "reason": "Busy",
  "code": 486
}
```

#### MediaReady Event
**Triggered when:** Media layer is ready for audio processing (after SDP negotiation completes).

**Fields:**
- `event` (string): Always "mediaReady"
- `trackId` (string): **Unique identifier for the audio track.**
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch

```json
{
  "event": "mediaReady",
  "trackId": "track-abc123",
  "timestamp": 1640995200000
}
```

#### Ringing Event
**Triggered when:** Call is ringing (SIP calls only).

**Fields:**
- `event` (string): Always "ringing"
- `trackId` (string): **Unique identifier for the audio track.**
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `earlyMedia` (boolean): Whether early media is available

```json
{
  "event": "ringing",
  "trackId": "track-abc123",
  "timestamp": 1640995200000,
  "earlyMedia": false
}
```

#### Hangup Event
**Triggered when:** Call is ended.

**Fields:**
- `event` (string): Always "hangup"
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `reason` (string, optional): Reason for hangup
- `initiator` (string, optional): Who initiated the hangup (user, system, etc.)
- `startTime` (string): ISO 8601 timestamp when call started
- `hangupTime` (string): ISO 8601 timestamp when call ended
- `answerTime` (string, optional): ISO 8601 timestamp when call was answered
- `ringingTime` (string, optional): ISO 8601 timestamp when call started ringing
- `from` (Attendee, optional): Information about the caller
- `to` (Attendee, optional): Information about the callee
- `extra` (object, optional): Additional call metadata

```json
{
  "event": "hangup",
  "timestamp": 1640995200000,
  "reason": "user_requested",
  "initiator": "user",
  "startTime": "2024-01-01T12:00:00Z",
  "hangupTime": "2024-01-01T12:05:30Z",
  "answerTime": "2024-01-01T12:00:05Z",
  "ringingTime": "2024-01-01T12:00:02Z",
  "from": {
    "username": "alice",
    "realm": "rustpbx.com",
    "source": "sip:alice@rustpbx.com"
  },
  "to": {
    "username": "bob",
    "realm": "rustpbx.com", 
    "source": "sip:bob@rustpbx.com"
  },
  "extra": {
    "call_quality": "good",
    "network_type": "wifi"
  }
}
```

### Media Processing Events

#### RingbackState Event
**Triggered when:** Ringback detection state changes.

**Fields:**
- `event` (string): Always "ringbackState"
- `trackId` (string): **Unique identifier for the audio track.**
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `state` (string): Current ringback state
- `stateIndex` (number): State sequence index
- `confidence` (number): Detection confidence (0.0–1.0)
- `prevState` (string, optional): Previous ringback state
- `prevConfidence` (number, optional): Previous detection confidence
- `isFinal` (boolean): Whether this is the final detection result

```json
{
  "event": "ringbackState",
  "trackId": "track-abc123",
  "timestamp": 1640995200000,
  "state": "ringing",
  "stateIndex": 3,
  "confidence": 0.92,
  "prevState": "unknown",
  "prevConfidence": 0.5,
  "isFinal": false
}
```

### Voice Activity Detection Events

#### Speaking Event
**Triggered when:** Voice activity detection detects speech start.

**Fields:**
- `event` (string): Always "speaking"
- `trackId` (string): **Unique identifier for the audio track.**
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `startTime` (number): When speech started in milliseconds since Unix epoch
- `isFiller` (boolean, optional): Whether this speech segment is a filler word
- `confidence` (number, optional): Confidence score of the voice detection (0.0–1.0)

```json
{
  "event": "speaking",
  "trackId": "track-abc123",
  "timestamp": 1640995200000,
  "startTime": 1640995200000,
  "isFiller": false,
  "confidence": 0.95
}
```

#### Silence Event
**Triggered when:** Voice activity detection detects silence.

**Fields:**
- `event` (string): Always "silence"
- `trackId` (string): **Unique identifier for the audio track.**
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `startTime` (number): When silence started in milliseconds since Unix epoch
- `duration` (number): Duration of silence in milliseconds

```json
{
  "event": "silence",
  "trackId": "track-abc123",
  "timestamp": 1640995200000,
  "startTime": 1640995195000,
  "duration": 5000
}
```

### AI and Speech Processing Events

#### Answer Machine Detection Event
**Triggered when:** Answer machine detection algorithm identifies automated response.

**Fields:**
- `event` (string): Always "answerMachineDetection"
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `startTime` (number): Detection window start time in milliseconds since Unix epoch
- `endTime` (number): Detection window end time in milliseconds since Unix epoch
- `text` (string): Detected automated message text

```json
{
  "event": "answerMachineDetection",
  "timestamp": 1640995200000,
  "startTime": 1640995200000,
  "endTime": 1640995205000,
  "text": "Hello, you have reached ABC Company. Please leave a message..."
}
```

#### EOU (End of Utterance) Event
**Triggered when:** End of utterance detection identifies when user has finished speaking.

**Fields:**
- `event` (string): Always "eou"
- `trackId` (string): **Unique identifier for the audio track.**
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `completed` (boolean): Whether the utterance was completed normally
- `interruptPoint` (string, optional): Position in TTS subtitle text where the interruption occurred

```json
{
  "event": "eou",
  "trackId": "track-abc123",
  "timestamp": 1640995200000,
  "completed": true,
  "interruptPoint": null
}
```

#### ASR Final Event
**Triggered when:** ASR provides final transcription result.

**Fields:**
- `event` (string): Always "asrFinal"
- `trackId` (string): **Unique identifier for the audio track.**
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `index` (number): ASR result sequence number
- `startTime` (number, optional): Start time of speech in milliseconds since Unix epoch
- `endTime` (number, optional): End time of speech in milliseconds since Unix epoch
- `text` (string): Final transcribed text
- `isFiller` (boolean, optional): Whether this result is a filler word
- `confidence` (number, optional): Confidence score (0.0–1.0)
- `taskId` (string, optional): ASR provider task identifier

```json
{
  "event": "asrFinal",
  "trackId": "track-abc123",
  "timestamp": 1640995200000,
  "index": 1,
  "startTime": 1640995200000,
  "endTime": 1640995205000,
  "text": "Hello, how can I help you today?",
  "isFiller": false,
  "confidence": 0.98,
  "taskId": "asr-task-001"
}
```

#### ASR Delta Event
**Triggered when:** ASR provides partial transcription result (streaming mode).

**Fields:**
- `event` (string): Always "asrDelta"
- `trackId` (string): **Unique identifier for the audio track.**
- `index` (number): ASR result sequence number
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `startTime` (number, optional): Start time of speech in milliseconds since Unix epoch
- `endTime` (number, optional): End time of speech in milliseconds since Unix epoch
- `text` (string): Partial transcribed text
- `isFiller` (boolean, optional): Whether this result is a filler word
- `confidence` (number, optional): Confidence score (0.0–1.0)
- `taskId` (string, optional): ASR provider task identifier

```json
{
  "event": "asrDelta",
  "trackId": "track-abc123",
  "index": 1,
  "timestamp": 1640995200000,
  "startTime": 1640995200000,
  "endTime": 1640995203000,
  "text": "Hello, how can",
  "isFiller": false,
  "confidence": 0.85
}
```

### Audio Track Events

#### Track Start Event
**Triggered when:** Audio track starts (TTS, file playback, etc.).

**Fields:**
- `event` (string): Always "trackStart"
- `trackId` (string): **Unique identifier for the audio track.**
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `playId` (string, optional): **For TTS command, this is the playId from the TTS command. For Play command, this is the URL from the Play command.**

```json
{
  "event": "trackStart",
  "trackId": "track-tts-456",
  "timestamp": 1640995200000,
  "playId": "llm-001"
}
```

#### Track End Event
**Triggered when:** Audio track ends (TTS finished, file playback finished, etc.).

**Fields:**
- `event` (string): Always "trackEnd"
- `trackId` (string): **Unique identifier for the audio track.**
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `duration` (number): Duration of track in milliseconds
- `ssrc` (number): RTP Synchronization Source identifier
- `playId` (string, optional): **For TTS command, this is the playId from the TTS command. For Play command, this is the URL from the Play command.**

```json
{
  "event": "trackEnd",
  "trackId": "track-tts-456",
  "timestamp": 1640995230000,
  "duration": 30000,
  "ssrc": 1234567890,
  "playId": "llm-001"
}
```

#### Interruption Event
**Triggered when:** Current playback is interrupted by user input or another command.

**Fields:**
- `event` (string): Always "interruption"
- `trackId` (string): **Unique identifier for the audio track.**
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `playId` (string, optional): **For TTS command, this is the playId from the TTS command. For Play command, this is the URL from the Play command.**
- `subtitle` (string, optional): Current TTS text being played when interrupted
- `position` (number, optional): Word index position in the subtitle when interrupted
- `totalDuration` (number): Total duration of the TTS content in milliseconds
- `current` (number): Elapsed time since start of TTS when interrupted in milliseconds

```json
{
  "event": "interruption",
  "trackId": "track-tts-456",
  "timestamp": 1640995215000,
  "playId": "llm-001",
  "subtitle": "Hello, this is a long message that was interrupted",
  "position": 5,
  "totalDuration": 30000,
  "current": 15000
}
```

### User Input Events

#### DTMF Event
**Triggered when:** DTMF tone is detected.

**Fields:**
- `event` (string): Always "dtmf"
- `trackId` (string): **Unique identifier for the audio track.**
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `digit` (string): DTMF digit (0-9, *, #, A-D)

```json
{
  "event": "dtmf",
  "trackId": "track-abc123",
  "timestamp": 1640995200000,
  "digit": "1"
}
```

### Call Transfer Events

#### TransferRequest Event
**Triggered when:** An in-dialog SIP REFER (transfer) request is received.

The server replies `202 Accepted` and opens the RFC 3515 implicit
subscription: it immediately sends `NOTIFY (100 Trying / Subscription-State:
active)` on the parent dialog, and a final `NOTIFY` with
`Subscription-State: terminated` once the transfer attempt finishes
(success: sipfrag `SIP/2.0 200 OK`; failure: the actual status code, e.g.
`SIP/2.0 486 Busy Here`).

When `auto_refer` is enabled (default), the call is transferred
automatically: the server dials `referTo` and bridges the media. With
`auto_refer = false` the subscription is closed with a `403` NOTIFY and
handling is left to the websocket client.

**Fields:**
- `event` (string): Always "transferRequest"
- `trackId` (string): **Unique identifier for the audio track.**
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `referTo` (string): SIP URI of the transfer target
- `referredBy` (string, optional): SIP URI of the transfer initiator

```json
{
  "event": "transferRequest",
  "trackId": "track-abc123",
  "timestamp": 1640995200000,
  "referTo": "sip:operator@domain.com",
  "referredBy": "sip:ivr@domain.com"
}
```

#### Message Event (Inbound SIP MESSAGE)
**Triggered when:** An in-dialog SIP MESSAGE is received during an active call.

**Fields:**
- `event` (string): Always "message"
- `trackId` (string): **Unique identifier for the audio track.**
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `body` (string): Message body content
- `contentType` (string, optional): MIME content type of the message

```json
{
  "event": "message",
  "trackId": "track-abc123",
  "timestamp": 1640995200000,
  "body": "customer_id=12345",
  "contentType": "text/plain;charset=utf-8"
}
```

### System Events

#### Ping Event
**Triggered when:** Server sends a periodic heartbeat to keep the connection alive.

**Fields:**
- `event` (string): Always "ping"
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `payload` (string, optional): ISO 8601 timestamp of the ping

> The client should respond with a WebSocket Pong frame (this is handled automatically by most WebSocket clients). The server sends a Ping every `ping_interval` seconds (default: 20). Set `ping_interval=0` to disable.

```json
{
  "event": "ping",
  "timestamp": 1640995200000,
  "payload": "2024-01-01T12:00:00Z"
}
```

#### Hold Event
**Triggered when:** A call is placed on hold or taken off hold.

**Fields:**
- `event` (string): Always "hold"
- `trackId` (string): **Unique identifier for the audio track.**
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `onHold` (boolean): `true` if call is now on hold, `false` if taken off hold

```json
{
  "event": "hold",
  "trackId": "track-abc123",
  "timestamp": 1640995200000,
  "onHold": true
}
```

#### RtpTimeout Event
**Triggered when:** An established RTC track receives no incoming audio samples for `rtpTimeout` seconds. Silent audio samples count as activity. The monitor checks once per second, including when no first sample has arrived. It starts when the call is answered (Accept, or the peer's final answer to our Invite; early media does not count) and is suspended while the remote SDP disables audio or indicates `recvonly`/`inactive`. An `rtpTimeout` given on Accept replaces the one from an earlier Ringing.

Emitted once per inactivity period. Receiving another sample rearms the monitor. The client decides whether to send a Hangup command; this event itself never closes the call. INVITE signaling/handshake timeouts are separate.

```json
{
  "event": "rtpTimeout",
  "trackId": "track-abc123",
  "timestamp": 1640995200000,
  "timeout": 30
}
```

`timeout` is the configured threshold in seconds. `timestamp` is milliseconds since Unix epoch.

For client-controlled hangup, set `"rtpTimeout": 30` and `"inactivityTimeout": 0` in the Invite or Accept `option`. The existing `inactivityTimeout` remains independent and can otherwise hang up automatically.

#### Inactivity Event
**Triggered when:** Audio inactivity timeout expires (no audio activity detected for `inactivityTimeout` seconds).

**Fields:**
- `event` (string): Always "inactivity"
- `trackId` (string): **Unique identifier for the audio track.**
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch

```json
{
  "event": "inactivity",
  "trackId": "track-abc123",
  "timestamp": 1640995200000
}
```

#### FunctionCall Event
**Triggered when:** A function/tool call is made by the AI agent (Playbook mode).

**Fields:**
- `event` (string): Always "functionCall"
- `trackId` (string): **Unique identifier for the audio track.**
- `callId` (string): Unique identifier for this function call
- `name` (string): Name of the function being called
- `arguments` (string): JSON-encoded arguments string for the function
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch

```json
{
  "event": "functionCall",
  "trackId": "track-abc123",
  "callId": "call-uuid-123",
  "name": "get_weather",
  "arguments": "{\"city\": \"Beijing\"}",
  "timestamp": 1640995200000
}
```

#### Metrics Event
**Triggered when:** Performance metrics are available.

**Fields:**
- `event` (string): Always "metrics"
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `key` (string): Metric key (e.g., "ttfb.asr.tencent", "completed.asr.tencent")
- `duration` (number): Duration in milliseconds
- `data` (object): Additional metric data

```json
{
  "event": "metrics",
  "timestamp": 1640995200000,
  "key": "ttfb.asr.tencent",
  "duration": 150,
  "data": {
    "index": 1,
    "provider": "tencent",
    "model": "16k_zh"
  }
}
```

#### Error Event
**Triggered when:** An error occurs during processing.

**Fields:**
- `event` (string): Always "error"
- `trackId` (string): **Unique identifier for the audio track.**
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `sender` (string): Component that generated the error (asr, tts, media, etc.)
- `error` (string): Error message description
- `code` (number, optional): Error code

```json
{
  "event": "error",
  "trackId": "track-abc123",
  "timestamp": 1640995200000,
  "sender": "asr",
  "error": "Connection timeout to ASR service",
  "code": 408
}
```

#### Add History Event
**Triggered when:** A conversation history entry is added.

**Fields:**
- `event` (string): Always "addHistory"
- `sender` (string, optional): Component that added the history entry
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `speaker` (string): Speaker identifier (user, assistant, system, etc.)
- `text` (string): Conversation text

```json
{
  "event": "addHistory",
  "sender": "system",
  "timestamp": 1640995200000,
  "speaker": "user",
  "text": "Hello, I need help with my account"
}
```

#### Custom Event
**Triggered when:** External systems send custom JSON data to the call session.

**Fields:**
- `event` (string): Always "custom"
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `sender` (string, optional): Component that generated the custom event
- `data` (object): Custom JSON payload

```json
{
  "event": "custom",
  "timestamp": 1640995200000,
  "sender": "external_service",
  "data": {
    "action": "update_context",
    "value": "customer_premium"
  }
}
```

#### Binary Event (Audio Data)
**Triggered when:** Binary audio data is sent (WebSocket calls or calls with `subscribe: true`).

**Fields:**
- `event` (string): Always "binary"
- `trackId` (string): **Unique identifier for the audio track.** For subscribed SIP/WebRTC calls, Caller uses `server-side-trackid`, Callee uses the session ID.
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `data` (array): Binary audio data bytes. In `subscribe` mode, the first byte is the track index (0 for Caller, 1 for Callee) followed by original PCM data.

```json
{
  "event": "binary",
  "trackId": "track-abc123",
  "timestamp": 1640995200000,
  "data": [/* binary audio data array */]
}
```

#### Other Event
**Triggered when:** Custom or extension events are generated.

**Fields:**
- `event` (string): Always "other"
- `trackId` (string): **Unique identifier for the audio track.**
- `timestamp` (number): Event timestamp in milliseconds since Unix epoch
- `sender` (string): Component that generated the event
- `extra` (object, optional): Additional event data as key-value pairs

```json
{
  "event": "other",
  "trackId": "track-abc123",
  "timestamp": 1640995200000,
  "sender": "custom_plugin",
  "extra": {
    "custom_field": "custom_value",
    "plugin_version": "1.0.0"
  }
}
```

### Attendee Object Structure

The `Attendee` object appears in call events and contains participant information:

```json
{
  "username": "alice",
  "realm": "rustpbx.com",
  "source": "sip:alice@rustpbx.com"
}
```

**Fields:**
- `username` (string): Username portion of the SIP URI
- `realm` (string): Domain/realm portion of the SIP URI  
- `source` (string): Full SIP URI or phone number

## REST API Endpoints

### 4. List Active Calls

**Endpoint:** `GET /list`

**Description:** Returns a list of all currently active calls.

**Parameters:** None

**Response:**
```json
{
  "active_calls": [
    {
      "id": "s.session-id",
      "callType": "webrtc",
      "cs.option": { ... },
      "ringTime": "2024-01-01T12:00:02Z",
      "startTime": "2024-01-01T12:00:05Z"
    }
  ]
}
```

**Usage:**
```bash
curl http://localhost:8080/list
```

### 5. Kill Call

**Endpoint:** `GET /kill/{id}`

**Description:** Terminates a specific active call by its session ID.

**Parameters:**
- `id` (path parameter, string): The session ID of the call to terminate.

**Response:**
```json
{ "status": "killed", "id": "s.session123" }
```

If the session is not found:
```json
{ "status": "not_found", "id": "s.session123" }
```

**Usage:**
```bash
curl http://localhost:8080/kill/s.session123
```

### 6. Send Command

**Endpoint:** `POST /command/{id}`

**Description:** Sends a command to a specific active call by its session ID. Accepts the same command objects as the WebSocket command interface.

**Parameters:**
- `id` (path parameter, string): The session ID of the target call.

**Request Body:** A command object (see [WebSocket Commands](#websocket-commands) for the full list).

```json
{ "command": "tts", "text": "Hello, how can I help you?" }
```

**Response:**
```json
{ "status": "sent", "id": "s.session123" }
```

If the session is not found:
```json
{ "status": "not_found", "id": "s.session123" }
```

**Usage:**
```bash
curl -X POST http://localhost:8080/command/s.session123 \
  -H "Content-Type: application/json" \
  -d '{"command": "hangup", "reason": "normal", "initiator": "server"}'
```

### 7. Get ICE Servers

**Endpoint:** `GET /iceservers`

**Description:** Returns ICE servers configuration for WebRTC connections.

**Parameters:** None

**Response:**
```json
[
  {
    "urls": ["stun:stun.l.google.com:19302"],
    "username": null,
    "credential": null
  },
  {
    "urls": ["turn:restsend.com:3478"],
    "username": "username",
    "credential": "password"
  }
]
```

**Usage:**
```bash
curl http://localhost:8080/iceservers
```

### 8. Stream Events

**Endpoint:** `GET /events/{id}`

**Description:** Opens a Server-Sent Events (SSE) stream for a specific active call, delivering real-time session events and commands as they occur.

**Path Parameters:**

| Parameter | Type   | Description          |
|-----------|--------|----------------------|
| `id`      | string | Active call/track ID |

**Response:** `text/event-stream;charset=utf-8`

The stream emits two SSE event types:

| SSE Event   | Data                                                    |
|-------------|---------------------------------------------------------|
| `event`     | JSON-serialized `SessionEvent` (same as WebSocket events) |
| `command`   | JSON-serialized command sent to the session              |

The stream closes when the call ends (channel closed). Lagged messages are silently skipped.

**Errors:**

| Status | Description                        |
|--------|------------------------------------|
| 404    | No active call found for given `id` |

**Usage:**
```bash
curl -N http://localhost:8080/events/{id}
```

**Example output:**
```
event: event
data: {"event":"answer","trackId":"track-abc","timestamp":1700000000}

event: command
data: {"command":"tts","text":"Hello, how can I help you?"}
```

### 9. Playbook API

#### List Playbooks

**Endpoint:** `GET /api/playbooks`

**Description:** Returns a list of all available playbook files in `config/playbook/`.

**Response:**
```json
[
  { "name": "demo.md", "updated": "2024-01-01T12:00:00Z" },
  { "name": "simple-demo-en.md", "updated": "2024-01-02T08:00:00Z" }
]
```

**Usage:**
```bash
curl http://localhost:8080/api/playbooks
```

#### Get Playbook

**Endpoint:** `GET /api/playbooks/{name}`

**Description:** Returns the content of a specific playbook file.

**Parameters:**
- `name` (path parameter, string): Playbook filename (e.g., `demo.md`)

**Response:** Plain text content of the playbook file.

**Usage:**
```bash
curl http://localhost:8080/api/playbooks/demo.md
```

#### Save Playbook

**Endpoint:** `POST /api/playbooks/{name}`

**Description:** Creates or updates a playbook file.

**Parameters:**
- `name` (path parameter, string): Playbook filename (e.g., `my-playbook.md`)
- Body: Plain text playbook content

**Response:** `200 OK` on success.

**Usage:**
```bash
curl -X POST http://localhost:8080/api/playbooks/my-playbook.md \
  -H "Content-Type: text/plain" \
  --data-binary @my-playbook.md
```

#### Run Playbook

**Endpoint:** `POST /api/playbook/run`

**Description:** Associates a playbook with a future WebSocket session. When the session connects, the playbook will automatically be loaded.

**Request Body (JSON):**
```json
{
  "playbook": "demo.md",
  "type": "webrtc",
  "to": "sip:bob@example.com"
}
```
Or with inline content:
```json
{
  "content": "---\nname: inline-demo\n...",
  "type": "webrtc"
}
```

**Fields:**
- `playbook` (string): Playbook filename to load from `config/playbook/`
- `content` (string): Inline YAML playbook content (alternative to `playbook`)
- `type` (string, optional): Call type hint
- `to` (string, optional): Callee address

**Response:**
```json
{ "session_id": "s.uuid-here" }
```

Use the returned `session_id` as the `id` parameter when connecting the WebSocket.

**Usage:**
```bash
curl -X POST http://localhost:8080/api/playbook/run \
  -H "Content-Type: application/json" \
  -d '{"playbook": "demo.md"}'
```

#### List Records

**Endpoint:** `GET /api/records`

**Description:** Returns a list of call event records (`.events.jsonl` files in the recorder directory).

**Response:**
```json
[
  { "id": "s.session-uuid", "date": "2024-01-01T12:00:00Z", "duration": "0s", "status": "completed" }
]
```

**Usage:**
```bash
curl http://localhost:8080/api/records
```

#### Precache TTS

**Endpoint:** `POST /precache`

**Description:** Pre-generates and caches TTS audio for a given text without requiring an active call session. Useful for warming the cache during off-peak hours.

**Request Body (JSON):** a [TTS command](#tts-command).
```json
{
  "command": "tts",
  "text": "Hello, welcome to our service!",
  "speaker": "F1",
  "option": {
    "provider": "supertonic"
  },
  "cacheKey": "welcome-message-en"
}
```

**Fields:**
- `command` (string, required): Must be `"tts"`
- `text` (string, required): Text to synthesize
- `speaker` (string, optional): Speaker voice
- `option` (object, required): TTS provider options
- `cacheKey` (string, optional): Custom cache key. Without it, the key is derived from the provider, text, sample rate, speaker and speed. A later `tts` command uses the cached audio when these values match or when it passes the same `cacheKey`.

**Response:**
```json
{ "status": "cached", "cacheKey": "welcome-message-en", "bytes": 85362 }
```
If the audio is already cached, `status` is `"exists"` and `bytes` is `0`.

**Usage:**
```bash
curl -X POST http://localhost:8080/precache \
  -H "Content-Type: application/json" \
  -d '{"command": "tts", "text": "Hello!", "speaker": "F1", "option": {"provider": "supertonic"}, "cacheKey": "greeting"}'
```

## Error Handling

All endpoints return appropriate HTTP status codes:
- `200 OK`: Success
- `400 Bad Request`: Invalid parameters
- `404 Not Found`: Resource not found
- `500 Internal Server Error`: Server error

WebSocket connections may be closed with specific close codes indicating the reason for disconnection.

## Notes

- All WebSocket endpoints support real-time bidirectional communication
- Call sessions are automatically cleaned up when the WebSocket connection is closed
- Event dumping to file can be disabled by setting `dump_events=false` query parameter
- ICE servers are automatically configured based on server configuration
- Audio codecs are automatically negotiated based on capabilities
- VAD (Voice Activity Detection) events are sent for speech detection
- ASR (Automatic Speech Recognition) provides real-time transcription
- TTS (Text-to-Speech) supports streaming synthesis
- **All timestamps are in milliseconds**
- **trackId is used to identify which audio track generated an event**
- **playId prevents interruption of previous TTS playback when the same ID is used. For TTS commands, playId is the specified identifier; for Play commands, playId is the URL**
- **Session IDs generated by the server are prefixed with `s.` (WebSocket sessions) or `c.` (CLI outbound calls)**
- **The `ping_interval` parameter controls heartbeat frequency (default 20s). Set to 0 to disable**
- **autoHangup automatically ends the call after TTS/playback completion**
