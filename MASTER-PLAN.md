# MASTER PLAN — orchestrated stabilization (external handoff plan)

This document is an agent-ready execution plan supplied as a handoff. It is a
**process framework** (roles, phases, gates, prompts), not a statement of verified
facts about this machine.

**Authority order — read `MASTER-CONTEXT.md` first.** Where this plan's generic
profiles conflict with measured data from the user's hardware, the measured data
in `MASTER-CONTEXT.md` wins. Section 0 below records those conflicts explicitly.

No game data, captures, saves, or absolute user paths belong in this repository.

---

## 0. Reconciliation with verified local data (read before executing)

The plan below is sound as an orchestration discipline. These specific values
must be corrected before any agent follows them on this PC:

| Plan says | Verified local fact (authoritative) |
|---|---|
| Profile A `VICTORY_AMBIENT=0.6`, `FLOOR=0.1` | Working config uses `VICTORY_AMBIENT=constant:0.8`, `AMBIENT_AIR=1.5`, floor unset. The scene-derived estimate + floor exists but is not the validated default here |
| Stable profile `VICTORY_CARD_BUFFERS_MB=768`, `TEXTURE_MAX=1024` | The verified 45-min 0-crash run used `4096` / `512`. The 768 MB cycles were stable but ~0.6-1.0 fps and had high refusals |
| Stable profile `VICTORY_GI_STANDIN_SKIP=1` | Unset in the verified working config; ray passes are skipped only as a diagnostic |
| Stable profile `VICTORY_MESH_DRAW_BUDGET=512` | Working config uses `4096` (budget 512 is the code default; 4096 was tuned) |
| `VICTORY_KEYS` long static schedule | Static keys stalled on splash; the adaptive `VICTORY_AUTOPLAY=1` observer is what produced the 997-sample workable run. Do not substitute static keys |
| Known test failure `permutes_read_the_lane_named_and_zero_from_lanes_left_out` | Actual pre-existing failures on clean HEAD `dfbd905` are `a_texture_written_in_one_format_reads_in_another_through_a_placed_view`, `fspx_programs_run_with_the_hardwares_dot_products`, `image_atomics_of_64_bits` |
| `VICTORY_UI_RESOLUTION=1920x1080` may cause suspend/resume termination | Confirmed in local docs: applying it at all can end the title; idempotency ≠ safety. Downsample-only path is the safe default |
| `VICTORY_SNAPSHOT_POOL_MIB` default 64 | Already implemented and in the working config |
| Diagnostic build command | Correct form is `cargo build --profile diag -p victory --features diagnostics`. `cargo build --profile diag` **alone omits the feature** and silently compiles the diagnostics switches out — this invalidated a validation run |
| "Captures prove visual improvement" | Full-color PNGs here were the composited 2D splash plane, not the 3D world. Only live-window observation counts |

The four fixes added in this session (`VICTORY_GCN_SKIP`, `VICTORY_PLACED_UAV`,
`VICTORY_PLACED_NORMAL`, `VICTORY_DEBUG_NULL_VIEWS`) are **opt-in and
unvalidated**. The plan's Phase 3-5 are exactly how they should be tested. The
first validation attempt was broken (missing `--features diagnostics`); the
second was cancelled by the user. Do not report them as working until the live
window shows it.

Everything below is the supplied plan verbatim.

---

# MASTER PLAN: Fix `kalinizer/victory-polaris`

Target: stabilize and improve the VIctory Polaris fork for AMD Polaris / GCN4 hardware, specifically RX 560 XT / 8 GB VRAM / 16 GB RAM / Windows / D3D12 Feature Level 12.0.

Primary rule: **Do not guess. Do not apply blind patches. Every fix must have evidence, a test gate, and a rollback path.**

## 1. Mission

Bring the Polaris fork to the most stable possible state given the documented issues:

1. Prevent `E_OUTOFMEMORY` and repeated `device removed`.
2. Make memory eviction observable and provable.
3. Reduce or safely route around refused shaders.
4. Fix or reduce UI/HUD blur caused by 4K UI plane downscaling.
5. Fix or mitigate tonemap/exposure issues where possible.
6. Keep the repository clean: no game data, no user paths, no assets, no copyrighted material.
7. Preserve upstream GPL-3.0-or-later compliance and the repository asset policy.

## 2. Non-Negotiable Rules for All Agents

Every agent must obey these rules.

### 2.1 No blind code changes

Before editing code, the agent must identify:

- Exact file path.
- Exact function.
- Exact error or log line proving the problem.
- Expected observable improvement.
- How to roll back.

If any of these are unknown, the agent must create an investigation task first.

### 2.2 No game data in repository

Agents must never commit:

- Game executables.
- `.rpf` files.
- Shader caches from user data.
- Saves.
- Captures.
- PNGs.
- Paths containing user-specific directories.
- Configuration files with local paths.

The repository must remain source-only.

### 2.3 Every fix requires proof

A fix is not complete until at least one of these is true:

- A Rust unit test passes.
- A log counter improves measurably.
- A crash disappears across repeated runs.
- A captured frame proves visual improvement.
- A telemetry report proves gameplay progression.

### 2.4 Never invalidate the shader cache silently

Any change to shader translation requires:

```powershell
cargo run -p victory -- translate --cache --pipelines --jobs 4 `
  <shaders.rpf> `
  <game_scarlett_master.exe> `
  <XboxBvhBuilder.dll> `
  <amd_fidelityfx_upscaler_xbox.dll>
```

If the translator changes and cache is not rebuilt, results are invalid.

### 2.5 Never test only for 1 minute

The title can take 10–35 minutes to reach gameplay. Short runs are not valid evidence for world-rendering fixes.

Minimum meaningful runtime:

- Smoke test: 5 minutes.
- Stability test: 45 minutes.
- Full validation: 60–90 minutes.

## 3. Agent Architecture

Use the following agent roles.

### Agent 0: Orchestrator

Responsibilities:

- Owns the task board.
- Assigns tasks.
- Prevents parallel conflicting changes.
- Ensures every task has evidence and rollback.
- Decides whether a patch is accepted or rejected.

The Orchestrator must not write large code patches directly unless all subagent reports are complete.

### Agent 1: Repo Recon Agent

Responsibilities:

- Locate exact files and functions.
- Produce a map of relevant modules.
- Identify where logs are emitted.
- Identify where environment variables are read.
- Identify exact code paths for memory, present, shader translation, and device removal.

Expected output:

```text
/docs/agent-reports/repo-map.md
```

Must contain:

- Memory system file paths.
- Present/compositor file paths.
- Shader translator file paths.
- GPU/device command submission file paths.
- Logging/telemetry file paths.
- Where environment variables are parsed.
- Where pipeline skip hashes are checked.

### Agent 2: Memory Stability Agent

Responsibilities:

- Fix OOM and shadow-copy growth.
- Make snapshot pool configurable.
- Verify eviction logs.
- Reduce root-view pressure.
- Validate memory counters.

Primary issues:

- Hardcoded or excessive snapshot pool.
- Loose root-view windows.
- Registered-buffer copies.
- Shadow budget pressure.
- Intermittent `device removed` from memory pressure.

### Agent 3: GPU / Device Removal Agent

Responsibilities:

- Diagnose `device removed`.
- Add or improve device removed reason reporting.
- Reduce descriptor/root-view pressure.
- Verify guarded descriptor behavior.
- Add safe fallbacks when PSO creation fails.
- Identify shader hashes that must be skipped on Polaris.

Primary errors:

```text
device removed
host pipeline refused
DXGI_ERROR_DEVICE_REMOVED
DXGI_ERROR_DEVICE_HUNG
0x887A0005
0x887A0006
0x80070057
0x8007000E
```

### Agent 4: Shader Translation Agent

Responsibilities:

- Count refused shaders.
- Classify refusal reasons.
- Identify which refusals are fatal.
- Propose lowering paths where possible.
- Propose skip/null/ambient fallbacks where impossible.
- Ensure skipped shaders do not black-screen the world.

Known problem classes:

- 64-bit image atomics.
- Lane masks.
- Barycentrics.
- Wave32-to-wave64 conversion.
- GFX10-specific instructions.
- BVH builder shaders.
- Merged geometry stages.

### Agent 5: Present / UI Agent

Responsibilities:

- Fix black intro/UI compositing regressions.
- Fix blurred HUD/menu text.
- Verify plane composition.
- Validate UI resolution behavior.
- Prevent suspend/resume crash when changing UI resolution.

Known problems:

- UI plane is 3840×2160.
- Display may be 1920×1080.
- Bilinear downsample blurs text.
- `VICTORY_UI_RESOLUTION=1920x1080` may trigger suspend/resume and terminate title.

### Agent 6: Telemetry / QA Agent

Responsibilities:

- Parse logs.
- Produce objective metrics.
- Compare baseline vs patched runs.
- Detect false progress.
- Verify whether large PNGs are splash planes or real 3D world.
- Produce final pass/fail report.

Primary output:

```text
/docs/agent-reports/qa-report.md
```

## 4. Source of Truth

Agents must use these as authoritative evidence.

### 4.1 Logs

Collect:

```text
stdout.log
stderr.log
crashes.log
observer.log
pipeline.log
telemetry.csv
```

Recommended log environment:

```powershell
$env:VICTORY_LOG = "info"
```

For deep diagnosis:

```powershell
$env:VICTORY_LOG = "victory_loader=trace,info"
```

### 4.2 Key counters

Every QA report must include:

```text
shader translated count
shader does not translate count
host pipeline refused count
device removed count
executed indirect mesh draws
skipped indirect mesh draws
loose windows count
loose windows MiB
shadow total MiB
registered-buffer copies reclaimed
snapshot pool MiB
private working set
GPU memory estimate
present plane count
present plane dimensions
captured PNG sizes
average FPS by stage
```

## 5. Baseline Procedure

Before any code change, agents must produce a clean baseline.

### 5.1 Create branch and tag

```powershell
git checkout main
git pull
git checkout -b fix/polaris-master-plan
git tag baseline/pre-fix
```

### 5.2 Build both binaries

Plain release:

```powershell
cargo build --release -p victory --features victory-gpu/diagnostics --locked
```

Diagnostic build:

```powershell
cargo build --profile diag -p victory --features diagnostics,victory-gpu/diagnostics --locked
```

Note: plain release ignores `VICTORY_KEYS`. Use `diag` for boot automation.

### 5.3 Run workspace tests

```powershell
cargo test --workspace
```

Expected known baseline failures from README:

```text
permutes_read_the_lane_named_and_zero_from_lanes_left_out
fspx_programs_run_with_the_hardwares_dot_products
image_atomics_of_64_bits
```

If only those fail, baseline is acceptable.

If additional tests fail, stop and triage before making feature changes.

### 5.4 Run asset policy check

```powershell
cargo xtask policy
```

Must pass.

Install hooks if not installed:

```powershell
cargo xtask install-hooks
```

## 6. Environment Profiles

Agents should use named profiles. Do not invent random variables.

### 6.1 Profile A: Baseline Stable

Use first to reproduce documented behavior.

```powershell
$env:VICTORY_MESH_EMULATION = "1"
$env:VICTORY_MESH_BUFFER_MB = "16"
$env:VICTORY_CARD_BUFFERS_MIN_KB = "4"
$env:VICTORY_CARD_BUFFERS_MB = "4096"
$env:VICTORY_AMBIENT = "0.6"
$env:VICTORY_LOG = "info"
```

### 6.2 Profile B: Low-Memory Polaris

Use if OOM, commit failure, or working set growth occurs.

```powershell
$env:VICTORY_MESH_EMULATION = "1"
$env:VICTORY_MESH_BUFFER_MB = "16"
$env:VICTORY_MESH_POOL_MB = "64"
$env:VICTORY_MESH_DRAW_BUDGET = "512"

$env:VICTORY_CARD_BUFFERS_MIN_KB = "4"
$env:VICTORY_CARD_BUFFERS_MB = "768"

$env:VICTORY_SNAPSHOT_POOL_MIB = "64"

$env:VICTORY_ROOT_VIEW_MB = "1"
$env:VICTORY_ROOT_VIEW_WINDOWS = "256"
$env:VICTORY_ROOT_VIEW_SINK_MB = "64"
$env:VICTORY_ROOT_VIEW_REGISTERED_LOOSE = "1"

$env:VICTORY_IDLE_FRAMES = "2"
$env:VICTORY_BUFFER_COPY_RECLAIM = "1"
$env:VICTORY_BUFFER_COPY_IDLE_MS = "10000"

$env:VICTORY_TEXTURE_MAX = "1024"
$env:VICTORY_RENDER_SCALE = "0.75"

$env:VICTORY_AMBIENT = "0.6"
$env:VICTORY_AMBIENT_FLOOR = "0.1"

$env:VICTORY_LOG = "info"
```

### 6.3 Profile C: Black-World Diagnosis

Use when the game appears to reach gameplay but screen remains black or exposure is broken.

```powershell
$env:VICTORY_LOG_PLANES = "1"
$env:VICTORY_DUMP_TARGETS = "1"
$env:VICTORY_CAPTURE_WORLD = "0,1,16,128"
$env:VICTORY_SCREEN_PIPELINES = "1"
$env:VICTORY_AMBIENT = "0.6"
$env:VICTORY_AMBIENT_FLOOR = "0.1"
$env:VICTORY_DEBUG_NULL_VIEWS = "1"
```

Use only with a fresh capture directory.

### 6.4 Profile D: Device Removal Diagnosis

Use when the host device is removed.

```powershell
$env:VICTORY_D3D12_DEBUG = "1"
$env:VICTORY_D3D12_DRED = "1"
$env:VICTORY_GPU_TIMING = "1"
$env:VICTORY_PIPELINE_LOG = "pipeline.log"
$env:VICTORY_LOG = "info"
```

Optional, very slow:

```powershell
$env:VICTORY_D3D12_GBV = "1"
```

Use GBV only for short isolated runs.

## 7. Issue Backlog and Acceptance Criteria

### Issue 1: Memory exhaustion / `E_OUTOFMEMORY`

Symptoms:

```text
E_OUTOFMEMORY
0x8007000E
shared_buffer allocation failed
shadow budget is spent
private bytes climbing
device removed after memory pressure
```

Likely causes:

1. Snapshot pool too large or hardcoded.
2. Loose root-view windows not evicted.
3. Registered-buffer copies not reclaimed.
4. Root-view refresh copying too much data per frame.
5. Sink pool unbounded.
6. Texture budget too high.

Required evidence:

```text
shadow total MiB
loose windows count
loose windows MiB
registered-buffer copies reclaimed
root view sink count
root view sink MiB
private working set
E_OUTOFMEMORY line
allocation size
```

Fix plan:

- **Patch M1:** Make snapshot pool configurable (`VICTORY_SNAPSHOT_POOL_MIB`, default 64 MiB on Polaris, clamp 0..2048, log startup size).
- **Patch M2:** Add per-frame memory telemetry in diagnostic builds (`shadow_total_mib=... loose_windows=... loose_mib=... registered_copies=... sink_mib=... snapshot_mib=...`).
- **Patch M3:** Enforce root-view caps (`VICTORY_ROOT_VIEW_MB`, `_WINDOWS`, `_SINK_MB`, `_REGISTERED_LOOSE`).
- **Patch M4:** Validate idle reclaim (`VICTORY_IDLE_FRAMES`, `VICTORY_BUFFER_COPY_RECLAIM`, `VICTORY_BUFFER_COPY_IDLE_MS`).

Acceptance: no `E_OUTOFMEMORY` in 45-min run; shadow under cap; loose windows bounded; reclaim logs appear under pressure; no boot/menu regression; tests and policy pass.

### Issue 2: Device removed / device hung

Symptoms:

```text
device removed
DXGI_ERROR_DEVICE_REMOVED
DXGI_ERROR_DEVICE_HUNG
0x887A0005
0x887A0006
host device removed within seconds
frames present black
```

Likely causes:

1. Root-view descriptor pressure.
2. Unbounded indirect mesh draws.
3. AMD driver fault from high shader compile concurrency.
4. Unsupported shader feature causing GPU hang.
5. Missing descriptor heaps.
6. Excessive UAV barriers or invalid resource states.
7. Memory exhaustion masquerading as GPU removal.

Required evidence:

```text
device removed count
last pipeline created
last shader hash before removal
DRED output
root view count
descriptor heap count
mesh draws executed/skipped
VICTORY_PIPELINE_LOG tail
GPU timing slowest commands
```

Fix plan:

- **Patch G1:** Log `GetDeviceRemovedReason` on removal.
- **Patch G2:** Last-command breadcrumb before `ExecuteCommandLists` in diagnostics (`submit list=... frame=... draws=... dispatches=... last_pipeline=... last_shader=...`).
- **Patch G3:** Cap indirect mesh draws (`VICTORY_MESH_DRAW_BUDGET`, reduce to 256 and pool 32 if working set grows).
- **Patch G4:** Reduce shader compile concurrency (`VICTORY_PIPELINE_WORKERS=2`).
- **Patch G5:** Skip known fatal shader hashes via `VICTORY_SKIP_PIPELINES` only with evidence.

Acceptance: zero device removals in 45 min, or removal deterministic and tied to one hash allowing safe skip.

### Issue 3: Refused shaders

Symptoms:

```text
shader does not translate
host pipeline refused
shader wants wave lane count of 32 but minimum wave lane count for device is 64
64-bit image atomics
barycentrics
lane mask
descriptor chosen by control flow
```

Required evidence:

```text
shader hash
program type
refusal reason
first seen frame
pipeline hash
draw or dispatch count
whether skip changes behavior
```

Output file: `/docs/agent-reports/refused-shaders.md` with table:

```text
| hash | type | reason | fatal? | workaround | result |
```

Fix plan:

- **Patch S1:** Classify refusals (translatable with lowering / reduced precision / skip / null output / ambient stand-in / upstream port).
- **Patch S2:** Verify wave32→wave64 re-emission (queries `WaveLaneCountMin`, detects 64, re-emits, keeps cache entries separate).
- **Patch S3:** 64-bit atomics fallback (32-bit if safe, or null output, or skip; no unsafe CAS emulation).
- **Patch S4:** Barycentrics fallback (`SV_Barycentrics` if supported, else compute from positions, else disable effect).
- **Patch S5:** Safe null-output fallback for non-critical compute.

Acceptance: fatal refusal count decreases, or remaining are classified and safely skipped; no black-screen regression; telemetry equal or better.

### Issue 4: UI/HUD blur

Symptoms:

```text
menus/HUD text blurred gradient
navigation works by sound
UI plane 3840x2160 composited to 1080p
VICTORY_UI_RESOLUTION triggers suspend/resume crash
```

Required evidence:

```text
present plane count
plane dimensions
plane formats
swap chain size
compositor size
VICTORY_LOG_PLANES output
captured UI frame
```

Fix plan:

- **Patch U1:** Verify both planes presented (`plane 0: world`, `plane 1: UI/splash/menu`).
- **Patch U2:** Use 4-tap box downsample (HLSL concept shown in original plan).
- **Patch U3:** Safe UI resolution path: patch saved `settings.xml` before launch with backup, or intercept display enumeration, or keep 4K plane and improve downscale only. Choose least unstable.

Acceptance: UI text readable, navigation functional, no suspend/resume crash, no present regression.

### Issue 5: Tonemap/exposure extremes

Symptoms:

```text
blown highlights
dark ground
poorly exposed HDR image
lit HDR target non-zero but visually wrong
```

Required evidence: G-buffer dumps, lit HDR target dumps, presented frame dumps, NaN/Inf warnings, ambient estimate values, exposure values.

Fix plan:

- **Patch T1:** NaN/Inf scrub before tonemap/exposure.
- **Patch T2:** Ambient stand-in (`VICTORY_AMBIENT`, `VICTORY_AMBIENT_FLOOR`), tune down if washed out, up if interiors dark.
- **Patch T3:** Skip broken GI probes safely (`VICTORY_GI_STANDIN_SKIP`), keep indirect args initialized.

Acceptance: lit HDR non-zero, plausible histogram, no sustained pure white/black, no oscillation, no crash from skipped passes.

## 8. Execution Order

- **Phase 0: Baseline** (QA): build release and diag, run tests, policy, baseline profile, save report. Stop if baseline cannot be reproduced.
- **Phase 1: Memory Stabilization** (Memory): snapshot pool configurability, telemetry, root-view caps, idle reclaim, low-memory profile, compare counters. Gate: no `E_OUTOFMEMORY` in 45-min run.
- **Phase 2: Device Removal Stabilization** (GPU): reason logging, DRED, pipeline log, reduce mesh budget, reduce workers, identify last shader/pipeline, skip or patch. Gate: zero removals in 45 min, or isolated to one hash.
- **Phase 3: Shader Refusal Reduction** (Shader): collect refusals, separate fatal, fix wave64, add skip/null fallbacks, rebuild cache. Gate: fatal refusals reduced, no regression.
- **Phase 4: UI / Present Stability** (Present): plane logging, confirm dimensions, 4-tap downsample, test `box4`, test UI resolution only if safe. Gate: readable UI, no crash.
- **Phase 5: Exposure / Lighting Polish** (Shader+GPU+QA): dump targets, verify G-buffer, verify lit HDR, ambient stand-in, GI skip, NaN scrub, compare frames. Gate: world frames not pure black/white.
- **Phase 6: Long-Run Validation** (QA): 45-min and 60-min runs, collect all counters. Gate: no crash, no OOM, no removal, gameplay telemetry, visual documented.

## 9. Commands and Validation

Build:

```powershell
cargo build --release -p victory --features victory-gpu/diagnostics --locked
cargo build --profile diag -p victory --features diagnostics,victory-gpu/diagnostics --locked
```

Tests: `cargo test --workspace`. Policy: `cargo xtask policy`.

Shader cache rebuild:

```powershell
$env:VICTORY_MESH_EMULATION = "1"
$env:VICTORY_LOG = "warn"
cargo run -p victory -- translate --cache --pipelines --jobs 4 <shaders.rpf> <game.exe> <XboxBvhBuilder.dll> <amd_fidelityfx_upscaler_xbox.dll>
```

Use `--jobs 2` if AMD driver faults occur.

Basic run:

```powershell
target\diag\victory.exe run <game.exe> --console series-s --execute
```

Log verification:

```powershell
$log = "stderr.log"
'shader does not translate : ' + (Select-String -LiteralPath $log -SimpleMatch 'shader does not translate').Count
'host pipeline refused     : ' + (Select-String -LiteralPath $log -SimpleMatch 'host pipeline refused').Count
'shader translated         : ' + (Select-String -LiteralPath $log -SimpleMatch 'shader translated').Count
'device removed            : ' + (Select-String -LiteralPath $log -SimpleMatch 'device removed').Count
'E_OUTOFMEMORY             : ' + (Select-String -LiteralPath $log -SimpleMatch 'E_OUTOFMEMORY').Count
```

## 10. Decision Tree for Failures

- **If `E_OUTOFMEMORY`:** lower snapshot pool to 32, card buffers to 512, texture max to 512, check reclaim logs; if no reclaim logs the eviction code is inactive — patch it.
- **If `device removed`:** enable DRED + pipeline log + GPU timing, reduce mesh budget to 256, workers to 2, identify last shader hash, skip only with evidence.
- **If world black but draw count high:** enable plane logging + dump targets + ambient/floor; if G-buffer populated but lit target dark → lighting/exposure; if G-buffer empty → geometry submission/mesh emulation/indirect draws.
- **If UI blurred:** enable plane logging + `VICTORY_UI_DOWNSAMPLE=box4`; verify compositor shader, alpha mode, swap chain; avoid resolution override if it crashes.
- **If `VICTORY_UI_RESOLUTION` crashes:** disable it, use downsample-only; if override required, patch saved `settings.xml` with backup, no live mode switch, add restore path.

## 11. Patch Inventory

| Patch ID | Area | Purpose | Required? |
|---|---|---|---|
| P-MEM-01 | Memory | Configurable snapshot pool | Yes |
| P-MEM-02 | Memory | Frame memory telemetry | Yes |
| P-MEM-03 | Memory | Verify root-view caps | Yes |
| P-MEM-04 | Memory | Verify idle reclaim | Yes |
| P-GPU-01 | GPU | Log device removed reason | Yes |
| P-GPU-02 | GPU | Last submit breadcrumb | Yes |
| P-GPU-03 | GPU | Pipeline worker cap | Yes |
| P-GPU-04 | GPU | Mesh draw budget enforcement | Yes |
| P-SHA-01 | Shader | Refusal classifier | Yes |
| P-SHA-02 | Shader | Wave64 re-emission verification | Yes |
| P-SHA-03 | Shader | Safe skip/null fallback | Yes |
| P-UI-01 | Present | Plane logger | Yes |
| P-UI-02 | Present | 4-tap box downsample | Yes |
| P-UI-03 | Present | Safe UI resolution path | Conditional |
| P-TON-01 | Lighting | NaN/Inf scrub | Conditional |
| P-TON-02 | Lighting | Ambient/GI stand-in validation | Conditional |

## 12. Copy-Paste Orchestrator Prompt

```text
You are the Orchestrator Agent for the victory-polaris stabilization project.

Your goal is to coordinate fixes for the kalinizer/victory-polaris fork without making unverified changes.

Rules:
1. Do not apply any code change without evidence.
2. Do not commit game data, captures, saves, paths, or copyrighted assets.
3. Every task must have: owner, evidence, file target, acceptance criteria, rollback.
4. Prefer stability over visual polish.
5. Never rebuild shader cache implicitly; if shader translation changes, require cache rebuild.
6. Long runs must be at least 45 minutes for stability validation.

Execution order:
Phase 0: Baseline
Phase 1: Memory stabilization
Phase 2: Device removal stabilization
Phase 3: Shader refusal reduction
Phase 4: UI/present stabilization
Phase 5: Exposure/lighting polish
Phase 6: Long-run validation

Before each phase, require QA report.
Before accepting any patch, require:
- cargo test --workspace result
- cargo xtask policy result
- relevant log counters
- rollback command

If a patch causes regression:
- revert immediately
- save logs
- create incident report
- do not continue dependent work

Create and maintain these files:
docs/agent-reports/task-board.md
docs/agent-reports/baseline.md
docs/agent-reports/repo-map.md
docs/agent-reports/memory-report.md
docs/agent-reports/device-removed-report.md
docs/agent-reports/refused-shaders.md
docs/agent-reports/ui-present-report.md
docs/agent-reports/exposure-report.md
docs/agent-reports/qa-report.md

Do not claim an issue fixed unless acceptance criteria are met.
```

## 13. Copy-Paste Subagent Prompts

### Repo Recon Agent

```text
You are the Repo Recon Agent. Map the victory-polaris codebase for later patches. Do not modify code.
Find and document:
1. Memory management paths (shadow pool, root-view windows, registered buffers, snapshot buffers).
2. GPU submission paths (ExecuteCommandLists, device removed handling, pipeline creation).
3. Shader translation paths (refusal messages, wave lane count, atomics, barycentrics).
4. Present/compositor paths (PresentX planes, UI plane, downsample, swap chain).
5. Environment variable parsing locations.
6. Telemetry and logging locations.
7. Cache invalidation paths.
Output: docs/agent-reports/repo-map.md with file path, function names, log strings, env vars, risks, patch locations.
```

### Memory Stability Agent

```text
You are the Memory Stability Agent. Eliminate E_OUTOFMEMORY and unstable memory growth.
Rules: no game data; do not raise memory defaults; every change configurable and reversible; add telemetry before and after.
Tasks: locate snapshot pool; make it configurable via VICTORY_SNAPSHOT_POOL_MIB default 64 MiB; add startup log "snapshot pool MiB=64"; add per-frame diagnostic counters; verify root-view caps and idle reclaim are enforced.
Acceptance: no E_OUTOFMEMORY in 45-min run; shadow under cap; loose windows bounded; reclaim logs under pressure; tests and policy pass.
Output: docs/agent-reports/memory-report.md
```

### GPU Device Removal Agent

```text
You are the GPU Device Removal Agent. Eliminate or isolate DXGI_ERROR_DEVICE_REMOVED.
Tasks: add/verify GetDeviceRemovedReason logging; add last-submit breadcrumb; enforce VICTORY_MESH_DRAW_BUDGET and VICTORY_MESH_POOL_MB; enforce VICTORY_PIPELINE_WORKERS; use VICTORY_D3D12_DRED; identify shader/pipeline hashes correlated with removal; add skip/null fallback only with evidence.
Acceptance: zero removals in 45-min run, or isolated to a single identified hash and safely skipped.
Output: docs/agent-reports/device-removed-report.md
```

### Shader Translation Agent

```text
You are the Shader Translation Agent. Reduce fatal shader refusals on Polaris/GCN4.
Rules: do not remove refusal logs; do not silently skip without classification; do not break cache keys.
Tasks: collect refusal reasons; table of hash/type/reason/fatality/workaround; verify wave32-to-wave64 re-emission; identify 64-bit atomic refusals; implement safe skip/null fallback; keep indirect args initialized; rebuild shader cache after translator change.
Acceptance: fatal refusals decrease; remaining classified; no black-screen regression; telemetry stable or better.
Output: docs/agent-reports/refused-shaders.md
```

### Present / UI Agent

```text
You are the Present/UI Agent. Make UI/HUD text readable and prevent present crashes.
Tasks: verify PresentX plane walk presents all planes; log plane index/count/dimensions/format; verify 4-tap box downsample; test VICTORY_UI_DOWNSAMPLE=box4; evaluate VICTORY_UI_RESOLUTION safely; if it triggers suspend/resume termination disable by default and use downsample-only path.
Acceptance: UI text readable; no suspend/resume crash; plane logs correct; no present regression.
Output: docs/agent-reports/ui-present-report.md
```

### Telemetry / QA Agent

```text
You are the QA Telemetry Agent. Prove or disprove fixes using logs and captures.
Tasks: parse logs; count translated/refused/pipeline-refused/device-removed/E_OUTOFMEMORY; extract memory counters; extract mesh draw counters; extract plane dimensions; compare captures to baseline; detect false progress (large PNGs may be splash plane); verify gameplay by draw counts and stage classification.
Output: docs/agent-reports/qa-report.md with baseline comparison, pass/fail per criterion, regressions, next action.
```

## 14. Definition of Done

- **Stability:** no E_OUTOFMEMORY in 45 min; no unexplained device removal in 45 min; any removal deterministic, logged, isolated; emulator reaches gameplay stage.
- **Memory:** snapshot pool configurable; memory telemetry exists; shadow budget enforced; reclaim/eviction observable.
- **Shaders:** refusals classified; fatal reduced or safely skipped; cache rebuilt after translator changes; no silent skips.
- **UI:** plane dimensions logged; downsample filter documented; text improved; no suspend/resume crash.
- **Visual:** world frames not pure black when gameplay active; exposure documented and mitigated; captures analyzed.
- **Repository:** tests match or improve baseline; policy passes; no game data; no local paths; all patches reversible.

## 15. Final Recommended Run Script

After patches are applied and validated:

```powershell
# Stable Polaris profile
$env:VICTORY_MESH_EMULATION = "1"
$env:VICTORY_MESH_BUFFER_MB = "16"
$env:VICTORY_MESH_POOL_MB = "64"
$env:VICTORY_MESH_DRAW_BUDGET = "512"

$env:VICTORY_CARD_BUFFERS_MIN_KB = "4"
$env:VICTORY_CARD_BUFFERS_MB = "768"
$env:VICTORY_SNAPSHOT_POOL_MIB = "64"

$env:VICTORY_ROOT_VIEW_MB = "1"
$env:VICTORY_ROOT_VIEW_WINDOWS = "256"
$env:VICTORY_ROOT_VIEW_SINK_MB = "64"
$env:VICTORY_ROOT_VIEW_REGISTERED_LOOSE = "1"

$env:VICTORY_IDLE_FRAMES = "2"
$env:VICTORY_BUFFER_COPY_RECLAIM = "1"
$env:VICTORY_BUFFER_COPY_IDLE_MS = "10000"

$env:VICTORY_TEXTURE_MAX = "1024"
$env:VICTORY_RENDER_SCALE = "0.75"

$env:VICTORY_AMBIENT = "0.6"
$env:VICTORY_AMBIENT_FLOOR = "0.1"
$env:VICTORY_GI_STANDIN_SKIP = "1"

$env:VICTORY_UI_DOWNSAMPLE = "box4"
$env:VICTORY_FALLBACK_HEAPS = "1"
$env:VICTORY_GUARDED_DESCRIPTORS = "1"

$env:VICTORY_PIPELINE_WORKERS = "2"

$env:VICTORY_LOG = "info"

target\diag\victory.exe run <game.exe> --console series-s --execute
```

If stability is achieved but memory tight: mesh budget 256, texture max 512, card buffers 512.
If device removal persists: add `VICTORY_D3D12_DRED=1`, `VICTORY_GPU_TIMING=1`, `VICTORY_PIPELINE_LOG=pipeline.log`.

## Short Version for Immediate Agent Handoff

```text
You are responsible for stabilizing kalinizer/victory-polaris.
Do not guess. Do not commit game data. Every fix must be evidence-based.
Work in this order:
1. Baseline build/tests/logs.
2. Memory stability: configurable snapshot pool, memory telemetry, root-view caps, verify reclaim.
3. Device removal: GetDeviceRemovedReason, last-submit breadcrumb, cap mesh draws, cap workers, identify fatal hashes.
4. Shader refusals: classify all, verify wave64 re-emission, safely skip/null fatal unsupported shaders.
5. UI: log PresentX planes, 4-tap box downsample, avoid unstable UI resolution override.
6. Exposure: dump targets, scrub NaNs, ambient/GI stand-ins.
7. Long-run validation: 45+ minutes.
Accept a fix only if tests match baseline, policy passes, counters improve, no regression, rollback exists.
Create reports under docs/agent-reports/.
```
