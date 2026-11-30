# VIctory — Polaris build

Runs Grand Theft Auto VI (Xbox Series X|S) natively on Windows from files the
user supplies. The title's x86-64 code runs unchanged inside our process; this
project supplies the platform underneath it.

This fork is **not** the upstream feature-complete tree. It is the result of
getting the dump to run on a machine the upstream project does not target:

| | Test machine (the one this README describes) | Upstream's tested machine |
|---|---|---|
| GPU | **AMD RX 560 XT 8 GB** (Polaris 10 / GCN 4, device `0x67DF`) | AMD RX 6700 XT (RDNA 2) |
| D3D12 | Feature Level **12_0** — no hardware mesh shaders, no SM 6.6 | SM 6.6 |
| RAM | **16 GB** (pagefile left at Windows defaults, by choice) | more |
| Profile | **Series S** (`--console series-s`) | Series X |

Everything below comes from actually running the game on that machine. It is
not a claim about other hardware.

## Status (2026-11-30, latest run)

**The 3D world renders.** The float material depth fix (console material-depth
formats hosted as 32-bit float, with the exact
`asuint((float)u * asfloat(0x37800080))` conversion) restored the lit HDR image:
in-process telemetry confirms real gameplay (hundreds of samples at ~1 fps with
1,000+ draws/frame), clearly distinct from the 30 fps / 1-draw splash plane.

**Not visually confirmed.** Render-target dumps are not proof - the full-color
2D captures are the composited splash/loading plane, not the 3D world. Only a
live-window observation of the gameplay stretch counts. The image seen so far
is poorly exposed (blown highlights, dark ground); the cause is in the title's
own tonemap/exposure, not the host compositor (which only saturates).

| Stage | Observed on this machine (latest) |
|---|---|
| Boot, first-boot screens, profile/save | works (needs scripted keys) |
| Intro cinematic audio, sound, music, ambience | works |
| 2D presentation planes (splash, loading art, cutscenes) | full color |
| 3D world | renders in full color (lit HDR target non-zero at gameplay); exposure/appearance unverified by eye |
| Menus / HUD text | still a blurred gradient with no text; navigation works by sound. `VICTORY_UI_RESOLUTION=1920x1080` patches the settings but triggers a suspend/resume that ends the title - off by default |
| World geometry submitted | ~1,000-4,500 draws/frame at gameplay; emulated mesh pipelines active |
| Indirect mesh draws | the per-frame budget and bounded sink pool eliminated the ~4,000 dropped draws/frame |
| Frame rate | ~1-2 fps at gameplay; ~30 fps on the splash plane |
| Memory | ~7-9.5 GB working set; device removal recurs intermittently under root-view pressure - not fully solved |
| Shader cache | 25,985 containers (the title's whole pack); the larger figure some launchers show is an accumulated count across cache keys, not more shaders in this pack |

Diagnostics and tooling in this tree:

- in-process observer (`VICTORY_OBSERVE=1`): per-second telemetry, stage
  classification (splash/gameplay), anomaly records, adaptive autoplay
  (`VICTORY_AUTOPLAY=1`), and a gradable report - no PNG interpretation needed.
- `VICTORY_PIPELINE_WORKERS=<n>` caps concurrent DXC compiles (AMD driver faults
  at high concurrency).
- `VICTORY_GUARDED_DESCRIPTORS`, `VICTORY_DISPLAY_MODE`, NaN scrub, cell-cover
  reuse, and the translator fixes are all opt-in or default-off where noted.
- shader does not translate: down to a handful of compute/pixel programs with
  lane-mask/barycentric gaps; 7 compute programs are refused at runtime (no fix
  found upstream for these classes).

Run long cycles (~45-60 min) because the title takes ~10-35 minutes of scripted
keys to get through the intro/cutscenes to gameplay; short runs never reach it.

## Why this fork exists

Getting from a completely black window to a working UI with sound, and getting
the host to submit real world geometry, took several separate fixes. Each was
found from the log, not guessed. **None of them has made the 3D world visible
yet.**

**1. The GPU has no mesh shaders.** The title's world is entirely mesh-shader
geometry. On this card the host reports:

```
host mesh shader support mode=Emulate sm66=true hardware=false
```

That comes from the upstream `gpu/mesh-emulation` lineage (`d62ba28`), which
is the base of this fork. Without it: `no host pipeline: the host GPU has no
mesh shaders (or no shader model 6.6)` and `host pipeline refused 0x80070057`.

**2. The black intro/UI was a compositing bug, not a render bug.** Series S
presents **two** PresentX planes: plane 0 is the 1920×1080 world, plane 1 is a
3840×2160 layer carrying the Rockstar splash, intro video, menus, loading art
and HUD. The host only presented plane 0, so everything the player was
supposed to see never reached the swap chain — hence "audio and clicks work
but the screen is black". Ported from upstream PR #1997 (commit `376cd51`,
merged as `ea7625e`); `queue.rs` walks all planes at a 0x48-byte stride and
`host.rs` alpha-composites them. After this, the loading art appeared.

**3. World shaders were being dropped — but fixing that was not enough.** The
translator rejected GFX10 constructs the title's world shaders use:

```
a descriptor read only as data
a descriptor neither loaded nor built
a descriptor chosen by control flow
barycentrics read directly
a lane mask read as data
a register joining a lane mask and data, read as data
a lane-mask join of an untracked mask
v_cvt_f32_f64
v_permlanex16_b32
```

Those pixel/compute programs were refused, so their draws emitted no pixels.
The UI survived because its shaders are simple. Fixes were ported from the
ZJOU / naixue / unified / CCS03 forks and merged in `74dacbe`; a QA review
caught a wrong 2-bit-per-lane selector in the `v_permlanex16` lowering, fixed
in `36174f2` to the ISA's 4 bits per lane. The refusal count fell dramatically
but the world was still black.

The remaining refusals had a different cause, found by installing Windows'
"Graphics Tools" capability and replaying a dumped PSO through the D3D12 debug
layer: `Shader wants wave lane count of 32 but minimum wave lane count for
device is 64`. GCN4/Polaris has a 64-lane minimum wave, so every console shader
emitted with a declared 32-lane wave was rejected at PSO creation with
`0x80070057`. `bd5cd0f` asks the device for `WaveLaneCountMin` and re-emits
console wave32 programs for wave64 on such hosts; wave32 and wave64 cache
entries are kept apart.

**4. Two OOM classes had to be fixed separately.**

- `memory::table()` used a `Vec` that doubled on a 1 MiB realloc during page
  table rewrites. Exact-size allocation fixed it (`9dd381b`).
- Loose host copies of title memory (4 MiB windows, used for the title's own
  interface-vertex allocations) were **explicitly never freed**. The source
  said so. With `VICTORY_CARD_BUFFERS_MIN_KB=16384` every such copy bypassed
  the nominal shadow cap, so private bytes climbed past 23 GB on a 16 GB
  machine and allocations started failing. `65ee9f9` evicts copies no view
  still references when the budget is reached, returning both the RAM and the
  budget via `Shadow::drop`.

Other ports that matter on 8 GB / 16 GB: `VICTORY_BIND_CACHE`, an 8 GB memory
policy, `VICTORY_TEXTURE_BACK`, removal of the texture budget gate (it refused
a texture the world needed, leaving holes), keeping the title's own FidelityFX
upscaler instead of forcing FSR4, nulling outputs of unimplemented pipelines
(instead of crashing), and `VICTORY_AMBIENT` as a stand-in for missing bounce
light.

## Memory: the last open problem

The eviction fix in `65ee9f9` is compiled and committed but **has not yet been
verified in a completed run**. To exercise it, set the minimum shadow-copy
size low enough that the 4 MiB loose windows are actually subject to the cap:

```powershell
$env:VICTORY_CARD_BUFFERS_MIN_KB = '4'
$env:VICTORY_CARD_BUFFERS_MB     = '4096'
```

Do **not** set `VICTORY_CARD_BUFFERS_MB=512`: even before the leak was
understood it warned `shadow budget is spent size_mb=50 live_mb=677 limit_mb=512`.

The 2 GiB snapshot buffer pool (`shadow.rs`, `POOL_BYTES`) is hardcoded and
still contributes to peak memory; lowering it is the next thing to try if
growth continues.

`VICTORY_D3D12_WARP=1` is **not** a workaround on 16 GB: it dies with hundreds
of `E_OUTOFMEMORY` on 4 MiB `shared_buffer` allocations. It is diagnostic only.

## Getting started on this machine

Requirements: Windows 10/11 x64, AVX2, Rust from `rust-toolchain.toml`, and the
MSVC C++ build tools (Desktop development with C++ workload). The title itself
must be supplied by the user; none of it is in this repository.

```powershell
copy victory.example.toml victory.toml   # set your own paths; this file is gitignored
cargo test --workspace                   # needs no game data
cargo xtask install-hooks                # asset-policy check on every commit
cargo run -p victory -- config
```

Two binaries are needed. **The plain release binary ignores `VICTORY_KEYS`** —
scripted keys are behind the `victory` crate's `diagnostics` feature
(`gameinput.rs:1253`). Use `diag` for any run that must get past first boot:

```powershell
cargo build --release -p victory --features victory-gpu/diagnostics --locked
cargo build --profile diag -p victory --features diagnostics,victory-gpu/diagnostics --locked
```

### 1. Warm the caches

Run this once, and **again every time the shader emitter changes** — the cache
is keyed by the translator, so a new emitter makes every cached entry stale.

```powershell
$env:VICTORY_MESH_EMULATION = '1'
$env:VICTORY_LOG = 'warn'
Remove-Item Env:VICTORY_SKIP_PIPELINES -ErrorAction SilentlyContinue
target\release\victory.exe translate --cache --pipelines --jobs 4 `
  E:\gtaxbox\shaders.rpf `
  E:\gtaxbox\game_scarlett_master.exe `
  E:\gtaxbox\XboxBvhBuilder.dll `
  E:\gtaxbox\amd_fidelityfx_upscaler_xbox.dll
```

It takes several minutes and reports how many programs were skipped and why.
`--pipelines` also builds the host pipeline library; it belongs to the GPU and
driver it was made on.

### 2. Run

```powershell
$env:VICTORY_KEYS           = '10:Y,20:Enter,30:Y,40:Enter,50:Enter,60:Y,70:Enter,80:Enter,100:Y,110:Enter,130:Enter,150:Y,160:Enter,180:Enter,210:Y,220:Enter,240:Enter,270:Enter,300:Enter,330:Enter,360:Enter,390:Enter,420:Enter,450:Enter,480:Enter,510:Enter,540:Enter,570:Enter,600:Enter,630:Enter,660:Enter,690:Enter,720:Enter,750:Enter,780:Enter,810:Enter,840:Enter,870:Enter,900:Enter'
$env:VICTORY_MESH_EMULATION = '1'
$env:VICTORY_MESH_BUFFER_MB = '16'
$env:VICTORY_SKIP_PIPELINES = '39f0e9aeb156a61c'   # CS_ScreenProbes_ActivateRays: ~85 s and 1.3 GB of compile
$env:VICTORY_CARD_BUFFERS_MIN_KB = '4'
$env:VICTORY_CARD_BUFFERS_MB     = '4096'
$env:VICTORY_AMBIENT        = '0.6'
$env:VICTORY_CAPTURE        = 'E:\gtaxbox-tools\capture-folder'   # use a FRESH folder
$env:VICTORY_CAPTURE_FRAMES = '1,16,128,1024,4096,8192,16000,16384,17000,18000,20000,24000,27337,32768,40000,45968'
$env:VICTORY_LOG            = 'info'

target\diag\victory.exe run E:\gtaxbox\game_scarlett_master.exe --console series-s --execute
```

Notes learned the hard way:

- Use `--console series-s`. Series X wants ~6.5 GB of physical-page commit and
  hit Windows error 1455 here. **The Windows paging file was not changed**, by
  decision; Series S boots fine with the default.
- The account picker reads `[Y] PLAYER [A]`. Enter maps to pad A, `Y` maps to
  the Y key. Enter-only scripts stall at 14–18 draws/frame.
- Start the shell with a long timeout (e.g. `-Timeout 10800000`). A 2400 s
  timeout once killed a healthy run. The world takes ~20–25 min to load after
  the keys clear first boot.
- Use potato `settings.xml` and a manual save. On a 1080p screen also set
  `VICTORY_UI_RESOLUTION=1920x1080`: the title saved `3840x2160` on first boot
  and lays its menu out for that size, so compositing the 4K UI plane down to
  1080p blurs the text. The switch backs up the title's `settings.xml` once
  (`=restore` undoes it); it does not touch the game package.
- A background shell captures output with `Tee-Object -FilePath <log>` so the
  counts below can be measured after a crash.

### 3. Verify

```powershell
$log = '<your err log>'
'shader does not translate : ' + (Select-String -LiteralPath $log -SimpleMatch 'shader does not translate').Count
'host pipeline refused     : ' + (Select-String -LiteralPath $log -SimpleMatch 'host pipeline refused').Count
'shader translated         : ' + (Select-String -LiteralPath $log -SimpleMatch 'shader translated').Count
'device removed            : ' + (Select-String -LiteralPath $log -SimpleMatch 'device removed').Count
Select-String -LiteralPath $log -SimpleMatch 'host mesh shader support mode=Emulate sm66=true hardware=false'
Get-ChildItem $env:VICTORY_CAPTURE -Filter '*.png' | Sort-Object Length -Descending | Select-Object -First 8 Name,Length
```

A solid-black frame is ~6,121 bytes at 1920×1080; a full-color frame is
1.4–2.5 MB. But **a large PNG only proves that the 2D presentation plane was
composited — it is not proof that the 3D world renders.** Check what is in the
image before claiming progress. Draws in world frames should be in the hundreds
to thousands; a few draws means the title is still stuck on a first-boot
screen. The 3D scene being black with high draws is the current, unsolved
failure.

### 4. Black-world diagnostics (all opt-in, no code change per run)

Three independent hypotheses are now testable with one binary:

1. **Which plane is real?** `VICTORY_LOG_PLANES=1` logs each PresentX plane's
   index, count, dimensions and format plus the last draw target's dimensions,
   for listed capture frames. `VanviroDev/VIctory` found plane 0 can be a
   surface the title never writes.
2. **Is the lit target populated?** `VICTORY_DUMP_TARGETS=1` with
   `VICTORY_CAPTURE_WORLD` dumps the G-buffer, the lit HDR target and the
   presented frame at one world frame. An RX 580 reference found the G-buffer
   complete but the lit HDR target dark — geometry present, lighting missing.
3. **Are lighting tables starved?** `VICTORY_SCREEN_PIPELINES=1` gives one-shot
   fullscreen pipelines a separate queue and a 20 s budget.

Two present experiments can then be toggled one at a time:
`VICTORY_PRESENT_LAST_TARGET=1` (make the last draw target the opaque base) and
`VICTORY_PRESENT_SUBRES=1` (subresource-0 copy). Both are off by default so a
normal run is byte-for-byte unchanged. Test them in that order, keeping the
same `VICTORY_CAPTURE_FRAMES`, and compare the PNGs and the log counts.

## What was deliberately NOT ported

These features come from other forks but are known to break this lineage or
this machine. Do not add them without a specific reason:

`VICTORY_THIN`, `VICTORY_ASYNC_SUBMIT`, `VICTORY_JOIN_PARTS`, `VICTORY_RELAY`,
`VICTORY_LAND`, `VICTORY_CARD_STEPS`, `VICTORY_SHOW_AFTER`,
`VICTORY_TEXTURE_COPY`, `VICTORY_LEVELS_ON_DEMAND`, `VICTORY_INDIRECT_REST`,
and the `9fea743` shader-cache format wholesale.

The texture budget gate was *removed* (`dbe60ff`) — it refused a texture the
world needed even with no override. WARP is diagnostic only (see above).

## Commands

```
victory inspect <exe|dll> [--imports] [--exports]
victory census [paths...] [--missing] [--strict]
victory lib-exports <import.lib> [--list]
victory shader-info [paths...] [--verbose] [--disasm] [--effects]
victory translate [paths...] [--validate] [--pipelines] [--list] [--jobs N]
victory translate [paths...] --cache [--pipelines] [--jobs N]
victory run <exe> [--execute] [--unimplemented trap|zero] [--strict]
            [--console series-x|series-s] [-- <title arguments>]
victory config
```

Logging: `VICTORY_LOG=victory_loader=trace,info` (release logs info and above).

### Windows shader-test validator

Tests use `dxil.dll` to validate SM 6.6 containers. An older SDK validator may
load but reject them with `Unknown shader model 'ps_6_6'`. Use a current x64
validator from [DXC releases](https://github.com/microsoft/DirectXShaderCompiler/releases)
or a current SDK and set `VICTORY_DXIL` for the test session:

```powershell
$env:VICTORY_DXIL = 'C:\tools\dxc\bin\x64\dxil.dll'
cargo test -p victory-shader --lib --locked -- --test-threads=1
```

The baseline has 3 hardware-dependent test failures
(`permutes_read_the_lane_named_and_zero_from_lanes_left_out`,
`fspx_programs_run_with_the_hardwares_dot_products`,
`image_atomics_of_64_bits`); they fail identically on a clean checkout of the
base commit and are not regressions. Otherwise: 251 passed, 3 ignored.

## Debugging switches

Build them in with `cargo build --profile diag -p victory --features diagnostics`.
Switches below are off when unset or `0`, unless the row says otherwise.

| Variable | Effect |
|----------|--------|
| `VICTORY_LOG=<target>=debug,...` | debug and trace output |
| `VICTORY_STACKS=20,60` | every thread's stack at those seconds |
| `VICTORY_WATCH=<rva>,...` | logs a title u32 when it changes |
| `VICTORY_POKE=<rva>:<byte>,...` | writes a title byte twice a second |
| `VICTORY_KEYS=30:Enter,35:X` | presses keys at those seconds, focus or not (needs `diagnostics` feature) |
| `VICTORY_CRASH_BREAKPOINTS=1` | first-chance breakpoints in `crashes.log` |
| `VICTORY_CRASH_SAVE=<rva>:<len>,...` | saves title memory on a crash |
| `VICTORY_CAPTURE=<dir>` | saves presented frames (powers of two, or `VICTORY_CAPTURE_FRAMES=<list>`) |
| `VICTORY_CAPTURE_WORLD=<list>` | frames at offsets from the first 500-draw frame |
| `VICTORY_DUMP_TARGETS=1` | with the above, saves every render target of those frames |
| `VICTORY_DUMP_WRITERS=<hash>,...` | saves textures a listed shader hash writes |
| `VICTORY_PEEK=<hex address>[:<bytes>],...` | logs title memory and view state in listed frames |
| `VICTORY_D3D12_DEBUG=1` | host debug layer |
| `VICTORY_D3D12_GBV=1` | GPU-based validation (slow) |
| `VICTORY_D3D12_DRED=1` | allocation and commands in flight on a GPU failure |
| `VICTORY_SKIP_PIPELINES=<hash>,...` | omit draws/dispatches containing a 16-digit shader hash |
| `VICTORY_GCN_SKIP=<hash>,...` | diagnostic builds only: refuse 16-digit container hashes before the host's AMD GCN compiler sees them (a crash there costs the whole process). Unset = no refusals; baseline unchanged |
| `VICTORY_GPU_TIMING=1` | time each list separately; slow lists logged with slowest commands |
| `VICTORY_TRACE_SHADERS=<hash>,...` | with DRED, log every use of a shader with its bindings |
| `VICTORY_D3D12_WARP=1` | software adapter (slow; diagnostic only here) |
| `VICTORY_DEBUG_NULL_VIEWS=1` | diagnostic builds only: 2D texture slots that would read zeros read a checkerboard — magenta where the title wrote a view the host cannot show, cyan where there is no view at all; distinguishes a missing texture from a surface lit/drawn black. Off by default |
| `VICTORY_PIPELINE_LOG=<file>` | a line per title pipeline created/first used/made or loaded |
| `VICTORY_PREBUILD_KEYS=<file>` | list pack keys without making anything |
| `VICTORY_SHADER_LOOP_LIMIT=<n>` | cap translated loop iterations per lane (own cache entries) |
| `VICTORY_MESH_EMULATION=1\|0` | force or disable compute+vertex mesh emulation |
| `VICTORY_MESH_BUFFER_MB=<n>` | intermediate buffer in MiB (`1..=1024`) |
| `VICTORY_MESH_DRAW_BUDGET=<n>` | indirect mesh-emulation draws per frame (default **512**; `0` = unlimited). Skips are warned once per power of two, not once per draw; bounds per-draw argument copies, root views and PSO first-binds |
| `VICTORY_MESH_POOL_MB=<n>` | hard cap on the whole global mesh-emulation buffer pool in MiB (`1..=1024`, default **128**). Clamps `VICTORY_MESH_BUFFER_MB` and the fallback ladder. The pool is made once and reused by every list after its submissions finish; no mesh draw allocates a buffer |
| `VICTORY_MESH_UAV_BARRIER=0` | turn off the whole-device UAV flush between the emulated mesh CS and the unpack VS/draw (on by default; the scratch buffer's UAV→SRV transition is still recorded). `0` restores the transition-only path for the indirect mesh-emulation draw |
| `VICTORY_PRESENT_LAST_TARGET` | substitute the frame's last draw target for PresentX plane 0 as the compositor's opaque base (opt-in experiment — **does not work on this tree**: the target is a 3840×2160 UI plane and the compositor produces an invalid command / `0x80004005`; keep off) |
| `VICTORY_PRESENT_SUBRES` | single-plane present copies subresource 0 with `CopyTextureRegion` instead of `CopyResource` (upstream #3257 experiment) |
| `VICTORY_ROOT_SIG_FALLBACK=1` | retry root signature serialization and creation without directly-indexed heap flags (0xC01/0xC00) if the host runtime rejects them; warns once with the flags and error (upstream #626 experiment) |
| `VICTORY_LOG_PLANES` | with `VICTORY_CAPTURE`, log each present plane's index/count/dimensions/format and the last draw target's dimensions; also logs the compositor's actual swap-chain size/format and each plane's SRV format (once per change, no capture needed) |
| `VICTORY_SCREEN_PIPELINES` | give no-input/no-depth fullscreen pipelines a separate queue and a 20 s wait budget, so one-shot lighting tables are not starved behind world pipelines (upstream #2435 experiment) |
| `VICTORY_AMBIENT=<share>` | scene-derived indirect light stand-in: a positive number is the share of the estimate (`0.6` default/unset, `0.8` tuned in the AMD fork), `off`/`0` disables; `constant:<level>` is the old flat constant. The estimate follows the title's `CS_CacheScreenSpaceRadiance` output and scene depth, and filters the magenta garbage probes left by uninitialized memory on AMD |
| `VICTORY_AMBIENT_SHADE=<strength>,<radius>` | creases' shade (default `1.0,0.6`) |
| `VICTORY_AMBIENT_SETTLE=<ms>[,<jump>[,<fresh s>]]` | slow mean's settling (default `250,3`; `0` disables clock-based settling) |
| `VICTORY_AMBIENT_AIR=<multiple>` | cap what the air scatters by a multiple of the light around (off by default) |
| `VICTORY_AMBIENT_FLOOR=<level>` | bounced-light floor under the estimated diffuse light: a room lit mostly by bounced light (the prologue's cell, lit from one window) gets almost none of the direct-only estimate and stays black; the floor keeps it at least this bright (units of `constant:<level>`; off by default) |
| `VICTORY_GI_STANDIN_SKIP=1` | skip upstream ScreenProbes ray/trace/temporal/filter passes on Polaris (no ray tracing); counter-clear passes stay active so indirect-arg buffers remain initialized |
| `VICTORY_GUARDED_DESCRIPTORS=0` | translator: read a descriptor only by the lanes EXEC lets run the access, not all that reach it (off switches back to the old reaching-alone rule); cache-keyed |
| `VICTORY_LIGHT_FORMAT_FLOAT=1` | host the packed light image as RGBA16F instead of packed R9G9B9E5 in R32_UINT. The effective format is one cached decision shared by resource creation, views, clears, copies and the Resolve gate; default off keeps the title's formats byte for byte |
| `VICTORY_FALLBACK_HEAPS=1` | bind one-slot shader-visible host view/sampler heaps where a list sets none, for directly-indexed root signatures (a UI draw that sets no heaps otherwise samples null descriptors and shows a flat gradient) |
| `VICTORY_PRESENT_ALL_RESOURCES=1` | show every resource listed by a PresentX plane, not just the first (planes here have `count=1`, so this changes nothing on this title — kept as a diagnostic) |
| `VICTORY_PRESENT_BASE_SIZE` | compose at the base plane's size (on by default here, for a 1080p display); `=0` restores the largest-plane size, which scales the 1080p scene to 4K and blurs the UI |
| `VICTORY_PRESENT_SHADER_COMBINE=1` | for exactly two planes, combine scene and UI in one shader draw (mip 0, saturated premultiplied alpha, opaque output) instead of two draws with target blending |
| `VICTORY_CARD_BUFFERS_MB=<n>` | cap on host copies of title buffers |
| `VICTORY_CARD_BUFFERS_MIN_KB=<n>` | copies smaller than this bypass the cap — set low to make the cap effective |
| `VICTORY_PLACED_UAV=1` | opt-in: mirror an unordered view of a texture the title placed itself onto the same resource shader views get, so compute writes are read by later passes instead of going to a null slot. `=0`/unset keeps the baseline "not mirrored" null path |
| `VICTORY_PLACED_NORMAL=1` | opt-in: zero ABI padding and inactive union words of placed SRV/UAV resource and view descriptions before recording a view shape, so one texture viewed twice does not make two shapes/lookups. Unset keeps the baseline representation |
| `VICTORY_SNAPSHOT_POOL_MIB=<n>` | snapshot buffers kept for reuse (default 512 MiB, was hardcoded 2 GiB; 0 disables reuse) — lowers resident memory on 16 GB machines |
| `VICTORY_XMEM_WATCH_FILTER=1` | opt-in (default **off**) XMem write-watch filter: leaves CPU-only, `PAGE_GRAPHICS_NOACCESS`/`READONLY`, host read-only/no-access and `XMEM_MAPPABLE` reservations unwatched; GPU copy-backs of `PAGE_GRAPHICS_READONLY` memory are skipped. Unwatched ranges a host copy takes are copied whole on refresh, so A/B the frame log (`xmem watch filter: … ranges skipped …`) before keeping it on |
| `VICTORY_IDLE_RECLAIM=0` | turn off the periodic release of idle title-memory shadow windows (on by default; reclaim starts past **half** of `VICTORY_CARD_BUFFERS_MB`, or at the window ceiling, and then drops every unused window) |
| `VICTORY_BUFFER_COPY_RECLAIM=0` | turn off reclamation of **cold registered-buffer copies** (on by default). A registered buffer keeps its guest entry when its copy is given back: under shadow-budget pressure the oldest copies no view, list or pending write holds go first, and the idle sweep drops copies unused for `VICTORY_BUFFER_COPY_IDLE_MS`; the next look makes a fresh one. Ported from `itkomarov/dirtemu` `4c1c518e3f` to free bytes for root-view windows (log: `registered-buffer copies reclaimed`) |
| `VICTORY_BUFFER_COPY_IDLE_MS=<n>` | age before an unreferenced registered-buffer copy goes in the idle sweep (default **10000**; pressure reclamation ignores it) |
| `VICTORY_IDLE_FRAMES=<n>` | ticks without a use before a window goes when there is no pressure (default 2; was 4) |
| `VICTORY_ROOT_VIEW_WINDOWS=<n>` | hard ceiling on live loose root-view windows, with oldest-used eviction (default 256) |
| `VICTORY_ROOT_VIEW_REGISTERED_LOOSE=1\|0` | route root views of registered buffers refused by `VICTORY_CARD_BUFFERS_MB` into bounded loose windows instead of per-address sinks (on by default; `0` restores the baseline sink/null fallback, the single-buffer sink pool and un-deduped fills) |
| `VICTORY_ROOT_VIEW_MB=<n>` | cap on the bytes refreshed per root view (default **1** MiB). `0`, `unlimited` and values above 513 MiB are now warned about and rejected, falling back to the default: an earlier unbounded path copied ~1.3 GB/frame and failed with `0x8007000E`. A positive value larger than 1 may be needed if a shader's data sits past the first MiB |
| `VICTORY_ROOT_VIEW_SINK_MB=<n>` | size of the single sink arena (1 MiB slots) for root SRV/UAV views with no host copy (default **64** MiB = 64 slots; CBVs use 64 KiB upload scratch and never enter the pool). `0` disables sinks and always binds a null raw view. With `VICTORY_ROOT_VIEW_REGISTERED_LOOSE=0` each sink is a separate buffer instead. Without a cap ~5000 refusals/frame each kept a fresh 1 MiB buffer until list reset, exhausting commit at scene load (`0x8007000E`) |
| `VICTORY_RENDER_SCALE=<factor>` | shrink the **swap chain** only (`0.5`, `0.75`; `1`/unset keeps the title's size). The title still renders into its own targets, so this saves swap-chain memory and sampling work, **not** the 7+ GB of host textures. A scaled single plane goes through the sampling compositor instead of `CopyResource` |
| `VICTORY_UI_RESOLUTION=<WIDTHxHEIGHT>` | opt-in: before title code starts, set the screen size the title saved in its own `settings.xml` (`<resolutionFullscreen>`) to this size, keeping one `settings.xml.bak`. The title lays out its UI for the **saved** size, not the presented one: a 4K save on a 1080p screen makes the UI twice too big, and the compositor's 4K→1080p downsample blurs the text (`clankenjoyer/scarlet-fps` 000954708c, `-Res`). Unset: no change. `=restore` copies the backup back. Touches only the title's user data under the configured data dir, never the game package |
| `VICTORY_TEXTURE_MAX=<pixels>` | cap a sampled host texture's largest side by leaving out its top mips (power-of-two 2D sampled textures only; never below 256 px). `auto` = 1024, dropping to 512 above 92% and 256 above 97% of the card's DXGI budget. Unset: title sizes unchanged. The largest memory win |
| `VICTORY_TEXTURE_MB=<n>` | per-texture host allocation budget in MiB, clamped to VRAM/4 (the small-VRAM preset rule). Top mips are left out until the estimated allocation fits; combines with `VICTORY_TEXTURE_MAX`. Unset: no byte budget |
| `VICTORY_AUDIO_CAPTURE=<file.wav>` | record what the title plays |
| `VICTORY_XMA_DUMP=<dir>` | save the first 32 XMA voices' context and input |
| `VICTORY_UI_DOWNSAMPLE=level\|box4` | `box4` averages four taps when the 3840×2160 interface plane is composed into 1920×1080; the default `level` keeps the original single bilinear tap, which can erase thin glyph strokes |
| `VICTORY_UI_ALPHA=premul\|straight` | chooses the interface-plane blend equation; default `premul` matches the current premultiplied path |
| `VICTORY_UI_ALPHA_HIST=1` | log-only alpha histogram of the interface plane (no image dumps) |
| `VICTORY_LOG_WRITERS=1` | log-only writer rows for render targets, including a bounded interface-plane mode |
| `VICTORY_DUMP_INTERFACE_ONLY=1` | scope writer dumps to the 3840×2160 interface plane; dump destinations are validated to stay outside the repository |
| `VICTORY_SHADER_DIAG=1` | log the barycentric capability verdict and refusal counts by reason |
| `VICTORY_MESH_ATTR_DIAG=1` | bounded CPU-side report of the emulated-mesh vertex record layout (overruns, overlaps, zero columns) |

### Memory switches for this card (opt-in)

The title's own render targets cannot be resized from the host: their sizes
are written into its texture/streaming tables and its detiler expects the
exact console mip footprint. What *can* be reduced is the host side. To aim
at a 1080p image on the 8 GB card, start with:

```powershell
$env:VICTORY_CARD_BUFFERS_MIN_KB = '4'      # make the cap apply to loose windows
$env:VICTORY_CARD_BUFFERS_MB     = '768'    # 256-768 MiB, not the README's 4096
$env:VICTORY_SNAPSHOT_POOL_MIB   = '64'     # shadow snapshots, was 512 (hardcoded 2 GiB)
$env:VICTORY_TEXTURE_MAX         = '1024'   # try 'auto' for 1024/512/256 VRAM tiers
$env:VICTORY_RENDER_SCALE        = '0.75'   # or 0.5; swap chain only
$env:VICTORY_ROOT_VIEW_MB        = '1'      # default now; 0 = unlimited, do not use here
$env:VICTORY_ROOT_VIEW_WINDOWS   = '256'    # default; loose windows are 1-2 MiB now
$env:VICTORY_IDLE_FRAMES         = '2'      # default; 1 is more aggressive
$env:VICTORY_MESH_DRAW_BUDGET    = '512'    # 256 if working set still climbs; 0 = unlimited (do not use here)
$env:VICTORY_MESH_POOL_MB        = '64'     # hard ceiling on the global mesh pool (default 128)
$env:VICTORY_MESH_BUFFER_MB      = '16'     # output scratch inside that ceiling
$env:VICTORY_ROOT_VIEW_SINK_MB   = '64'     # arena of 1 MiB slots for no-copy root views; 0 = always null
$env:VICTORY_ROOT_VIEW_REGISTERED_LOOSE = '1' # default; 0 restores the per-address sink/null baseline
```

`VICTORY_XMEM_WATCH_FILTER=1` is a separate A/B experiment, **off by default**:
XMem reservations that are CPU-only, GPU/host read-only, or mappable
(physical-page placeholders) are left unwatched, and host copies do not put
bytes back into `PAGE_GRAPHICS_READONLY` allocations. A diagnostics build logs
`xmem watch filter: … ranges skipped …` next to the `watches … MB checked`
line; keep the switch only if the check overhead drops more than the whole
copies of unwatched ranges cost.

The mesh budget is what keeps the recovered ~4000 indirect draws/frame from
turning into an allocation failure at scene load: it renders far more geometry
than the old dropped-draw baseline while the number of argument copies, root
views and PSO first-binds per frame stays bounded. On 16 GB RAM / 8 GB VRAM,
start with `VICTORY_MESH_DRAW_BUDGET=512` and `VICTORY_MESH_POOL_MB=64`; if the
working set still grows, drop the budget to 256 and the pool to 32 before
touching the paging file. A diagnostics build logs the executed/skipped mesh
draws and the sinks created/reused/nulled once a frame
(`indirect mesh-emu draws and root-view sinks this frame`).

The root-view refresh cap is the single biggest CPU/memory lever: with
`VICTORY_ROOT_VIEW_MB=0` (the former unlimited default) the crashed run copied
~1.3 GB/frame into ~1000 root views, took ~57k page faults/frame, and died
with `0x8007000E` in `shared_buffer`. The default is 1 MiB again. Loose
windows are also 1-2 MiB instead of 4-8 MiB, capped at 256 by default and
reclaimed at half the shadow budget. The logs report `loose windows: n/m
(x MiB, shadow total y MiB)` once a frame (diagnostics build) — watch that
line for growth before another allocation failure.

`VICTORY_TEXTURE_MAX=512` is the next step if the working set still grows;
it quarters the bytes of every capped texture again. Quality drops with the
top mips (fine detail / distant surfaces get softer), so do not go below 256
on this title. On 16 GB RAM the paging file was deliberately left at the
Windows default; a large `--console series-s` profile plus these caps is the
only way this card has been kept inside its budget. `VICTORY_TEXTURE_MB=1536`
(VRAM/4 on an 8 GB card) is an alternative byte-budget form of the same cap.

Every build appends unhandled exceptions, panics and host GPU failures to
`crashes.log` in the title's data folder.

## Repository policy

This repository contains **source only**. No game data, captures, saves,
local configuration or paths to a user's files are committed. `.gitignore` is
the first line of defence; `cargo xtask policy` (also run by the pre-commit
hook in `.githooks/`) is the authoritative check. See `docs/asset-policy.md`.

## Credits

This fork would not exist without the people who did the hard parts first.
Fixes were ported from these forks (commit hashes are where the idea came
from, not necessarily the hash in this tree):

| Fork | What we took |
|------|--------------|
| [yoraudev/VIctory](https://github.com/yoraudev/VIctory) — `gpu/mesh-emulation` @ `d62ba28` | The baseline. Compute + unpack-vertex mesh emulation; the only lineage that drew this title's mesh geometry on Polaris |
| [Marvisak/VIctory](https://github.com/Marvisak/VIctory) — PR #1997, `fdc5ff5` (Yaekai, swarm, Blitz Studios) | Multi-plane PresentX compositing — the fix for the black intro, menus and HUD |
| [FQY55kai/ZJOU-VICTORY](https://github.com/FQY55kai/ZJOU-VICTORY) | `11cdbec` bindless image dims / 8-dword size loads; `da327bf` unhostable descriptor dwords dropped instead of refusing the shader; `212a81e` `v_permlanex16_b32` (itself ported from JMAN `39979ac`); `7035d5d` unmatched `v_interp_p1` and `v_cvt_f32_f64`; `946be86` f64 abs/neg; `c156d64` weighted interpolation; `acf478b` the original bind-cache idea |
| [JozefDeTremmerie/CCS03](https://github.com/JozefDeTremmerie/CCS03) | `7d0087c` wave64 mask restored from scalar copies; PR #999 (`f5c03f3`, by cxy0072019-sketch) `VICTORY_TEXTURE_BACK` |
| [naixue2233/Victory-naixue2233](https://github.com/naixue2233/Victory-naixue2233) and [Itsbatt/victory-unified](https://github.com/Itsbatt/victory-unified) | `9896391`, `90228a7`, `a3d3bc9` — descriptor-selection and lane-mask recovery research (the `ir.rs::unspill` variants did not apply to this tree; the applicable parts were already present) |
| [codec-d/cool_fox](https://github.com/codec-d/cool_fox) `ca1d519`, [GabrieelDuart/GabeGTA6](https://github.com/GabrieelDuart/GabeGTA6), [Op-lite/victory-scarlett](https://github.com/Op-lite/victory-scarlett) | Bind cache (`VICTORY_BIND_CACHE`) and low-VRAM profiling work |
| [kzkvf88zhs-boop/ANYDEV](https://github.com/kzkvf88zhs-boop/ANYDEV), [shadany7824/LowVI](https://github.com/shadany7824/LowVI), [techselect/VIctory](https://github.com/techselect/VIctory), [Corgansm/victory-corgi](https://github.com/Corgansm/victory-corgi), [soldsawn/victory-nvidia-8gb](https://github.com/soldsawn/victory-nvidia-8gb) | Descriptor tracking by `s_cselect`/`s_cmov`, reused-register I/O, 8 GB memory policy research |
| [Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD) | `2a000c1` `find_reaching` — loose root-view copies with enough reach; `06031237`/`4f45ab88`/`cd9f78ce` constant ambient fill; `fffafee` budget scaling; `ffc2cf6` RAM-band hysteresis; `df71546` descriptor-table reuse; `d566e33` null-UAV hang guard |
| [rorodev6/victory-megafork-amd](https://github.com/rorodev6/victory-megafork-amd) | `e9428969` magenta-probe filter; `85a663d3`/`0ce46d5a` two-plane compose shader (via codec-d/cool_fox `641835a4`/`581b0cb9`); `8c26061` descriptor-kind and object-lifetime fixes; `1f58d913` raw view handling; `3c81420` indirect batching |
| [rorodev6/victory](https://github.com/rorodev6/victory) `8604369` | The AMD-verified overlay shader (`SampleLevel(...,0)`, `SV_Position`-based UV, `VICTORY_UI_PLANE`); pause menu text and icons on RX 6700 XT |
| [itkomarov/dirtemu](https://github.com/itkomarov/dirtemu) — RX 570 / Polaris | `4c1c518e` registered-buffer copy reclamation, heap-generation identity and dynamic-slot release; `7771a7b` missing-root-buffer rejection and idle reclaim; `4054d81` small wave32 groups on wave64; `b247615` `StaticMiss` ray profile; `071b363` SM65 barycentrics; `023f6bb` `compose.rs`; `0721bc9` deferred pipeline stores. `docs/mesh-fallback.md` and the RX 570 timeout notes guided the memory caps |
| [abdellahgh01/VIctory-RX580](https://github.com/abdellahgh01/VIctory-RX580) `a7f2a6c` | The RX 580 root-constant fix: dword 4 is a constant, not a root view's offset — 11 post-process shaders were dropped every frame |
| [fxceless/victory-fork](https://github.com/fxceless/victory-fork) | `2eade68` texture-block gate; `9e90746` static-sampler ordering; small-VRAM launcher presets |
| [clankenjoyer/scarlet-fps](https://github.com/clankenjoyer/scarlet-fps) | `00095470` the `-Res` launcher fix — saved screen size follows the display (we expose it as `VICTORY_UI_RESOLUTION`); `b4e351c` shadow big-compare fix |
| [trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA) | `8fc2254` present timing, `3f054e4` present to the title's window, `1d3b414` descriptor-slot return, `74d6f24` aliased-texture pinning; `321`/`477` root-view window sizing research |
| [TaynanGT/Vice-Tay](https://github.com/TaynanGT/Vice-Tay) | PR #238 — `LOOSE` read-only paths and per-key constructor tickets so allocations happen outside the cache lock; PR #179 `VICTORY_UI_PLANE` |
| [JMAN730/project-flamingo](https://github.com/JMAN730/project-flamingo) PR #808 | The barycentric capability probe (`SFI0_BARYCENTRICS` + `BarycentricsSupported`) and the no-mesh/no-barycentrics field reports; the GS fallback itself does not apply to GCN4 |
| [insenzaboor/victory-rtx3060](https://github.com/insenzaboor/victory-rtx3060) `66d0896` | `VICTORY_BUDGET_PACK` — 256-byte indirect-work budgets packed as slots in 64 KiB slabs instead of one buffer each |
| [PAG6Port](https://github.com/amirshaker000/PAG6Port), [LakshanSivakumar/Native-Victory-macOS](https://github.com/LakshanSivakumar/Native-Victory-macOS) | `7950290`/PR #409 barycentric `SV_Barycentrics` second-pass lowering and live-phi retry (`VICTORY_JOIN_FIX`), PR #374 half-value interpolation; GDKX ABI reference material |
| [computermakemegta6/VIctory-BigCheese](https://github.com/computermakemegta6/VIctory-BigCheese), [skornuta/victory-memory-stack](https://github.com/skornuta/victory-memory-stack), [ToLIManl/VIctory-Hydra](https://github.com/ToLIManl/VIctory-Hydra), [SplendiferousDev/victory-linux](https://github.com/SplendiferousDev/victory-linux) | Memory-budget, texture-cap, BAR-window and shadow-eviction research; no direct code taken from the docs-only memory-stack patches |

Also consulted while chasing the same problems:
[vi-7900xtx](https://github.com/gleaf-6/VIctory-7900XTX-),
[victory-8gb-linux](https://github.com/meeyao/victory-8gb-linux.git),
[victory-laptop-8gb](https://github.com/lordon1a/victory-laptop-8gb.git),
[Victory-Rx580](https://github.com/kauazaniboni/Victory-Rx580.git),
[vilocity](https://github.com/voidopcode/vilocity.git),
[DexNom's PSO fixes](https://github.com/naixue2233/Victory-naixue2233),
and the upstream VIctory contributors behind PRs #1240 and #999.

A QA pass on this fork caught a wrong 2-bit-per-lane selector in the
`v_permlanex16` lowering; the fix is in `36174f2`.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
