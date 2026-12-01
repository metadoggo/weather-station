#!/bin/bash
set -e

DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$DIR"

# Machine-specific ESP-IDF paths for the build below (optional, see .env.example).
if [ -f .env ]; then
    set -a
    # shellcheck disable=SC1091
    . ./.env
    set +a
fi

TARGET="${1:-auto}"
PORT="${2:-}"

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
# Flash bootloader, partition table and app at their own offsets only (espflash flash), so the
# NVS partition (Wi-Fi credentials, location, backend settings) is preserved. Writing a merged
# image from 0x0 would overwrite NVS with 0xFF padding.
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
