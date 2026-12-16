# larp-neo4-arc-zen3

Optimized **LARP Neo4** fork for **Intel Arc (Battlemage B580 / B570 & Alchemist A-series)** and **AMD Zen 3 / x86-64 CPUs**, keeping the full Intel Arc shader compiler backend while backporting CPU, memory, streaming, and GPU-pacing improvements from `amer-5.2.5`, `vodka-0.7.5`, and `vodka-0.7.6`.

> This repository contains no game files, code, or assets. You need your own copy of the game.

## Download Ready-to-Run Build

Grab the prebuilt Windows x64 package from [Releases](https://github.com/Piscar1/larp-neo4-arc-zen3/releases/latest) (`larp-neo4-arc-zen3-v1.0.0-win64.zip`):
- `bin\larp-neo4-zen3.exe` (built with `--profile zen3`, `-C target-cpu=znver3`, `lto = "thin"`)
- `bin\D3D12\` (Agility SDK), `bin\xess\` (XeSS SR / XeLL / XeFG), `bin\shader-replace\` (including `battlemage\` Wave-16 shaders), `dxcompiler.dll`, `dxil.dll`, `SDL3.dll`
- `series-s-zen3.cmd` & `series-x-zen3.cmd` launchers

### Quick Start
1. Extract the release zip.
2. Copy `game-dir.txt.example` to `game-dir.txt` and put the folder path containing `game_scarlett_master.exe` on line 1.
3. Run `series-s-zen3.cmd` (recommended for 8–12 GB VRAM) or `series-x-zen3.cmd` (16 GB+ VRAM).

## What's Added Over Stock Neo4

### Intel Arc Backend (Preserved)
- Full Intel Arc shader compiler backend (`LARP_WAVE_UNPIN`, `LARP_INTEL_SIZE_UNIFORM`, `LARP_INTEL_BARRIER_GROUP`, `LARP_ARC_OPT`, NaN guard, Alchemist barycentrics fallback).
- XeSS Super Resolution, XeLL, and XeSS Frame Generation.
- Battlemage Wave-16 replacement shaders (`shader-replace\battlemage\`).

### Backports from `amer-5.2.5`
- **Async residency** (`async_residency.rs`, `LARP_ASYNC_RESIDENT=1`, default ON).
- **Mip ReadPool** (`mips.rs`, `LARP_MIPS_READ_POOL=1`, 128 MiB pooled buffer reuse).
- **Shared upload arenas + background refill** (`texevents.rs`, `LARP_UPLOAD_ARENA_SHARED=1`, `LARP_UPLOAD_ARENA_AHEAD=1`).

### Backports from `vodka-0.7.5`
- **`fast-bcpack 0.2.0`** (`crates/larp-formats/src/bcpack.rs`) — SIMD BCPack texture decompression during driving while preserving byte-identical `IDENTITY` (`dstorage` cache stays valid).
- **`LARP_EARLY_DEPTH_RECOVER`** (`crates/larp-shader`) — recovers `ForceEarlyDepthStencil` on eligible pixel shaders (default ON, `LARP_EARLY_DEPTH_RECOVER=0` to disable).
- **AVX2 `safecopy`**, lock-free seqlock `titleviews`, sharded `heaps`/`refill` with off-lock GPU heap teardown, and 64 MiB returned-pages cap + LIFO `WarmPool` in `pager` (tuned for 16 GB RAM systems).

### Backports from `vodka-0.7.6`
- **Non-blocking bounded async logger** (`crates/larp-core/src/logging.rs`, background `larp-log` thread; `LARP_SYNC_LOG=1` to revert).
- **Pooled D3D12 occlusion query chunks** (`crates/larp-gpu/src/query.rs`, `ChunkPool` up to 32 chunks — avoids mid-frame D3D12 resource recreation).
- **Expanded lock-free texture caches** (`crates/larp-gpu/src/host.rs`: 2-way 128-slot `HELD_LATELY` + 32-slot `USED_LATELY`).
- **DirectStorage driving-hitch fixes** (`crates/larp-hle/src/modules/dstorage.rs`: worker priority boost to `NORMAL` on queue backlog + bounded retry on Win32 `ERROR_NO_SYSTEM_RESOURCES` / 1450).

## Building from Source

Requirements: Windows 10/11 x64, Rust (stable, 1.88+), Visual Studio 2022 C++ Build Tools, Windows SDK (`dxc.exe`).

```powershell
# For AMD Zen 3 CPUs:
$env:RUSTFLAGS = "-C target-cpu=znver3"
cargo build --profile zen3 -p larp

# For any x86-64 CPU (generic release):
cargo build --release -p larp
```

Copy `target\zen3\larp.exe` (or `target\release\larp.exe`) into `bin\larp-neo4-zen3.exe` alongside `D3D12\`, `xess\`, `shader-replace\`, `dxcompiler.dll`, `dxil.dll`, and `SDL3.dll`.

## Known Issues

- **Visual bugs:** minor lighting, shadow, or volumetric artifacts may occur in some scenes/interiors (setting `volumetrics_quality = low` and `volumetrics_lighting_quality = low` in `settings.ini` helps with sun rays bleeding indoors).
- **FPS drops in crowds and shootouts:** native FPS can drop noticeably during heavy firefights and dense NPC crowds due to GPU compute / CPU load.

## Credits & License

Built on top of **LarpCity / LARP Neo4** (`Larp On Arc` / `victory-intelgarcha`), **VIctory**, **Darner**, **amer**, and **vodka**.  
Licensed under **GPL-3.0-or-later** — see [LICENSE](LICENSE).
