# ESP32 Rust
# Set your target chip before running any commands
# Options: esp32, esp32s2, esp32s3, esp32c2, esp32c3, esp32c6, esp32h2

TARGET := "esp32c3"

# Set to "true" to enable the ESP32-C3 Mini v1 TX power workaround (broken antenna hardware flaw)
ESP32_C3_MINI := "false"
_features := if ESP32_C3_MINI == "true" { "--features esp32_c3_mini" } else { "" }

# Libs
# Set your development target for libraries to be tested as part of this project.
# Options: aarch64-apple-darwin

DEV_TARGET := "aarch64-apple-darwin"
LIB_NAME := "lib"

default:
    @just --list

# One-time setup
setup:
    cargo install espup
    cargo install cargo-espflash espflash
    espup install --targets "{{ TARGET }}"
    @echo "✅ Setup complete!"
    @echo "Next steps:"
    @echo "  1. Source ESP environment: source env.fish"
    @echo "  2. Verify dependencies: just check-deps"
    @echo "  3. Set environment variables (copy .env.example to main/.env)"
    @echo "  4. Build: just build"

check-deps:
    @./scripts/check-deps.sh

new:
    cargo generate esp-rs/esp-idf-template --name main
    cp -r main/.cargo .cargo

build:
    cargo build --release {{ _features }}

build-mini:
    cargo build --release --features esp32_c3_mini

flash: build
    cargo espflash flash --release --monitor --partition-table partitions.csv {{ _features }}

flash-mini: build-mini
    cargo espflash flash --release --monitor --partition-table partitions.csv --features esp32_c3_mini

monitor:
    cargo espflash monitor

clean:
    cargo clean

test-lib:
    cargo test -p "{{ LIB_NAME }}" --target "{{ DEV_TARGET }}"
