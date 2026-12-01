# Justfile for ESP32-C6 Weather Stations
# Supports both:
# 1. ESP32-C6 (16MB Flash) & ESP32-C6 Supermini (4MB Flash)
# 2. Dynamic runtime adaptation for 96x32 & 64x20 iPixel LED Matrices

# Load machine-specific ESP-IDF paths (IDF_PATH, ESP_IDF_PATH, IDF_TOOLS_PATH, ...) from a local,
# gitignored .env if present (see .env.example). Without them esp-idf-sys installs ESP-IDF itself.
set dotenv-load

default:
    @just --list

# Build adaptive weather station release binary
build:
    cargo +esp build --release --bin weather-station

# Build 96x32 matrix station release binary
build-station:
    cargo +esp build --release --bin weather-station

alias build-station-96x32 := build-station

# Build 64x20 Supermini matrix station release binary
build-supermini:
    cargo +esp build --release --bin supermini-weather-station

alias build-supermini-64x20 := build-supermini

# Build all release binaries
build-all:
    cargo +esp build --release --bins

# Flash Adaptive Weather Station to ESP32-C6 or ESP32-C6 Supermini and open serial monitor
# Automatically adapts to connected iPixel LED Matrix resolution (96x32 or 64x20)
# Usage:
#   just flash [TARGET] [PORT]
# Examples:
#   just flash                      (Auto-detects connected board or defaults to Supermini 4MB)
#   just flash c6                   (Standard ESP32-C6 - 16MB Flash)
#   just flash supermini            (ESP32-C6 Supermini - 4MB Flash)
#   just flash supermini /dev/ttyACM0
#   just flash /dev/ttyACM0
flash target="auto" port="":
    #!/usr/bin/env bash
    set -e

    TARGET="{{ target }}"
    PORT="{{ port }}"

    # If first argument looks like a serial port (/dev/... or COM...), treat it as port
    if [[ "$TARGET" == /dev/* ]] || [[ "$TARGET" == COM* ]]; then
        PORT="$TARGET"
        TARGET="auto"
    fi

    PORT_ARG=""
    if [ -n "$PORT" ]; then
        PORT_ARG="--port $PORT"
    fi

    echo "=== Building Adaptive Weather Station Release Binary ==="
    cargo +esp build --release --bin weather-station

    FLASH_SIZE="4mb"
    PARTITIONS="partitions_supermini.csv"
    BOARD_NAME="ESP32-C6 Supermini (4MB Flash)"

    case "$TARGET" in
        c6|station|16mb|c6-16mb)
            FLASH_SIZE="16mb"
            PARTITIONS="partitions_station.csv"
            BOARD_NAME="ESP32-C6 (16MB Flash)"
            ;;
        supermini|mini|c6-supermini|4mb)
            FLASH_SIZE="4mb"
            PARTITIONS="partitions_supermini.csv"
            BOARD_NAME="ESP32-C6 Supermini (4MB Flash)"
            ;;
        auto|*)
            echo "🔍 Probing connected device for flash size..."
            BOARD_INFO=$(espflash board-info $PORT_ARG 2>/dev/null || true)
            if echo "$BOARD_INFO" | grep -qi "16MB"; then
                FLASH_SIZE="16mb"
                PARTITIONS="partitions_station.csv"
                BOARD_NAME="ESP32-C6 (Auto-detected 16MB Flash)"
            elif echo "$BOARD_INFO" | grep -qi "4MB"; then
                FLASH_SIZE="4mb"
                PARTITIONS="partitions_supermini.csv"
                BOARD_NAME="ESP32-C6 Supermini (Auto-detected 4MB Flash)"
            else
                FLASH_SIZE="4mb"
                PARTITIONS="partitions_supermini.csv"
                BOARD_NAME="ESP32-C6 Supermini / Generic (Default 4MB Flash)"
            fi
            ;;
    esac

    BOOTLOADER="target/riscv32imac-esp-espidf/release/bootloader.bin"
    APP="target/riscv32imac-esp-espidf/release/weather-station"

    echo "=== Target Board: $BOARD_NAME ==="
    echo "=== Flashing to $BOARD_NAME (preserving NVS) and launching serial monitor ==="
    if [ -n "$PORT" ]; then
        espflash flash \
            --chip esp32c6 \
            --flash-size "$FLASH_SIZE" \
            --bootloader "$BOOTLOADER" \
            --partition-table "$PARTITIONS" \
            --port "$PORT" \
            --monitor \
            "$APP"
    else
        espflash flash \
            --chip esp32c6 \
            --flash-size "$FLASH_SIZE" \
            --bootloader "$BOOTLOADER" \
            --partition-table "$PARTITIONS" \
            --monitor \
            "$APP"
    fi

# Flash specifically to standard ESP32-C6 (16MB Flash)
flash-c6 port="":
    just flash c6 {{ port }}

# Flash specifically to ESP32-C6 Supermini (4MB Flash)
flash-supermini-board port="":
    just flash supermini {{ port }}

# Backwards-compatible recipes
flash-station port="":
    just flash c6 {{ port }}

alias flash-station-96x32 := flash-station

flash-station-supermini port="":
    just flash supermini {{ port }}

alias flash-supermini-96x32 := flash-station-supermini

flash-supermini port="":
    just flash supermini {{ port }}

alias flash-supermini-64x20 := flash-supermini

# Open serial monitor
# Usage: just monitor [PORT]
monitor port="":
    {{ if port != "" { "espflash monitor --port " + port } else { "espflash monitor" } }}

# Run tests
test:
    cargo +esp test --no-run
