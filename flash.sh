#!/bin/bash
set -e

DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$DIR"

TARGET="${1:-station}"

if [ "$TARGET" = "supermini" ] || [ "$TARGET" = "64x20" ] || [ "$TARGET" = "64x16" ]; then
    BIN_NAME="supermini-weather-station"
    IMAGE="/tmp/c6_supermini_flash.bin"
    PARTITION_TABLE="partitions_supermini.csv"
    FLASH_SIZE="4mb"
    echo "=== Target: ESP32-C6 Supermini (64x20 Matrix, 4MB Flash) ==="
else
    BIN_NAME="school-weather-station"
    IMAGE="/tmp/c6_weather_station_flash.bin"
    PARTITION_TABLE="partitions_station.csv"
    FLASH_SIZE="16mb"
    echo "=== Target: ESP32-C6 Station (96x32 Matrix, 16MB Flash) ==="
fi

echo "=== Building release binary ($BIN_NAME) ==="
cargo +esp build --release --bin "$BIN_NAME"

BOOTLOADER="target/riscv32imac-esp-espidf/release/bootloader.bin"
APP="target/riscv32imac-esp-espidf/release/$BIN_NAME"

echo "=== Generating unified flash image with matching bootloader & $PARTITION_TABLE ==="
espflash save-image --chip esp32c6 --flash-size "$FLASH_SIZE" --merge --skip-padding \
    --bootloader "$BOOTLOADER" \
    --partition-table "$PARTITION_TABLE" \
    "$APP" "$IMAGE"

echo "=== Flashing to ESP32-C6 and launching monitor ==="
espflash write-bin 0x0 "$IMAGE" --monitor

