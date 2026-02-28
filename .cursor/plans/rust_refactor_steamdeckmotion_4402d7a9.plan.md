---
name: Rust refactor SteamDeckMotion
overview: Refactor the C++ SteamDeck Motion service to Rust so it runs on SteamOS (Arch), acts as a backend for a Decky Loader plugin (Python + React), and addresses identified security and performance issues.
todos: []
isProject: false
---

# Rust Refactor: SteamDeckMotion for SteamOS and Decky Loader

## Current state (C++)

- **Binary**: `sdmotion` — reads Steam Deck IMU via HID (hidraw; VID 0x28de, PID 0x1205, interface 2), 64-byte frames @ 250 Hz.
- **API**: UDP server on port 27760 (env `SDMOTION_SERVER_PORT`). Any UDP packet registers the sender; server broadcasts JSON motion at 60 Hz.
- **Deployment**: systemd user service (`pkg/sdmotion.service`), install to `~/sdmotion/` via [pkg/install.sh](pkg/install.sh). Deps: gcc, hidapi, ncurses (presenter only), systemd-libs.
- **Key C++ modules**: [inc/hiddev/](inc/hiddev/) (HID finder/reader, pipeline), [inc/sdgyrodsu/](inc/sdgyrodsu/) (frame parsing, motion adapter), [inc/motion/](inc/motion/) (SimpleMotionData, ToJson, JsonServer), [inc/pipeline/](inc/pipeline/) (threads, Serve, PipeOut).

---

## Security issues and remediations


| Issue                              | Location                                                                                                               | Remediation in Rust                                                                                                                                                                  |
| ---------------------------------- | ---------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **Unsafe HID frame cast**          | [src/sdgyrodsu/sdhidframe.cpp](src/sdgyrodsu/sdhidframe.cpp) — `GetSdFrame` uses `reinterpret_cast` with no size check | Validate `frame.len() >= size_of::<SdHidFrame>()` (64 bytes) before casting; return `Result` or `Option` and handle short frames without UB.                                         |
| **Port env parsing**               | [src/motion/jsonserver.cpp](src/motion/jsonserver.cpp) — `std::atoi(getenv(...))`                                      | Parse port with bounds check (1–65535); reject invalid or unset when custom port is requested. Use `std::env::var` + `u16` parsing (e.g. `str::parse`) with explicit error handling. |
| **UDP bind to all interfaces**     | Same — `INADDR_ANY`                                                                                                    | For Decky/local use: bind HTTP/WS and optional UDP to `127.0.0.1` only. Keep configurable (e.g. env or config) for advanced users who need LAN UDP.                                  |
| **No auth on client registration** | JsonServer — any UDP packet registers client                                                                           | Acceptable for localhost; when binding to all interfaces, document exposure. In Rust: optional simple shared-secret or token for UDP/HTTP if you add multi-user later.               |
| **Shell command execution**        | [inc/shell/shell.h](inc/shell/shell.h) — `ExecuteCommand(std::string cmd)`                                             | Not used by the service. Do not port this; use `std::process::Command` with explicit args only where needed (e.g. no shell for status checks).                                       |
| **Send errors ignored**            | [src/motion/jsonserver.cpp](src/motion/jsonserver.cpp) — `sendto` return not checked                                   | In Rust: log or count send failures; consider removing consistently failing clients to avoid busy-loop.                                                                              |


**Bug to fix (logic):** [src/sdgyrodsu/motionadapter.cpp](src/sdgyrodsu/motionadapter.cpp) line 62: `frame.Header & 0xFF == 0xDD` is wrong due to precedence; should be `(frame.Header & 0xFF) == 0xDD`. Replicate correct condition in Rust.

---

## Performance issues and remediations


| Issue                           | Location                                                                                                                       | Remediation in Rust                                                                                                                                            |
| ------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Per-client global send lock** | [src/motion/jsonserver.cpp](src/motion/jsonserver.cpp) — `BroadcastMotionData` locks `socketSendMutex` for each client in turn | Use a single serialized send loop or non-blocking socket; avoid holding a global lock across all sends. In async Rust, broadcast can be concurrent or batched. |
| **Client list O(n)**            | Same — `std::vector<Client>`, linear search and erase                                                                          | Use `HashMap<(IpAddr, u16), Client>` or similar for O(1) lookup/update; keep timeout-based cleanup.                                                            |
| **JSON allocation every frame** | [src/motion/simplemotion.cpp](src/motion/simplemotion.cpp) — `ToJson` builds new string each time                              | Reuse a buffer (e.g. `String` or `BytesMut`) or serialize into a preallocated buffer; in Rust, `serde_json::to_vec` with a reused buffer or arena.             |
| **60 Hz timing drift**          | sendTask uses `sleep_until(nextSend)` after work                                                                               | Base next send on actual wake time to avoid drift; in Rust use a precise timer (e.g. `tokio::time::interval` or similar).                                      |


---

## Decky Loader integration

Decky plugins use a **Python backend** and **React frontend**; the loader provides the bridge between them. The motion service is a **separate process**. The plugin (Python) must be able to consume motion data and expose it to the React UI.

- **Option A — UDP only:** Python backend binds a UDP socket and receives broadcasts. Works with current protocol; no change to service.
- **Option B — HTTP + optional WebSocket (recommended):** Add a small HTTP API in the Rust service so the Decky Python backend can `GET /api/motion` (latest) or `GET /api/stream` (SSE/long-poll) or connect via WebSocket for streaming. React gets data via Decky’s existing frontend–backend bridge (Python fetches from our service, then serves to UI). Benefits: single process, clear “backend” API, easy to bind to 127.0.0.1 only.

**Recommendation:** Implement **Option B** in Rust:

- **HTTP**: e.g. `GET /api/motion` returning latest JSON; optional `GET /api/stream` (SSE) or WebSocket at `ws://127.0.0.1:PORT/ws` for 60 Hz stream.
- **Bind address**: Default `127.0.0.1` for HTTP/WS (and optionally UDP) so only the Decky plugin and local clients can connect.
- **Keep UDP**: Optional UDP broadcast on a configurable port for backward compatibility (existing Python/JS clients); when enabled, document that binding to 0.0.0.0 exposes data on the LAN.

Plugin side (out of scope for this repo but for the plan): Python backend starts/stops the service if needed, calls `http://127.0.0.1:PORT/api/motion` or opens WebSocket, then exposes data to the React frontend via Decky’s bridge.

---

## Target environment

- **OS**: SteamOS (Arch-based); kernel and userspace are standard Linux.
- **Rust**: Stable toolchain; glibc (no need for musl unless you want static binaries).
- **Hardware**: Steam Deck built-in IMU via hidraw (same VID/PID/interface as current code).

---

## Suggested Rust layout

- **Crates**: Single binary crate is enough; optional `sdmotion_lib` if you want to reuse types/parsing from another project.
- **Dependencies (representative)**:
  - **HID**: `hidapi` (or `hidapi-rs`) for hidraw.
  - **Async runtime**: `tokio` (for TCP listener, HTTP, WebSocket, and optional UDP).
  - **HTTP/API**: `axum` (with `tower` for middleware); optional `axum::extract::ws` for WebSocket.
  - **JSON**: `serde`, `serde_json` (motion struct and API responses).
  - **Config**: `std::env` for port/bind address; optional `config` or `clap` for env + config file.
  - **Logging**: `tracing` + `tracing-subscriber`; optional systemd target.
  - **Graceful shutdown**: `tokio::signal` for SIGINT/SIGTERM; cancel tasks and close HID handle.
- **Modules** (mirror current responsibilities):
  - `hid` — open device (VID/PID/interface), read 64-byte frames, optional reconnection.
  - `frame` — safe parsing of 64-byte Steam Deck HID frame into a struct (with length check before any cast).
  - `motion` — `SimpleMotionData`, conversion from frame (including correct “no gyro” header check), magnitudes, serialization to JSON.
  - `pipeline` — single producer (HID read loop) feeding latest frame; consumer(s) for HTTP/WS and UDP (shared state: latest motion + timestamp).
  - `serve` — HTTP server (Axum): `GET /api/motion`, optional `GET /api/stream` or WebSocket; optional UDP listener for registration + broadcast.
  - `config` — port, bind address, enable/disable UDP, from env (and optional file).
  - `main` — load config, open HID, spawn pipeline and serve tasks, run until shutdown.
- **No ncurses**: Drop the C++ Presenter (or port as an optional dev tool behind a feature flag). Main binary should be headless.

---

## Packaging and deployment (SteamOS)

- **Build**: `cargo build --release`; strip binary if desired.
- **Install**: Keep a script similar to [pkg/install.sh](pkg/install.sh): copy binary to `~/sdmotion/sdmotion`, install [pkg/sdmotion.service](pkg/sdmotion.service) as a user systemd unit, enable/start.
- **Service file**: `ExecStart=%h/sdmotion/sdmotion`; optional `Environment=SDMOTION_SERVER_PORT=27760` and `SDMOTION_BIND=127.0.0.1`. No change to `WantedBy=default.target` unless you add socket activation.
- **SteamOS/Arch**: Dependencies are standard (glibc, kernel with hidraw). No pacman packages required for the Rust binary; document that `hidraw` access may require udev rules or plugdev group.

---

## Implementation order (high level)

1. **Rust project** — `cargo init`, add dependencies, minimal `main` with config from env and graceful shutdown.
2. **HID + frame** — open device, read 64-byte frames, safe `SdHidFrame` parsing with size check; fix “no gyro” header check.
3. **Motion** — `SimpleMotionData`, conversion from frame, JSON serialization (with buffer reuse where easy).
4. **Pipeline** — one task reading HID and updating “latest frame”; others consume for HTTP/WS and UDP.
5. **HTTP/WS** — Axum routes: `GET /api/motion`, optional stream/WebSocket; bind to configurable address (default 127.0.0.1).
6. **UDP** — optional registration + 60 Hz broadcast; configurable port and bind.
7. **Security and performance** — apply remediations above (port validation, bind to localhost by default, client map, send error handling, timer for 60 Hz).
8. **Packaging** — install script, systemd unit, README update for Rust + Decky (and optional UDP).

---

## Diagram (data flow)

```mermaid
flowchart LR
  subgraph hw [Hardware]
    IMU[Steam Deck IMU]
  end
  subgraph rust [Rust service]
    HID[HID reader]
    Frame[Frame parse]
    Motion[Motion convert]
    State[Latest state]
    HTTP[HTTP/WS server]
    UDP[UDP broadcaster]
  end
  subgraph clients [Clients]
    Decky[Decky Python backend]
    Legacy[Legacy UDP clients]
  end
  IMU --> HID
  HID --> Frame
  Frame --> Motion
  Motion --> State
  State --> HTTP
  State --> UDP
  HTTP --> Decky
  UDP --> Legacy
```



---

## Out of scope (for this plan)

- Writing the Decky Loader plugin (Python + React); only the contract (HTTP/WS + optional UDP) and bind address are specified.
- SteamOS-specific udev rules or group membership (document only).
- C++ codebase retention vs. removal (your choice; plan assumes Rust becomes the primary implementation).

