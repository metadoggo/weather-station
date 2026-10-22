# Justfile for ESP32-C6 Weather Stations
# Supports both:
# 1. 96x32 Matrix (school-weather-station)
# 2. 64x20 Matrix (supermini-weather-station)

default:
    @just --list

# Build 96x32 matrix station release binary
build-station:
    cargo +esp build --release --bin school-weather-station

alias build-station-96x32 := build-station

# Build 64x20 Supermini matrix station release binary
build-supermini:
    cargo +esp build --release --bin supermini-weather-station

alias build-supermini-64x20 := build-supermini

# Build all release binaries
build-all:
    cargo +esp build --release --bins

# Flash 96x32 Weather Station to ESP32-C6 and open serial monitor
# Usage: just flash-station [PORT]
flash-station port="":
    @echo "=== Building 96x32 Station Binary ==="
    cargo +esp build --release --bin school-weather-station
    @echo "=== Generating Unified Flash Image (16MB Flash, partitions_station.csv) ==="
    espflash save-image --chip esp32c6 --flash-size 16mb --merge --skip-padding \
        --bootloader target/riscv32imac-esp-espidf/release/bootloader.bin \
        --partition-table partitions_station.csv \
        target/riscv32imac-esp-espidf/release/school-weather-station \
        target/riscv32imac-esp-espidf/release/station_flash.bin
    @echo "=== Flashing to ESP32-C6 ==="
    {{ if port != "" { "espflash write-bin 0x0 target/riscv32imac-esp-espidf/release/station_flash.bin --port " + port + " --monitor" } else { "espflash write-bin 0x0 target/riscv32imac-esp-espidf/release/station_flash.bin --monitor" } }}

alias flash-station-96x32 := flash-station

# Flash 96x32 Weather Station to ESP32-C6 Supermini (4MB Flash) and open serial monitor
# Usage: just flash-station-supermini [PORT]
flash-station-supermini port="":
    @echo "=== Building 96x32 Station Binary for Supermini (4MB Flash) ==="
    cargo +esp build --release --bin school-weather-station
    @echo "=== Generating Unified Flash Image (4MB Flash, partitions_supermini.csv) ==="
    espflash save-image --chip esp32c6 --flash-size 4mb --merge --skip-padding \
        --bootloader target/riscv32imac-esp-espidf/release/bootloader.bin \
        --partition-table partitions_supermini.csv \
        target/riscv32imac-esp-espidf/release/school-weather-station \
        target/riscv32imac-esp-espidf/release/station_supermini_flash.bin
    @echo "=== Flashing 96x32 Firmware to ESP32-C6 Supermini ==="
    {{ if port != "" { "espflash write-bin 0x0 target/riscv32imac-esp-espidf/release/station_supermini_flash.bin --port " + port + " --monitor" } else { "espflash write-bin 0x0 target/riscv32imac-esp-espidf/release/station_supermini_flash.bin --monitor" } }}

alias flash-supermini-96x32 := flash-station-supermini

# Flash 64x20 Supermini Weather Station to ESP32-C6 Supermini and open serial monitor
# Usage: just flash-supermini [PORT]
flash-supermini port="":
    @echo "=== Building 64x20 Supermini Binary ==="
    cargo +esp build --release --bin supermini-weather-station
    @echo "=== Generating Unified Flash Image (4MB Flash, partitions_supermini.csv) ==="
    espflash save-image --chip esp32c6 --flash-size 4mb --merge --skip-padding \
        --bootloader target/riscv32imac-esp-espidf/release/bootloader.bin \
        --partition-table partitions_supermini.csv \
        target/riscv32imac-esp-espidf/release/supermini-weather-station \
        target/riscv32imac-esp-espidf/release/supermini_flash.bin
    @echo "=== Flashing to ESP32-C6 Supermini ==="
    {{ if port != "" { "espflash write-bin 0x0 target/riscv32imac-esp-espidf/release/supermini_flash.bin --port " + port + " --monitor" } else { "espflash write-bin 0x0 target/riscv32imac-esp-espidf/release/supermini_flash.bin --monitor" } }}

alias flash-supermini-64x20 := flash-supermini

# Open serial monitor
# Usage: just monitor [PORT]
monitor port="":
    {{ if port != "" { "espflash monitor --port " + port } else { "espflash monitor" } }}

# Run tests
test:
    cargo +esp test
