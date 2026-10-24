#!/bin/bash
set -e

DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$DIR"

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
cargo +esp build --release --bin school-weather-station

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

IMAGE="target/riscv32imac-esp-espidf/release/weather_station_flash.bin"
BOOTLOADER="target/riscv32imac-esp-espidf/release/bootloader.bin"
APP="target/riscv32imac-esp-espidf/release/school-weather-station"

echo "=== Target Board: $BOARD_NAME ==="
echo "=== Generating unified flash image ($FLASH_SIZE, $PARTITIONS) ==="
espflash save-image --chip esp32c6 --flash-size "$FLASH_SIZE" --merge --skip-padding \
    --bootloader "$BOOTLOADER" \
    --partition-table "$PARTITIONS" \
    "$APP" "$IMAGE"

echo "=== Flashing to $BOARD_NAME and launching monitor ==="
if [ -n "$PORT" ]; then
    espflash write-bin 0x0 "$IMAGE" --port "$PORT" --monitor
else
    espflash write-bin 0x0 "$IMAGE" --monitor
fi
