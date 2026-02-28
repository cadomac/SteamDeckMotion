# SteamDeck Motion Service

**HTTP/WebSocket and UDP Motion Server** for real-time gyroscope and accelerometer data from **Steam Deck**.

## Overview

This service continuously reads motion data from the Steam Deck's built-in IMU (Inertial Measurement Unit) and serves it over HTTP, WebSocket, and optional UDP. Perfect for Decky Loader plugins, motion-aware applications, accessibility tools, or motion sickness mitigation systems.

## Features

- **Real-time motion data** at 60Hz output (250Hz internal processing)
- **HTTP API** — `GET /api/motion` for latest data; `GET /api/stream` for SSE; `ws://.../ws` for WebSocket
- **UDP broadcasting** — backward compatible; send any packet to register, receive 60Hz JSON
- **Decky Loader ready** — Python backend can `fetch('http://127.0.0.1:27760/api/motion')` or connect via WebSocket
- **Secure defaults** — binds to 127.0.0.1 only (localhost)
- **Auto-start service** — runs automatically on boot

## Data Format

```json
{
  "timestamp": 1672531200123,
  "accel": {"x": 0.15, "y": -0.03, "z": 0.98},
  "gyro": {"pitch": 2.1, "yaw": -0.5, "roll": 1.3},
  "frame_id": 12456,
  "magnitude": {"accel": 1.02, "gyro": 2.7}
}
```

### Data Fields

- **timestamp**: Microseconds since epoch
- **accel**: Acceleration in G units (x=left/right, y=forward/back, z=up/down)
- **gyro**: Angular velocity in degrees/second (pitch, yaw, roll)
- **frame_id**: Sequential frame counter for tracking
- **magnitude**: Total magnitude of acceleration and gyroscope vectors

## Installation

1. Download the latest release package
2. Extract to your desired location
3. Run `./install.sh`

The installer will:
- Copy the service binary to `~/sdmotion/`
- Install systemd service for auto-start
- Create desktop shortcuts for management

## Usage

### Starting the Service
```bash
systemctl --user start sdmotion
```

### Checking Status
```bash
systemctl --user status sdmotion
```

### Viewing Logs
```bash
journalctl --user -f -u sdmotion
```

### API Endpoints (default: http://127.0.0.1:27760)

| Endpoint | Description |
|----------|-------------|
| `GET /api/motion` | Latest motion JSON |
| `GET /api/stream` | Server-Sent Events stream at 60Hz |
| `GET /ws` | WebSocket stream at 60Hz |

### Testing

```bash
# HTTP - latest motion
curl http://127.0.0.1:27760/api/motion

# UDP - register and receive (legacy)
nc -u -l 27760
# In another terminal: echo "register" | nc -u 127.0.0.1 27760
```

## Configuration

Environment variables (set in `~/.config/systemd/user/sdmotion.service.d/override.conf` or export before starting):

| Variable | Default | Description |
|----------|---------|-------------|
| `SDMOTION_HTTP_PORT` | 27760 | HTTP/WebSocket port |
| `SDMOTION_UDP_PORT` | same as HTTP | UDP port (0 = disabled) |
| `SDMOTION_BIND` | 127.0.0.1 | Bind address |

## Decky Loader Integration

The service is designed as a backend for Decky Loader plugins (Python + React):

1. **Python backend**: Fetch motion via HTTP or WebSocket
   ```python
   import requests
   r = requests.get('http://127.0.0.1:27760/api/motion')
   motion = r.json()
   ```
   Or use `websockets` for streaming at 60Hz.

2. **React frontend**: Receive data from Python via Decky's bridge (e.g. `decky.backend.call_backend_method`).

3. **Service management**: The plugin can start/stop the service if needed (e.g. via `systemctl --user`).

## Development

### Building from Source (Rust)

**Prerequisites (SteamOS/Arch):**
```bash
# Rust toolchain
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# System libs for HID (if not present)
sudo pacman -S hidapi
```

**Build:**
```bash
# From repo root (SteamOS/Arch)
make rust-release

# Or from rust/
cd rust && cargo build --release --no-default-features --features linux-shared-hidraw
```

> **Note:** Build on SteamOS or a Linux machine. On macOS, you may need to run `sudo xcodebuild -license` first if you see linker errors. The Rust binary targets Linux (hidraw) and is intended to run on Steam Deck.

**Install:**
```bash
make rust-install
```

### Project Structure (Rust)

```
rust/
├── src/
│   ├── main.rs      # Entry point, config, shutdown
│   ├── config.rs    # Env config (port, bind)
│   ├── hid.rs       # HID device open/read
│   ├── frame.rs     # Safe HID frame parsing
│   ├── motion.rs    # Motion conversion, JSON
│   ├── pipeline.rs  # HID read loop, shared state
│   └── serve.rs     # HTTP/WS/UDP servers
├── Cargo.toml
└── Makefile
```

### Legacy C++ Build

The original C++ implementation is still in `inc/`, `src/`. Use `make release` and `make install` for the C++ build.

## Use Cases

- **Motion sickness mitigation** — Detect rapid movements and apply visual cues
- **Accessibility tools** — Motion-based controls for users with limited mobility
- **Gaming enhancements** — Motion controls for emulators and games
- **Fitness tracking** — Monitor movement patterns and activity
- **VR/AR applications** — Use Steam Deck as motion controller
- **Research and prototyping** — Access to high-quality IMU data

## Client Examples

### Python (HTTP)
```python
import requests
r = requests.get('http://127.0.0.1:27760/api/motion')
motion = r.json()
print(f"Accel: {motion['accel']}, Gyro: {motion['gyro']}")
```

### Python (UDP legacy)
```python
import socket, json
sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
sock.bind(('', 0))  # Any available port
sock.sendto(b"register", ('127.0.0.1', 27760))
while True:
    data, _ = sock.recvfrom(1024)
    motion = json.loads(data.decode())
    print(motion)
```

### JavaScript/Node.js
```javascript
const response = await fetch('http://127.0.0.1:27760/api/motion');
const motion = await response.json();
console.log(motion.accel, motion.gyro);
```

## Troubleshooting

### Service Won't Start
```bash
systemctl --user status sdmotion
ls -la /dev/hidraw*   # Check hidraw access
journalctl --user -u sdmotion
```

### No Data Received
```bash
curl http://127.0.0.1:27760/api/motion
ss -tlnp | grep 27760
```

### hidraw Permissions
You may need udev rules or `plugdev` group for non-root access. On SteamOS, the default user typically has access.

## Technical Details

- **HID Interface**: USB interface 2 of Steam Deck controller (VID: 0x28de, PID: 0x1205)
- **Data Rate**: 250Hz internal processing, 60Hz output
- **Accuracy**: 16-bit accelerometer and gyroscope data
- **Latency**: < 5ms from hardware to API response

## License

MIT License - see LICENSE file for details.

## Acknowledgments

Based on the excellent SteamDeckGyroDSU project by kmicki, adapted for general-purpose motion data access. Refactored to Rust for SteamOS and Decky Loader integration.
