# Audit — external "MASTER PLAN" vs campaign plan v2 (repo HEAD `6e9b9d6`)

**Input:** the user-supplied MASTER PLAN (a generic Polaris/GCN4 stabilization campaign; it targets "RX 560 XT", while this machine is RX 580-class — same GCN4/wave64-only family, no material difference). It was written with no sight of the current tree, the working config, the observer harness, or the machine's A/B history.

**Compared against:** plan v2 (`victory-polaris-subagent-plan-v2.md`), grounded in the actual source at `6e9b9d6` and `MASTER-CONTEXT.md`.

**Verdict up front:** the master plan is a competent *generic* scaffold, and its discipline (evidence gates, patch inventory, decision trees) is worth keeping — but a large share of its patch inventory is **already implemented at HEAD**, several proposals are **refuted by local A/B evidence or hard constraints**, and its final stacked run script (§15) must **never** be adopted as a baseline. Plan v2 stays authoritative; only the amendments in §5 below are adopted, and they are already applied to v2 in place (§C.4, `diag-gaps` candidates, `refusal-triage` template, §E exclusions).

Evidence tags: `observed` (verified in source at `6e9b9d6` or in machine logs), `inference`, `unknown`.

---

## 1. Where the master plan is already satisfied — do not re-run

| Master plan item | Status at `6e9b9d6` | Anchor / evidence |
|---|---|---|
| Agent 1 (Repo Recon) whole role | **Already executed** — v2 §C is the repo map, done read-only | v2 §C.1–C.2 (`observed`) |
| Patch P-MEM-01 configurable snapshot pool | **Done** | `VICTORY_SNAPSHOT_POOL_MIB=64` in the working config; key honored (`observed`) |
| Patch P-MEM-02 memory telemetry | **Done, better** — in-process observer JSONL (per-second stage/fps/draws/removals, anomaly lines with root/null views) plus the `loose windows: n/m (x MiB, shadow total y MiB)` line | `observe.rs:1-232`; `shadow.rs:1655` (`observed`) |
| Patch P-MEM-03 root-view caps | **Done** | `shadow.rs:295-319` — default 256, ceiling 768, `unlimited` refused with warning (`observed`) |
| Patch P-GPU-03 pipeline worker cap | **Done** | `VICTORY_PIPELINE_WORKERS` (commit `b3ab2b6`); working config uses 2 (`observed`) |
| Patch P-GPU-04 mesh draw budget | **Done**; re-validation is matrix cell S2 | v2 §E (`observed`) |
| Patch P-GPU-05 / G5 "skip fatal shader hashes" | **Done, better** — `VICTORY_GCN_SKIP=<BLAKE3 hashes>` with refusal reason line; the master plan's `VICTORY_SKIP_PIPELINES` name does not need to exist | `emit/mod.rs:262-272`; `shader_cache.rs:97-101` (`observed`) |
| Patch P-SHA-01 refusal classifier (machine side) | **Done** — `VICTORY_SHADER_DIAG=1` buckets refusals by lane-mask / barycentric / other | `pipeline/host.rs:585-624` (`observed`) |
| Patch P-UI-01 plane logger | **Done** — two-plane compose verified; `[ui]`/`[display]` echo lines prove per-run application | `host.rs:4251`, `host.rs:3346-3347`, `dxgi.rs:233-272` (`observed`) |
| Patch P-UI-02 4-tap box downsample | **Done and already default-on** — `VICTORY_UI_DOWNSAMPLE=box4` is in the working config; the master plan proposes building what this machine already runs | `host.rs:3336-3350`; WORKING-CONFIG.txt (`observed`) |
| Patch P-TON-02 ambient / GI stand-ins | **Done** — `VICTORY_AMBIENT` share vs `constant:` modes, `AMBIENT_FLOOR`, `AMBIENT_AIR`, `VICTORY_GI_STANDIN_SKIP` all exist; re-validation is matrix cells L3/L4/L5 | `ambient.rs:122,147-155`; `draw.rs:1713-1718` (`observed`) |
| Agent 6 (Telemetry/QA) log-parse pipeline | **Superseded** — the observer's stage classification removes the cutscene false-positive problem the master plan's QA agent handles by log heuristics | `observe.rs` stage field (`observed`) |
| §2.5 "never test only 1 minute" | Already the campaign rule: 45–60 min cycles, one variable per cycle | v2 §B.6, §F |
| §5.3 test baseline, §5.4 asset policy | Already the Wave 2 gate — with a *stricter* baseline: exactly 3 named failures, 251 passed / 3 ignored | v2 §B.8, Wave 2 step 4–5 (`observed`) |
| §10 decision trees | Consistent with v2's CP-0 card and dump-target diagnostic discipline; adopted only as a fallback checklist (see §5) | v2 §F.5, CP-0 |

---

## 2. Where it conflicts with constraints or local evidence — reject

1. **§2.3 / §14 "a captured frame proves visual improvement"** — refuted on this machine (`observed`): the full-color PNG captures are the composited 2D plane, not the 3D world; they are a sanity signal only (black ≈ 6,121 bytes vs 1.4–2.5 MB). Visual success is proven only by the human watching the live window (v2 §B.10, §F.5, §H). The master plan's capture-based acceptance is necessary-but-never-sufficient.
2. **§5.1 `git checkout main`** — the campaign branch is `polaris`; merges to `main` go through a PR (PR #9 pattern) (v2 §B.1). A baseline tag is harmless but not part of the campaign.
3. **§6.2 Profile B adopted wholesale** — it is a multi-variable bundle that churns the tuned memory preset (`CARD_BUFFERS_MB=768` vs working 4096; `TEXTURE_MAX=1024` vs working 512) and violates the one-switch-per-cycle rule (v2 §B.6). Its only harvestable content is the unverified `BUFFER_COPY_*`/`MESH_POOL_MB` keys (§4 below). Note: raising `TEXTURE_MAX` toward a texture-budget-gate pattern is also on the research blocklist (MASTER-CONTEXT §8).
4. **§6.3 Profile C key names are partly wrong** — `VICTORY_LOG_PLANES` is not among the audited capture keys and is likely a silent no-op; the real keys are `VICTORY_DUMP_TARGETS`, `VICTORY_LOG_WRITERS`, `VICTORY_DUMP_INTERFACE_ONLY`, `VICTORY_DUMP_WRITERS`, `VICTORY_CAPTURE_WORLD` (`capture.rs:101-136,310-367`, `observed`). Its remaining entries map to matrix cells D1 (`DEBUG_NULL_VIEWS`) and L1 (`SCREEN_PIPELINES`).
5. **§15 "stable run script" adopted as a config** — rejected as a bundle (`inference`, high confidence): ~10 simultaneous deltas from the working config; a key schedule denser than the proven Y/Enter scheme (prohibited by the standing constraints); unaudited keys (`VICTORY_RENDER_SCALE`, `VICTORY_FALLBACK_HEAPS`); and — the trap — `VICTORY_GUARDED_DESCRIPTORS` is **cache-keyed** (`shader_cache.rs:116`): flipping it invalidates the entire 25,985-container warm cache and costs hours of re-warm. It may serve only as a post-R9 *candidate* config, assembled one validated switch at a time.
6. **§7 Patch U3 Option A (patch the title's settings.xml)** — closed on this machine (`observed`): the saved resolution is already 1920×1080, and re-applying `VICTORY_UI_RESOLUTION` triggers the suspend/resume that ends the title; v2 §E lists it as an excluded value.
7. **A second skip mechanism (`VICTORY_SKIP_PIPELINES`)** — do not add; the host already skips by BLAKE3 hash via `VICTORY_GCN_SKIP` with a distinct refusal reason line (`observed`). Two parallel skip paths would corrupt refusal accounting.
8. **§8 execution order (Phase 1 memory → Phase 2 device removal as gates)** — backwards for the current state (`observed`): memory is stable (18 cycles no OOM; working config held a 45-minute zero-removal run with 997 gameplay samples, verdict `WORKABLE`), while faults A (exposure) and B (menu text) are open. Re-running the memory/device gates first would burn 60-minute cycles re-validating a solved area. v2's W0 baseline cell already reproduces the stability gate cheaply.
9. **§5.2 plain-release build line** — builds only `victory-gpu/diagnostics`; harmless here (only `target\diag\victory.exe` is ever run), but the operative trap is the opposite one, already encoded in v2 §B.2: `--profile diag` alone compiles the `diagnostics` switches **out**, and every switch must be ASCII-string-verified inside the built exe (the §5.5 lesson).

---

## 3. Patch inventory reconciliation (master plan §11 → campaign)

| Master plan patch | Verdict | Where it lives now |
|---|---|---|
| P-MEM-01 snapshot pool configurable | Done | working config (`SNAPSHOT_POOL_MIB=64`) |
| P-MEM-02 frame memory telemetry | Done | observer JSONL + `loose windows:` line; residual gap (working-set / GPU-mem fields) → `diag-gaps` candidate |
| P-MEM-03 root-view caps | Done | `shadow.rs:295-319` |
| P-MEM-04 idle reclaim | **Partial / verify** | `VICTORY_IDLE_FRAMES` exists (working config = 2); `VICTORY_BUFFER_COPY_RECLAIM`, `VICTORY_BUFFER_COPY_IDLE_MS`, `VICTORY_IDLE_RECLAIM` were never audited → §4 sweep |
| P-GPU-01 log GetDeviceRemovedReason | **Unknown → adopted** | `diag-gaps` candidate (diagnostics-only, default-off); today's `0x887A0006` signatures carry no DRED breadcrumbs |
| P-GPU-02 last-submit breadcrumb | **Unknown → adopted** | `diag-gaps` candidate as additive JSONL fields; would settle or refute the "6 of 12 after exactly 25 lists" pattern |
| P-GPU-03 worker cap | Done | `b3ab2b6` |
| P-GPU-04 mesh draw budget | Done | matrix cell S2 |
| P-SHA-01 refusal classifier | Done (machine side) | `VICTORY_SHADER_DIAG` buckets; analysis is the `refusal-triage` role; the master plan's 6-class taxonomy is adopted as its report template |
| P-SHA-02 wave32→wave64 re-emission | **Unknown, proposal-only** | 3 translator fixes landed (`f31f025`) and `v_permlane16` whole-wave modeling was added-then-reverted; the lane-mask bucket is still populated. Verify the re-emission path read-only via `pipeline.rs:706` reason text before any proposal |
| P-SHA-03 64-bit atomics lowering | Proposal-only | `image_atomics_of_64_bits` is a known baseline failure; any fix is translator work → full cache re-warm, orchestrator-approved window only |
| P-SHA-04 barycentrics fallback | Proposal-only | barycentric bucket exists |
| P-SHA-05 null-output fallback | Partially covered | null raw view binding exists (sink-pool path); pass-level skip exists (`GI_STANDIN_SKIP`); new work is proposal-only |
| P-UI-01 plane logger | Done | compositor anchors + echo lines |
| P-UI-02 box4 downsample | Done, default-on | working config |
| P-UI-03 safe UI resolution path | Closed | save res already 1080p; `UI_RESOLUTION` excluded (suspend/resume) |
| P-TON-01 NaN/Inf scrub | **Unknown, deferred** | only meaningful after `refusal-triage` says the tonemap/exposure program is refused; a host-side scrub touches pipeline behavior — needs a cost/gate proposal first |
| P-TON-02 ambient/GI stand-ins | Done | matrix cells L3/L4/L5 |

Profiles: A — not a baseline (its ambient share-estimate is matrix cell L3); B — rejected wholesale (§2.3), keys harvested via §4 sweep; C — adopted with key substitution (D1/L1 cells + real dump keys); D — adopted conditionally (`D3D12_DEBUG` is already in the harness; `GPU_TIMING` in dedicated cycles; `PIPELINE_LOG` for crash archaeology; `D3D12_DRED`/`D3D12_GBV` unaudited → §4 sweep; GBV only for short isolated runs).

---

## 4. Unaudited-key sweep (new read-only task, one rg pass, before any of these keys is used)

The master plan references switches that v2's §C audit never examined. Record, per key: exists? / parsed where (file:line) / semantics + default / known-bad. A key that does not exist is a **silent no-op** and must be recorded as such in the ledger — never reported as a tested cell.

`VICTORY_BUFFER_COPY_RECLAIM` · `VICTORY_BUFFER_COPY_IDLE_MS` · `VICTORY_IDLE_RECLAIM` · `VICTORY_RENDER_SCALE` · `VICTORY_MESH_POOL_MB` · `VICTORY_LOG_PLANES` · `VICTORY_D3D12_DRED` · `VICTORY_D3D12_GBV` · `VICTORY_SKIP_PIPELINES` (do not add a second skip mechanism — `GCN_SKIP` exists) · `VICTORY_FALLBACK_HEAPS` · `VICTORY_GUARDED_DESCRIPTORS` (**cache-keyed**, `shader_cache.rs:116` — needs an orchestrator-approved re-warm window).

This sweep is now part of v2 as §C.4 and folds into the Wave 0 pass.

---

## 5. Adopted amendments (applied to plan v2 in place)

1. **§C.4 (new)** — the unaudited-key sweep table above, as a standing read-only verification step.
2. **`diag-gaps` role** — candidate list extended with, each diagnostics-only and default-off: `GetDeviceRemovedReason` value into the observer's device-removal record; last-submit breadcrumb (list id, frame, draw/dispatch counts) as additive JSONL fields; working-set / GPU-memory estimate fields if the observer lacks them. (Existing candidates kept: sink-pool-spent counter; `amdxc64` in-flight container hash → `GCN_SKIP`.)
3. **`refusal-triage` role** — output template fixed to the master plan's 6-class taxonomy: translatable-with-lowering / reduced-precision / skip / null-output / ambient-stand-in / upstream-port, each with cache-key impact.
4. **§E excluded values** — external stacked config bundles (specifically the master plan §15 script) are never a cycle baseline; harvest only as post-R9 candidates one validated switch at a time.
5. **Cross-link note** in the v2 header pointing to this audit.

---

## 6. Net effect on the campaign

- **Unchanged:** waves, A/B matrix and its order, harness (`loop-config-fixes.txt` / `observe-fixes/` / 45–60 min cycles), stop/revert conditions, DoD (human live-window confirmation closes it), cache re-warm rule, branch/PR policy.
- **Added:** one read-only sweep task (§C.4, rides with Wave 0); three named `diag-gaps` candidates (dispatched only if Fault C persists past the matrix or observer fields are missing); one report template for `refusal-triage`; one exclusion clarifying how external config bundles may be used.
- **Deleted work:** none — nothing the master plan adds justifies re-opening waves that v2 already closed or downgraded to proposal-only.
