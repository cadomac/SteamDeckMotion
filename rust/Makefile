# Rust build for Steam Deck Motion Service
# Use: make release (or just make) to build for SteamOS/Arch

RUST_RELEASE := target/release/sdmotion

.PHONY: release debug clean install

release: $(RUST_RELEASE)

$(RUST_RELEASE):
	cargo build --release
	strip $(RUST_RELEASE) 2>/dev/null || true

debug:
	cargo build

clean:
	cargo clean

# For SteamOS/Arch, use shared hidraw to match system libhidapi
release-steamos: 
	cargo build --release --no-default-features --features linux-shared-hidraw
	strip $(RUST_RELEASE) 2>/dev/null || true
