# MASTER CONTEXT — victory-polaris (for agents and future sessions)

This is the shared briefing for anyone continuing this work. It records what was
actually measured, what was tried, what was ruled out, and why. Read this before
changing code or launching the game. Keep it source-only: no captures, logs,
saves, absolute user paths, or game data belong in this repository (the
`cargo xtask policy` gate enforces this).

---

## 1. Goal and hardware

Get GTA VI (Xbox Series build) rendering stably and cleanly on:

- **GPU:** AMD Radeon RX 560 XT / Polaris 10, GCN 4, device `0x67DF`, **8 GB VRAM**
- **CPU:** Intel i3-12100F, Windows 10.0.26200
- **RAM:** 16 GB. C: has been near-full (0.7 GB free at one point); E: has ~80 GB.
- **Feature level:** D3D12 **FL 12_0** only. No SM 6.6, no hardware mesh shaders,
  no hardware ray tracing, **64-lane wave minimum** (`WaveLaneCountMin = 64`).
- **Profile:** Series S (`--console series-s`).
- Target repo: `https://github.com/kalinizer/victory-polaris.git`, branch
  `polaris`, derived from upstream `yoraudev/VIctory` `gpu/mesh-emulation@d62ba28`.

**Success is NOT a PNG.** Full-color captures were proven to be the composited
2D splash/UI plane, not the 3D world. Only the user watching the live window
confirms the world. As of the last user report the world is still largely black.

---

## 2. Standing rules (never violate)

1. Never modify game files in the game dump directory (`VICTORY_GAME_DIR`).
2. Never change the Windows paging file. It is 8192 MB initial, was observed
   grown under load; user rule is leave it alone.
3. `victory-polaris` stays source-only/public. No captures, logs, saves, local
   paths, or absolute user paths committed. `cargo xtask policy` must pass.
4. All new behavior default-off behind switches whose defaults reproduce
   baseline commit `6c6952e` exactly.
5. Diagnostics builds only: `cargo build --profile diag -p victory --features
   diagnostics` → `target\diag\victory.exe`. Release builds ignore diagnostics
   env keys. **Important:** `cargo build --profile diag` alone does NOT enable
   the `diagnostics` feature (see Cargo.toml:62-65) — this mistake invalidated
   the first validation run.
6. Use subagents for repo audits and parallel research; user prefers
   role-based subagent orchestration.
7. Run scratch/temp on the **data drive**, never the nearly-full system drive.
   REA/Ghidra analysis fails on the system drive with `java.io.IOException:
   There is not enough space on the disk`. Working recipe: set `TEMP`/`TMP` to
   a scratch dir on the data drive (e.g. `<tools-root>/rea-temp`) and
   `REA_GHIDRA_STARTUP_TIMEOUT_MS=900000` before `npx -y rea-agents@6.3.0`.

---

## 3. Current source state (as of this document)

- HEAD `803bb5e` on `polaris`, pushed: `origin/polaris` = `803bb5e`.
  `origin/main` is the older `dfbd905` (upstream tracking still points there).
- Five commits ahead of `dfbd905`:

| Commit | Change |
|---|---|
| `1742652` | `VICTORY_GCN_SKIP=<hashes>` — opt-in AMD GCN compiler-crash denylist, diagnostics only |
| `2f5a4d4` | `VICTORY_PLACED_UAV=1` — opt-in mirror of placed-texture UAV views |
| `6bfa716` | `VICTORY_PLACED_NORMAL=1` — opt-in canonical placed view words |
| `41c2a26` | `VICTORY_DEBUG_NULL_VIEWS=1` — diagnostics-only checkerboards for missing texture slots |
| `803bb5e` | README documentation of the four switches |

- Working verified baseline config: `WORKING-CONFIG.txt` in the tools root
  (byte-identical to `loop-config.txt`). Key values: `VICTORY_CARD_BUFFERS_MB=4096`,
  `VICTORY_TEXTURE_MB=1536`, `VICTORY_TEXTURE_MAX=512`,
  `VICTORY_ROOT_VIEW_WINDOWS=256`, `VICTORY_ROOT_VIEW_MB=1`,
  `VICTORY_ROOT_VIEW_SINK_MB=64`, `VICTORY_MESH_BUFFER_MB=16`,
  `VICTORY_SNAPSHOT_POOL_MIB=64`, `VICTORY_AMBIENT=constant:0.8`,
  `VICTORY_AMBIENT_AIR=1.5`, `VICTORY_PIPELINE_WORKERS=2`,
  `VICTORY_DISPLAY_MODE=1920x1080`, `VICTORY_UI_DOWNSAMPLE=box4`.
- Switch count: ~130 `VICTORY_*` identifiers; 189 tracked files, 627 commits.

---

## 4. What is proven working on this hardware

- Mesh emulation (`VICTORY_MESH_EMULATION=1`) is required for FL 12_0.
- Wave32→wave64 re-emission (`bd5cd0f`) fixed PSO refusals: 336/942 refused →
  a handful; the 3D world began rendering. Patching PSV0 bytes does not work.
- Float material-depth fix is correct: console formats 118/119/120 hosted as
  D32_FLOAT 20/21/22; converter
  `asuint((float)u * asfloat(0x37800080))`, inverse
  `saturate(asfloat(bits)) * 65535.0 + 0.5`. Restored a non-black lit target.
- Multi-plane PresentX compositor fixed the UI/splash plane; not the 3D world.
- `VICTORY_PIPELINE_WORKERS=2` avoids AMD DXC faults during parallel creation.
- Exact-size page-table allocations (`9dd381b`) removed a scene-load OOM class.
- 45-minute run with zero device removals and 997 gameplay samples was achieved
  with the working config and the in-process observer/autoplay
  (`VICTORY_OBSERVE=1`, `VICTORY_AUTOPLAY=1`).

---

## 5. Real measured data (from this machine's logs)

### 5.1 Observer run A — the on-disk JSONL (24m45s, 1 crash)

File `observe/victory-observe.jsonl` in the tools root (1,287 samples, t=14..1480):

| Stage | Samples | FPS avg | Draws avg | Removals |
|---|---|---|---|---|
| 0 boot | 1 | 1.2 | 0 | 0 |
| 1 UI/splash | 952 | 31.1 | 4.4 | 0 |
| 2 3D world | 334 | 1.5 | 2,249 (max 4,699) | 0 in JSONL |

Crash at t=1480 (`run.log:88969-88981`) after a submission of **6 lists**,
`0x887A0006`, no DRED breadcrumbs (`0x887A0004`). The observer samples once per
second, so the crash landed between samples.

### 5.2 Observer run B — 45 min, 0 crash

Survives only as one line in `observe/history.txt:1`:
`v1-baseline gp=997 crash=0 anom=823 last=2698,2,0.9,4381,0 verdict=WORKABLE timedOut=True`.
Config byte-identical to run A — **the crash is nondeterministic**, not a config delta.

### 5.3 Crash signatures (`victory-polaris-data/7952987A/crashes.log`, 186 lines)

- `0x887A0006` device removals: **11**. List counts: 2,6,9,11,21,25×6,27 —
  **6 of 12 after exactly 25 lists**.
- `0x80004005` "a host command list did not close": 7.
- `0x8007000E` OOM at "host state prelude did not record" (3) and close (1).
- `amdxc64.dll+0x9f529c` AMD DXC compiler crash: 1 event, 28 stack frames.
- One D3D12 debug-layer id-527 barrier mismatch: before=UAV but resource
  actually VERTEX_AND_CONSTANT_BUFFER (assumed at first use).
- 4 `0xc0000005` title-DLL access violations; 8 FSR4 deserialize failures
  (`0x80004001`, older run).

### 5.4 Root-view pressure (the dominant anomaly, NOT proven to be the crash cause)

- 647,304 null views across 85 diagnostic windows, **100% `cause_window_refused`**;
  zero from budget/byte-short/unmapped. Windows pinned at 256/256 every window.
- Shadow grew 181.1 MiB → 1058.3 MiB; 6,461 "root-view sink pool spent: binding
  a null raw view" warnings; 27,314 null placed texture slots.
- **Critical correction:** the 0-crash run had *higher* anomaly density than the
  crashing run (823 anomalies / 0.481 per gameplay-second vs 202 / 0.411).
  Null-view anomalies are therefore **not sufficient** to cause device removal.
  They are a real visual/quality problem but not a proven crash cure.
- This machine was already A/B tested (`analysis/research/rootview-research.md`):
  256 windows → ~11,000 nulls; 512 → ~300 but device failure at ~553 MiB;
  cell-cover at 256 → ~5,900 nulls, no extra memory.

### 5.5 Failed validation run (the four new fixes)

First run used an exe built **without** `--features diagnostics`, so
`VICTORY_DEBUG_NULL_VIEWS` and `VICTORY_GCN_SKIP` were compiled out; it also
included the unvalidated `VICTORY_ROOT_VIEW_CELL_COVER=1`. Result: Rust heap
OOM at `memory.rs:318` (`Shared::rewrite`, 1 MiB alloc), 846 null raw binds,
no observer report. User's live screenshot showed a black world with **no
magenta/cyan checkerboards** — but since the diagnostic was compiled out, that
proves nothing. Second run was cancelled by the user before completion.
**Conclusion: none of the four new fixes is validated. Do not claim they work.**

---

## 6. Fixes implemented in this session (all opt-in, all unvalidated)

| Switch | File / commit | Purpose | Status |
|---|---|---|---|
| `VICTORY_GCN_SKIP=<hash>,...` | `victory-shader/src/emit/mod.rs`, `victory-gpu/src/shader_cache.rs`, `1742652` | Refuse known AMD-DXC-crash container hashes before driver | Unset = no effect. No hash from user's logs yet |
| `VICTORY_PLACED_UAV=1` | `descriptor/host.rs`, `2f5a4d4` | Mirror unordered views of placed textures | Unvalidated |
| `VICTORY_PLACED_NORMAL=1` | `descriptor.rs`, `6bfa716` | Zero ABI padding/union words before view-shape recording | Unvalidated |
| `VICTORY_DEBUG_NULL_VIEWS=1` | `descriptor/host/debug_null.rs`, `41c2a26` | Magenta/cyan checkerboards on missing 2D texture slots (diagnostics only) | Unvalidated (first build omitted feature) |

Build/test/policy status: diag build passes; `cargo xtask policy` passes (189
files); **three tests fail on clean HEAD `dfbd905` before any changes**
(`a_texture_written_in_one_format_reads_in_another_through_a_placed_view`,
`fspx_programs_run_with_the_hardwares_dot_products`, `image_atomics_of_64_bits`)
— confirmed by stash/re-run, not caused by these commits.

---

## 7. Repos audited (74 total, none left out)

- 61 local git repos + 1 non-git source dir in the tools root and its
  `fork-analysis` subdirectory.
- 41 new GitHub repos cloned from the i95 catalog; 40 more URLs from
  `i95-GTA6-PC-Launcher/catalog.txt` cloned and audited (all 40 succeeded).
- Plus VI-Legacy and Nova (latest additions).
- Batch audits by subagent: batches 1-6, new-GitHub batches A/B, DXR audit,
  tools/upstream audit, 40-i95-catalog audit, VI-Legacy+Nova audit.
- **WAMD/XMEM are not among any local repo** — no directory or inventory entry.
  Their switches (`VICTORY_MEMORY_WATERFALL`, `FAULT_BUDGET`, `SLOT_COPY_LATE`,
  `BVH_BARRIER`, `RT_NAN_KEEP`) appear in **0 of 74 repos** and are RT/BVH-only.
  `VICTORY_SHOW_AFTER` appears in many repos but in polaris only as a README
  "deliberately NOT ported" line; `VICTORY_BVH_SIZES_WAIT` in 31 repos, RT-only.

### Key sources and what they gave us

- **VI-Legacy** (`716a8c9`) — built for essentially this exact hardware (RX 580
  8 GB / 16 GB / Polaris / SM6.5 / wave64). Source of the four new fixes; also
  `VICTORY_LAZY_PRELUDE`, `VICTORY_EXACT_UAV_WRITES`, `VICTORY_ROOT_UAV_MB`,
  `VICTORY_PLACED_NORMAL`, `VICTORY_OOM_ABORT`, `VICTORY_RAM_GATE=local`
  (measured 131,989 refusals → 0), `VICTORY_HEAP_GUARD`, typed nulls +
  `flush_deferred_nulls`. Their measured envelope on RX 580: 25,005 cached
  shaders, 2.66-3.21 FPS median, 0 GPU TDRs.
- **LoverCatys/ruff-lab** (`e234e60`, RX 6600 XT 8 GB / 16 GB) — WDDM L0 shared
  memory OOM fix: shared 994 MB → 6,561 MB → `0x8007000E` after ~23 min.
  The overlap half is already mitigated in target (1 MiB cells, bounded windows,
  per-key tickets at `shadow.rs:1282,1306,1312`). The E_OUTOFMEMORY retry is
  **wrong for our OOM** — retries list creation, but our failures are at
  `Close()/Reset()` of existing lists (`host.rs:2285,2499-2533`); faithful port
  needs ~15 structures the target lacks.
- **crbns/victory-tapin** (`5244fd49`, RTX 3070 8 GB) — `VICTORY_XMEM_USED=title`,
  texture-pressure set (474/s → 84/s slot changes), pool compaction,
  `VICTORY_TEXTURE_SAFE_SHOW`, startup device-loss fix.
- **victory-7900xtx** (`12ce337`, `6829e02`, `3d92ed3`) — aliased-source re-copy,
  `VICTORY_EARLY_DEPTH`/`NAN_GUARD`, `VICTORY_ROOT_REACH_MS`. `4b18505` size-handle
  fix miscompiles hair on RX 7600 — opt-in only.
- **victory-rx580** (`2016565`, `18a5331`, `2648389`, `9570cc1`) — mesh batching/
  setup, view alias, wait-for-memory. Measured 557 vs 681 ms, 655 vs 672 ms.
- **Nova** (`5bc9437`) — dead end: incomplete, NVIDIA-only, doesn't render a
  correct image, ~200,000 null depth views, 2,300 dropped ExecuteIndirect/frame.
- **DXR audit** — no fork's DXR work applies. The title uses compute-shader BVH
  traversal, not a ray API. Both real host-DXR paths (`VICTORY_DXR_NATIVE`,
  `VICTORY_RAY_GUIDE`) are WIP, off by default, and FL 12_0 excludes them.

---

## 8. Explicitly rejected / do not port (with reasons)

- WAMD's five switches + XMEM `VICTORY_BVH_SIZES_WAIT` — RT-only, no RT hardware,
  0/74 repos contain them.
- OOM-retry port — wrong failure site; would need ~15 missing structures.
- Raising `VICTORY_ROOT_VIEW_WINDOWS` to 512 — prior A/B: device failure at 553 MiB.
- `VICTORY_SHOW_AFTER` — large `PendingListFlip` subsystem, README do-not-port,
  quality trade (grey frames), "likely fixed, not proven".
- VI skip lists / `VICTORY_LATE_WAIT` — froze at 3.5 min with device removal.
- `VICTORY_BARRIER_TEST` — diagnostics only; both trees have identical
  `legal_state`. PR334 canonical buffer-state tracking **is already in target**
  (`indirect.rs:239,247`) — the id-527 barrier mismatch in `crashes.log` is from
  an older build.
- `VICTORY_TEXTURE_VIEW_SWEEP` — docs only, no code.
- Wave32-host / paired-wave64 / RDNA1 / hardware-mesh / DLSS / Proton / Apple /
  DXR fixes — wrong hardware or lineage.
- `VICTORY_HOIST_CLAMPS` — no-op in this branch.
- Texture budget gate — deliberately removed (`dbe60ff`): it refused a texture
  the world needed.

---

## 9. Validation procedure (do this correctly)

1. Build: `cargo build --profile diag -p victory --features diagnostics`.
   Verify with ASCII string search in `target\diag\victory.exe` that each new
   switch name is present.
2. Use a **separate** config and output dir; never touch `WORKING-CONFIG.txt`,
   `loop-config.txt`, or `observe/`. Example: `loop-config-fixes.txt` +
   `observe-fixes/`, harness `run-observe-fixes.ps1`, wrapper
   `launch-validation.ps1` (45-min cap).
3. Harness sets `VICTORY_MESH_EMULATION=1`, `VICTORY_OBSERVE=1`,
   `VICTORY_AUTOPLAY=1`, `VICTORY_OBSERVE_DIR`, `VICTORY_D3D12_DEBUG=1` for
   device-removal command naming.
4. Grade: stage reached, gameplay samples, device removals, anomaly lines,
   stand-in counts, null-view causes, and — most importantly — the **user's
   live-window observation**. Add one switch at a time; don't batch unvalidated
   switches.
5. After changes: `cargo test --workspace --profile diag` (expect the 3 known
   pre-existing failures), `cargo xtask policy`, commit with no paths/captures,
   push to `origin/polaris`, then validate live.

---

## 10. Honest current assessment

- The four new fixes are **unvalidated**; the first validation attempt was
  broken (feature flag missing) and the second was cancelled. Do not present
  them as working.
- The world is still largely black in the user's live view. The black is not
  yet attributed to a proven cause. The null-view crash theory was weakened by
  the anomaly-density comparison (§5.4).
- Strongest remaining hypotheses, in order: (1) lighting/material path — the
  light image not reaching Resolve/PS; (2) root-view sink exhaustion and the
  25-list submission pattern; (3) WDDM L0 shared-memory pressure causing OOM;
  (4) AMD DXC compiler crash. None is proven.
- The `VICTORY_DEBUG_NULL_VIEWS` checkerboard is the cheapest way to settle
  "is black a missing texture?" — once validated with the correct build.

---

## 11. Orchestration notes for future agents

- Use subagents for each independent repo batch; give them exact target paths,
  the real-data list from §5, and demand exact hashes/file:line/symbols.
- When a subagent reports a fix, verify absence/presence with
  `git -C <target> grep -l -F <symbol> HEAD` before believing it.
- Treat fork READMEs as claims, not evidence. Only local logs and measured A/B
  count as evidence on this machine.
- Keep every conclusion tagged: observed fact / inference / unknown. Preserve
  Evidence IDs from REA when used.
- When the user says a fix doesn't work, believe the live window over the code.
