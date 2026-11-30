# Symptom Map — victory-polaris (Wave 0, role `symptom-map`)

**Role:** Own the symptom→switch→observation mapping and the human checkpoint cards, updated for the new diagnostic (checkerboard, `VICTORY_DEBUG_NULL_VIEWS`) and the exposure framing (Fault A). Read-only; no source changes, no game launch, no commits.

**Sources:** `MASTER-CONTEXT.md` §5, §10; `victory-polaris-subagent-plan-v2.md` §C.2, §D, §E, §F, §H, §I, §J; `README.md` (status + debugging-switch table). All file:line anchors are those verified at HEAD `6e9b9d6` per plan §C.2.

**Tagging convention (per MASTER-CONTEXT §11):** every conclusion is tagged `[observed]` (measured on this machine / in source), `[inference]` (reasoned, not yet measured), or `[unknown]` (no evidence either way). Nothing below is validated as a fix; the four new fixes remain unvalidated.

---

## 0. Shared grading primitives (use in every cell)

### 0.1 Observer JSONL schema (machine-side authority)

File: `victory-observe.jsonl` under `VICTORY_OBSERVE_DIR` (default cwd). Header line (observed, `observe.rs:89-91`):

```
# t_sec stage fps draws removed
```

Per-second rows (`observe.rs:149-159`):

```
{t},{stage 0-3},{fps:.1},{draws:.0},{removed 0|1}
```

Anomaly comment lines (`observe.rs:162-171`), only when thresholds exceeded (`dropped>50 || root_views>1000 || null_views>5000`):

```
# anomaly t={t} dropped={dropped:.0} root_views={root_views:.0} null_views={null_views}
```

Device-removal line (`observe.rs:179-185`):

```
# device-removed t={t}
```

Stage encoding (`observe.rs:20-27`, `looks_like_*` at `:116-122`):

| Code | Name | Classification rule |
|---|---|---|
| 0 | Unknown | neither splash nor gameplay criteria met; holds previous |
| 1 | Splash | fps ≥ 12.0 && draws < 100.0 (~30 fps, ~4 draws) |
| 2 | Gameplay | draws ≥ 500.0 && fps < 12.0 (~1-2 fps, 1000-4500 draws) |
| 3 | Ended | device removed or title shut down |

`[observed]` Splash and gameplay are cleanly separable on this title; stage classification removes the cutscene false-positive problem. Trust `stage`, not timestamps (see §4).

### 0.2 Counter / echo lines to grep per cycle (from plan §C.2)

| Line (verbatim-ish) | Source anchor | Meaning |
|---|---|---|
| `loose windows: {n}/{m} ({x} MiB, shadow total {y} MiB)` | `shadow.rs:1655` | root-view window pressure; must stay ≤256/256 |
| `root-view sink pool spent: binding a null raw view` | `draw.rs:458` | sink exhaustion → null raw view bound |
| `[ui] downsample={d} taps={t}` | `host.rs:3346` | proves UI downsample applied |
| `[ui] alpha_mode={m}` | `host.rs:3347` | proves alpha mode applied |
| `[display] mode=WxH (VICTORY_DISPLAY_MODE)` | `dxgi.rs:272` | proves display mode applied |
| `VICTORY_GI_STANDIN_SKIP` `once!` line | `draw.rs:1713-1718,3314-3350` | proves GI stand-in skip active |
| `VICTORY_DEBUG_NULL_VIEWS: missing texture slots read a checkerboard: ...` | `debug_null.rs:123-125` | proves checkerboard diagnostic compiled in & on |
| `missing slot made a stand-in` (colour, slots_made_so_far) | `debug_null.rs:161` | per-reason stand-in counter (magenta/cyan) |
| `shader does not translate` (reason at `:706`) | `pipeline.rs:144,706` | refused program, reason class |
| `host pipeline refused (compute)` / `(graphics)` | `pipeline/host.rs:960,1087` | host-side refusal |
| `a program the host's GCN compiler crashes on (VICTORY_GCN_SKIP)` | `emit/mod.rs:262-272`; `shader_cache.rs:97-101` | GCN-skip refusal reason |
| `VICTORY_SHADER_DIAG=1` probe verdict + refusal counts by lane-mask/barycentric/other | `pipeline/host.rs:585-624,605-618` | refusal classification |
| `registered-buffer copies reclaimed` (if reclaim active) | README | reclamation activity |
| `xmem watch filter: … ranges skipped …` | README | XMem filter activity |

### 0.3 Memory / stability envelope (from MASTER-CONTEXT §5, README)

- Working set ~7-9.5 GB; device removal recurs intermittently under root-view pressure `[observed]`.
- Removal signatures: `0x887A0006` (11 events, 6 of 12 after exactly 25 lists) `[observed]`; `0x80004005` "host command list did not close" (7) `[observed]`; `0x8007000E` OOM at `memory.rs:318` / close (4) `[observed]`; `amdxc64.dll+0x9f529c` DXC crash (1) `[observed]`.
- Crash rate, not single runs, is the metric: run B (45 min, 0 crash) had higher anomaly density than run A (crash) `[observed]` (MASTER-CONTEXT §5.4).

---

## 1. Fault A — World dark / blown-out on screen

**Definition:** Lit HDR target populated (1000-4500 draws/frame at gameplay) but poorly exposed — blown highlights, dark ground — or black in the live view. Cause not yet attributed to a proven single path `[unknown]` (MASTER-CONTEXT §10). Strongest hypotheses in order: (1) lighting/material path — light image not reaching Resolve/PS; (2) root-view sink exhaustion + 25-list submission pattern; (3) WDDM L0 shared-memory pressure; (4) AMD DXC compiler crash `[inference]`.

### 1.1 Candidate switches

| Switch | Default | Role in Fault A | Status |
|---|---|---|---|
| `VICTORY_DEBUG_NULL_VIEWS=1` | off (diagnostics only) | Settles "is black a missing texture?" — magenta = title wrote a view host cannot show; cyan = no view at all; black-with-no-checkerboard = lit/drawn black, not missing texture | Unvalidated `[unknown]` |
| `VICTORY_SCREEN_PIPELINES=1` | off | Separate queue + 20 s budget for no-input/no-depth fullscreen pipelines so one-shot lighting tables are not starved behind world pipelines | Unvalidated `[unknown]` (upstream #2435 experiment) |
| `VICTORY_LIGHT_FORMAT_FLOAT=1` | off | Host packed light image as RGBA16F instead of packed R9G9B9E5/R32_UINT; one cached decision shared by resource creation/views/clears/copies/Resolve gate | Implemented, format-gate bug already fixed `[observed]` (plan §C.2) |
| `VICTORY_AMBIENT=constant:0.8` (current) vs share estimate | working uses `constant:0.8` | Stand-in indirect light: flat constant (current) vs scene-derived share estimate (`0.6` default / `0.8` tuned) following `CS_CacheScreenSpaceRadiance`, with magenta-probe filter | Both exist; A/B cell L3 `[inference]` |
| `VICTORY_AMBIENT_FLOOR=<level>` | off | Bounced-light floor so rooms lit mostly by bounced light (prologue cell) do not stay black | Exists, off by default `[observed]` (ambient.rs:147-155,584) |
| `VICTORY_AMBIENT_AIR=1.5` | working value | Cap on air scatter multiple of surrounding light | Working config `[observed]` |
| `VICTORY_AMBIENT_SHADE`, `_SETTLE`, `_MOST` | defaults | Crease shade, settling, most-light share | Exists `[observed]` |
| `VICTORY_GI_STANDIN_SKIP=1` | off | Skip ScreenProbes ray/trace/temporal/filter passes on no-RT card; counter-clears stay active | Exists `[observed]` (draw.rs:1713-1718,3314-3350) |
| `VICTORY_PLACED_UAV=1` | off | Mirror UAV views of placed textures so compute writes are read later instead of null slot | Unvalidated `[unknown]` |
| `VICTORY_PLACED_NORMAL=1` | off | Zero ABI padding/inactive union words before view-shape recording | Unvalidated `[unknown]` |
| `VICTORY_SKIP_PIPELINES=<hash>` | unset | Omit draws/dispatches containing a 16-digit shader hash (e.g. `CS_ScreenProbes_ActivateRays` skipped in README for ~85 s / 1.3 GB compile) | Exists `[observed]` |
| `VICTORY_PLACED_UAV`/`_NORMAL` (above) | — | Also listed under Fault C (removals) | — |

### 1.2 Machine-side signal (Fault A)

- **Observer JSONL:** stage reaches `2` (gameplay) with `draws` in 1000-4500 range and `fps` ~1-2. A counter collapse to hundreds of draws = fail `[inference]` (plan §G).
- **Anomaly lines:** `# anomaly t=... dropped=... root_views=... null_views=...` — dominant cause `cause_window_refused` (100% of 647,304 null views across 85 windows) `[observed]` (MASTER-CONTEXT §5.4).
- **Refusal counts:** with `VICTORY_SHADER_DIAG=1`, bucketed by lane-mask / barycentric / other (`pipeline/host.rs:605-618`) `[observed]`. 7 compute programs refused at runtime `[observed]` (README status).
- **Counter lines:** `loose windows: n/m (x MiB, shadow total y MiB)` must stay ≤256/256; `root-view sink pool spent: binding a null raw view`; `VICTORY_GI_STANDIN_SKIP` once! line when that cell active; `VICTORY_DEBUG_NULL_VIEWS:` startup line + stand-in counter lines (magenta/cyan) when D1 active.
- **Echo lines:** `[ui] downsample=... taps=...`, `[ui] alpha_mode=...`, `[display] mode=...` prove the run actually applied its config `[observed]` (plan §C.2).
- **Slow lists:** `VICTORY_GPU_TIMING=1` slow-list lines for starvation evidence (adds overhead; dedicated cycles only) `[inference]`.

### 1.3 Human-side signal (Fault A)

- **CP-0 checkerboard** (D1 cell): magenta areas = title wrote a view the host cannot show; cyan = no view at all; surfaces that stay black with no checkerboard = lit/drawn black, not a missing texture `[observed]` (debug_null.rs:2-15,123-125).
- **CP-1 exposure**: ground/road visible with sensible color? highlights blown? characters silhouettes? flicker? `[inference]` (plan §D symptom-map card).

### 1.4 Discriminating experiment (Fault A)

1. **D1 first** (cheapest settle, MASTER-CONTEXT §10): `VICTORY_DEBUG_NULL_VIEWS=1` alone, diagnostics build verified present (Wave 2 string search). Read magenta/cyan/black. `[inference]`
2. **L5** `VICTORY_GI_STANDIN_SKIP=1` — if skipped passes fed something the frame needed, draws collapse / exposure worse `[inference]`.
3. **L1** `VICTORY_SCREEN_PIPELINES=1` — lighting-table starvation test `[inference]`.
4. **L2** `VICTORY_LIGHT_FORMAT_FLOAT=1` — format substitution `[inference]`.
5. **L3/L4** ambient share estimate vs constant, plus `AMBIENT_FLOOR` `[inference]`.
6. **F3/F1/F2** root-view sink / placed views `[inference]`.

Order per plan §E: `W0 → D1 → L1 → L5 → L2 → L3 → L4 → F3 → F1 → F2 → …`.

---

## 2. Fault B — Pause menu blurred gradient, no text

**Definition:** Pause menu renders as a blurred gradient with no readable text; navigation works by sound `[observed]` (README status). The UI plane is 3840×2160 composited into 1080p; single-draw combine and alpha mode are suspects `[inference]`.

### 2.1 Candidate switches

| Switch | Default | Role in Fault B | Status |
|---|---|---|---|
| `VICTORY_UI_ALPHA=premul` (default) vs `straight` | premul | Chooses interface-plane blend equation | Exists `[observed]` (host.rs:3336-3350) |
| `VICTORY_PRESENT_SHADER_COMBINE=1` | off | For exactly two planes, combine scene+UI in one shader draw (mip 0, saturated premul alpha, opaque output) instead of two draws with target blending | Exists `[observed]` (host.rs:4251) |
| `VICTORY_UI_DOWNSAMPLE=box4` (working) vs `level` | working uses box4 | 4-tap average when 4K interface plane composed into 1080p; `level` single bilinear tap can erase thin glyph strokes | Exists `[observed]` |
| `VICTORY_FALLBACK_HEAPS=1` | off | Bind one-slot shader-visible host view/sampler heaps where a list sets none, for directly-indexed root signatures (a UI draw with no heaps samples null descriptors → flat gradient) | Exists `[observed]` (README) |
| `VICTORY_UI_RESOLUTION=1920x1080` | off | Set the title's saved screen size in its own `settings.xml` so UI lays out at 1080p; **re-applying triggers suspend/resume that ends the title — do not re-apply mid-campaign** | Exists, off by default `[observed]` |
| `VICTORY_UI_ALPHA_HIST=1` | off | Log-only alpha histogram of interface plane | Exists `[observed]` |
| `VICTORY_LOG_WRITERS=1` | off | Log-only writer rows for render targets, incl. bounded interface-plane mode | Exists `[observed]` |
| `VICTORY_DUMP_INTERFACE_ONLY=1` | off | Scope writer dumps to the 3840×2160 interface plane; destinations validated outside repo | Exists `[observed]` |
| `VICTORY_DUMP_WRITERS=<hash>` | unset | Save textures a listed shader hash writes | Exists `[observed]` |
| `VICTORY_LOG_PLANES=1` | off | Log each PresentX plane's index/count/dims/format and last draw target dims | Exists `[observed]` |
| `VICTORY_PRESENT_BASE_SIZE` | on (default) | Compose at base plane's size (1080p); `=0` restores largest-plane size (scales 1080p scene to 4K, blurs UI) | Exists `[observed]` |

### 2.2 Machine-side signal (Fault B)

- **Echo lines:** `[ui] downsample={d} taps={t}` (`host.rs:3346`), `[ui] alpha_mode={m}` (`host.rs:3347`), `[display] mode=WxH` (`dxgi.rs:272`) prove config applied `[observed]`.
- **Writer rows:** `VICTORY_LOG_WRITERS=1` emits writer rows including interface-plane mode `[observed]`.
- **Alpha histogram:** `VICTORY_UI_ALPHA_HIST=1` rows `[observed]`.
- **Interface-plane dumps:** `VICTORY_DUMP_INTERFACE_ONLY=1` + `VICTORY_DUMP_WRITERS=<hash>` produces dumps in the observe-fixes output dir (never repo) `[observed]`.
- **Plane logs:** `VICTORY_LOG_PLANES=1` plane index/count/dims/format + last draw target dims `[observed]`.

### 2.3 Human-side signal (Fault B)

- **CP-2 menu:** is pause-menu text readable now? options visible? gradient only? `[inference]` (plan §D).

### 2.4 Discriminating experiment (Fault B)

Order per plan §E: `U1 (UI_ALPHA=straight) → U2 (PRESENT_SHADER_COMBINE=1) → U3 (diagnostics bundle: UI_ALPHA_HIST + LOG_WRITERS + DUMP_INTERFACE_ONLY) → U4 (DUMP_WRITERS=<text-writer hash> once U3 identifies it)`.

---

## 3. Fault C — Nondeterministic device removal

**Definition:** `0x887A0006` device removal, 25-list submission pattern, no DRED breadcrumbs; crash nondeterministic at identical config `[observed]` (MASTER-CONTEXT §5.1-5.2). Strongest hypotheses: root-view sink exhaustion + 25-list pattern; WDDM L0 shared-memory pressure; AMD DXC compiler crash `[inference]`.

### 3.1 Candidate switches

| Switch | Default | Role in Fault C | Status |
|---|---|---|---|
| `VICTORY_ROOT_VIEW_CELL_COVER=1` | off | Cell-cover reuse for root views; prior A/B: 256 windows → ~11,000 nulls; cell-cover at 256 → ~5,900 nulls, no extra memory | **Unvalidated, implicated (bundled) in §5.5 OOM at `memory.rs:318` — must validate solo, never bundled** `[observed]` |
| `VICTORY_PLACED_UAV=1` | off | Extra views → descriptor/memory pressure; may affect removal rate | Unvalidated `[unknown]` |
| `VICTORY_PLACED_NORMAL=1` | off | Canonicalization changes view identity for aliasing titles | Unvalidated `[unknown]` |
| `VICTORY_GCN_SKIP=<hash>` | unset | Refuse known AMD-DXC-crash container hashes before driver; needs a certified hash from `log-forensics` | No hash identified yet `[unknown]` |
| `VICTORY_IDLE_FRAMES=1` (working 2) | 2 | More aggressive idle reclaim of windows | Exists `[observed]` |
| `VICTORY_IDLE_RECLAIM=0` | on | Turn off periodic release of idle shadow windows | Exists `[observed]` |
| `VICTORY_BUFFER_COPY_RECLAIM=0` | on | Turn off reclamation of cold registered-buffer copies | Exists `[observed]` |
| `VICTORY_BUFFER_COPY_IDLE_MS=<n>` | 10000 | Age before unreferenced registered-buffer copy goes in idle sweep | Exists `[observed]` |
| `VICTORY_MESH_DRAW_BUDGET=256` (working 512) | 512 | Bound indirect mesh-emulation draws per frame (root views, PSO first-binds) | Exists `[observed]` |
| `VICTORY_RENDER_SCALE=0.5/0.75` | unset (1) | Shrink swap chain only (saves swap-chain memory/sampling, not 7+ GB textures) | Exists `[observed]` |
| `VICTORY_ROOT_VIEW_WINDOWS=256` (working) | 256 | Hard ceiling on live loose root-view windows; **never raise to 512** (refuted: device failure at ~553 MiB) `[observed]` |
| `VICTORY_ROOT_VIEW_MB=1` (working) | 1 | Per-root-view refresh cap; 0/unlimited rejected (was ~1.3 GB/frame) `[observed]` |
| `VICTORY_ROOT_VIEW_SINK_MB=64` (working) | 64 | Single sink arena (1 MiB slots) for no-copy root views | Exists `[observed]` |
| `VICTORY_D3D12_DEBUG=1`, `_GBV=1`, `_DRED=1` | off | Host debug layer / GPU-based validation / allocation+commands in flight on GPU failure | Exists `[observed]` |

**Excluded / do-not-use (plan §E):** `ROOT_VIEW_WINDOWS=512` (refuted), `ROOT_VIEW_MB=0/unlimited`, `MESH_DRAW_BUDGET=0`, `CARD_BUFFERS_MB=512`, `PRESENT_LAST_TARGET` (known-bad: `0x80004005`), `SHOW_AFTER`, VI skip lists/`LATE_WAIT`, WAMD/XMEM RT-only switches, OOM-retry ports, `D3D12_WARP=1` (diagnostic only), and any churn of the working memory preset.

### 3.2 Machine-side signal (Fault C)

- **Removal record:** `# device-removed t={t}` JSONL line + `removed=1` rows `[observed]`.
- **List count at removal:** from `crashes.log` / `run.log` (confirm/refute "6 of 12 after exactly 25 lists") `[observed]` (MASTER-CONTEXT §5.3).
- **Crash signatures:** `0x887A0006` / `0x80004005` / `0x8007000E` (incl. `memory.rs:318` heap) / `amdxc64.dll+0x9f529c` `[observed]`.
- **Anomaly density per gameplay-second:** metric for stability (run B 0.481/s vs run A 0.411/s) `[observed]`.
- **Counter lines:** `loose windows: n/m (...)` must stay ≤256/256; sink-pool-spent warnings; working set within ~7-9.5 GB envelope `[observed]`.
- **GCN skip:** refusal reason `a program the host's GCN compiler crashes on (VICTORY_GCN_SKIP)` appearing, and no `amdxc64` crash in cycle `[inference]` (only after `log-forensics` certifies a hash).

### 3.3 Human-side signal (Fault C)

- No direct human read for stability; machine-graded. CP-3 final includes the stability precondition (zero removals/OOM/`0x80004005` in a 45-60 min R9 run) `[observed]` (plan §H).

### 3.4 Discriminating experiment (Fault C)

Only if removals persist after Fault A/B cells: `S1 (IDLE_FRAMES=1)`, `S2 (MESH_DRAW_BUDGET=256)`, then `G1 (GCN_SKIP=<hash>)` only when a hash is certified, `F3/F1/F2` as above. Plan §E ordering places S1/S2 after U4 and G1 after a certified hash.

---

## 4. Fault D — 7 refused compute programs

**Definition:** 7 compute programs refused at runtime; no upstream fix for those classes `[observed]` (README status, MASTER-CONTEXT §A.3). Decision-relevant question: is the tonemap/exposure chain blocked by one of them? If the tonemap/exposure program is refused, the title's HDR→SDR conversion never runs, explaining "lit target non-zero, screen black/poorly exposed" `[inference]` (plan §D `refusal-triage`).

### 4.1 Candidate switches

| Switch | Default | Role in Fault D | Status |
|---|---|---|---|
| `VICTORY_SHADER_DIAG=1` | off | Barycentric capability verdict + refusal counts by reason (lane-mask / barycentric / other) | Exists `[observed]` |
| `VICTORY_SKIP_PIPELINES=<hash>` | unset | Skip a suspected program to test visual impact | Exists `[observed]` |
| `VICTORY_GCN_SKIP=<hash>` | unset | If a refused program is actually a GCN-compiler crash candidate | No hash yet `[unknown]` |
| `VICTORY_PIPELINE_LOG=<file>` | unset | One line per title pipeline created/first-used/loaded — surfaces container hashes and names (`CS_ScreenProbes_ActivateRays` known) | Exists `[observed]` |
| Translator fixes (lane-mask/barycentric lowering) | — | Proposal-only; cache-keyed, invalidates all 25,985 containers, needs orchestrator-approved re-warm window | Not applied `[unknown]` |

### 4.2 Machine-side signal (Fault D)

- **Refusal counts:** `shader does not translate` total + `host pipeline refused (compute)` / `(graphics)` counts `[observed]` (pipeline.rs:144,706; pipeline/host.rs:960,1087).
- **Reason class:** from `pipeline.rs:706` reason text + bucket logic at `pipeline/host.rs:605-618` (lane mask / barycentric / other) `[observed]`.
- **Container hashes + pipeline names:** from `VICTORY_PIPELINE_LOG` file; `CS_ScreenProbes_ActivateRays` known (README run example skips it for ~85 s / 1.3 GB compile) `[observed]`.
- **Visual impact:** indirect via CP-1 (if a tonemap-critical refusal is removed/fixed, exposure improves) `[inference]`.

### 4.3 Human-side signal (Fault D)

- Indirect: CP-1 exposure read after any refusal-related change. No dedicated CP for Fault D; CP-3 final covers it `[inference]`.

### 4.4 Discriminating experiment (Fault D)

Pending `refusal-triage` verdict (plan §D): classify each of the 7 as (a) tonemap-critical (fix candidate, needs re-warm window), (b) GI-standin-only (already covered by `GI_STANDIN_SKIP`), or (c) cosmetic/dormant. Any proposed fix is a proposal diff with cache-key impact statement; never applied without orchestrator decision.

---

## 5. Checkpoint cards

Each card states **when to look** (observer stage reaches `gameplay`, code 2; expect ~10-35 min after launch), and asks for a **one-line verdict**. Grade only `stage=gameplay` samples; splash-plane numbers (~30 fps, ~4 draws) are never compared to gameplay numbers `[observed]` (plan §F.3). UNCONFIRMED is allowed mid-matrix, never at DoD.

### CP-0 — Checkerboard (Fault A, D1 cell)

- **When to look:** observer stage field reaches `gameplay` (code 2); expect ~10-35 min after launch. Watch the live window during the gameplay stretch, not captures.
- **Prerequisite:** diagnostics build verified to contain `VICTORY_DEBUG_NULL_VIEWS` (Wave 2 string search); startup line `VICTORY_DEBUG_NULL_VIEWS: missing texture slots read a checkerboard: ...` present (`debug_null.rs:123-125`). Switch on only for this read, then off.
- **What to look for (live window):**
  - **Magenta** checkerboard areas = the title wrote a view and the host has no texture for it (streamed out / refused / not uploaded) `[observed]` (debug_null.rs:2-15).
  - **Cyan** areas = no view at all (never written, cleared, or past host heap) `[observed]`.
  - Surfaces that **stay black with no checkerboard** = lit/drawn black, not a missing texture `[observed]`.
- **Note:** checkerboard only applies to 2D/2D-array slots; other dimensions keep reading zeros. Absence of checkerboard on a non-2D surface is not evidence `[observed]` (debug_null.rs:13-15).
- **One-line verdict request:** "CP-0: MAGENTA on <surfaces or 'none'>; CYAN on <surfaces or 'none'>; BLACK-no-checker on <surfaces or 'none'>."
- **Pass (for diagnosis):** any magenta/cyan read localizes the missing-texture contribution to Fault A; all-black-no-checker means black is not a missing texture → Fault A is lighting/exposure, not textures.
- **Fail/revert:** visual only; switch off after the read. If the startup line is missing, the diagnostics feature was compiled out — abort, do not interpret (§5.5 lesson) `[observed]`.

### CP-1 — Exposure (Fault A, L1-L5 / F cells)

- **When to look:** observer stage = `gameplay` (~10-35 min after launch); live window during gameplay stretch.
- **What to look for:** Is the ground/road visible with sensible color? Are highlights blown? Are characters silhouettes? Any flicker/instability?
- **One-line verdict request:** "CP-1: ground/road=<visible with sensible color / dark / blown>; highlights=<ok / blown>; characters=<visible / silhouettes>; flicker=<none / yes>."
- **Pass:** ground/road visible with sensible color, highlights not blown, characters not silhouettes, no flicker.
- **Fail/revert:** exposure worse or unstable → revert the active cell (plan §G). Compare like-for-like stage samples only.

### CP-2 — Menu (Fault B, U1-U2 cells)

- **When to look:** during the gameplay stretch (or after), user opens the pause menu themselves.
- **What to look for:** Is pause-menu text readable? Are options visible? Still a blurred gradient only?
- **One-line verdict request:** "CP-2: text=<readable / unreadable>; options=<visible / none>; gradient-only=<yes / no>."
- **Pass:** readable text and options.
- **Fail/revert:** menu invisible / fully opaque → revert the active cell (`VICTORY_UI_ALPHA=straight` → back to `premul`) (plan §I).

### CP-3 — Final Definition of Done (R9 cycle, all faults)

- **When to look:** full 45-60 min run on the winning switch set; stage=gameplay reached; zero device removals, zero `0x80004005`, zero OOM; memory inside envelope.
- **What to look for (live window, user confirms):** the world (ground, buildings, props, characters) is visible with sensible lighting/exposure; the pause menu shows readable text and options (user may open it themselves).
- **One-line verdict request:** "CP-3: world=<visible sensible lighting / not>; menu=<readable text+options / not>; cycle=<id>."
- **Pass (DoD, plan §H):** all of — (1) 45-60 min run reaches gameplay with zero removals/`0x80004005`/OOM, observer verdict WORKABLE or better, memory in envelope; (2) human confirms world visible with sensible exposure AND pause menu readable text/options, verdict recorded with cycle id + timestamp; (3) winning switch set recorded as runtime values.
- **Fail:** any stop condition (plan §G) → §G bisection. UNCONFIRMED is not allowed at DoD.

---

## 6. False-positive list (do not be fooled)

1. **PNG captures are the 2D composited plane, not the 3D world.** Full-color frames (~1.4-2.5 MB at 1080p) only prove the 2D presentation plane was composited; solid-black ~6,121 bytes. A large PNG is never proof the 3D world renders `[observed]` (README verify section, MASTER-CONTEXT §1, §10).
2. **Splash runs ~30 fps / ~4 draws; gameplay ~1-2 fps / 1000-4500 draws.** Never compare splash-plane numbers to gameplay numbers `[observed]` (observe.rs:24-25, README status).
3. **Trust `stage`, not timestamps.** The observer's stage classification (splash: fps≥12 && draws<100; gameplay: draws≥500 && fps<12) removes cutscene ambiguity `[observed]` (observe.rs:116-122). Timestamps alone cannot tell splash from gameplay.
4. **Clean logs / high draw counts / crash-free runs are not sufficient.** Success requires the human watching the live window `[observed]` (MASTER-CONTEXT §1, §11; plan §H).
5. **A single clean 45-min run is not proof of stability.** Run B (45 min, 0 crash) shows single clean runs happen under baseline; crash rate is the metric, and a cell is condemned only after removals or near-OOM across two runs `[observed]` (MASTER-CONTEXT §5.2, plan §G).
6. **Null-view anomalies are a quality problem, not a proven crash cause.** Anomaly density was higher in the 0-crash run than the crashing run `[observed]` (MASTER-CONTEXT §5.4). Do not attribute a removal to null views.
7. **`ROOT_VIEW_WINDOWS=512` is refuted** — device failure at ~553 MiB. Never use it or any value above 256 `[observed]` (MASTER-CONTEXT §5.4, plan §E excluded values).
8. **Checkerboard only on 2D/2D-array slots.** Other dimensions keep reading zeros; absence of checkerboard on a non-2D surface is not evidence `[observed]` (debug_null.rs:13-15,157).
9. **`VICTORY_DEBUG_NULL_VIEWS` is compiled out unless the `diagnostics` feature is enabled.** A missing startup line means the feature is compiled out, not "no missing textures" — the §5.5 trap `[observed]` (MASTER-CONTEXT §5.5, plan §B.2). Verify via Wave 2 ASCII string search in the binary.
10. **Any switch may be silently absent from the binary** if built without `--features diagnostics`. A missing echo/counter line may mean "compiled out", not "not triggered" `[observed]` (plan §B.2, §5.5).
11. **Adaptive autoplay keys stop once gameplay is detected; Enter-only schedules stall at 14-18 draws/frame.** A run that never reaches gameplay may be a key-schedule failure, not a render failure `[observed]` (README notes, observe.rs:195-234).
12. **Memory growth within the ~7-9.5 GB envelope is expected**, not a fault `[observed]` (README status). Only sustained growth beyond the envelope or OOM signatures count (plan §G).
13. **`VICTORY_UI_RESOLUTION` re-application triggers suspend/resume that ends the title** — off by default; do not re-apply mid-campaign `[observed]` (README, MASTER-CONTEXT).
14. **`VICTORY_PRESENT_LAST_TARGET=1` is known-bad on this tree** (`0x80004005`); do not use `[observed]` (README, plan §E excluded).
15. **Captures are taken at powers-of-two frames** (or `VICTORY_CAPTURE_FRAMES` list); gameplay timing may not align — use the stage field, not frame indices, to decide when to look `[inference]` (plan §F.5).

---

## 7. Discriminating-experiment ranking (cross-fault)

Order per plan §E (never re-ordered mid-cycle, never stacked):

`W0 → D1 → L1 → L5 → L2 → L3 → L4 → F3 → F1 → F2 → U1 → U2 → U3 → U4 → S1/S2 → G1 (hash certified) → R9`

Rationale:
- **D1 first** — cheapest settle of whether black = missing texture vs lit/drawn black (Fault A) `[inference]`.
- **L5 (GI_STANDIN_SKIP)** before L1/L2 — tests whether the stand-in passes are needed; high visual-impact candidate with a clear fail signal (draws collapse) `[inference]`.
- **L1 (SCREEN_PIPELINES)** — lighting-table starvation test `[inference]`.
- **F3 (CELL_COVER)** — solo only, OOM risk; null-view anomaly reduction `[inference]`.
- **L2 (LIGHT_FORMAT_FLOAT)** — format substitution `[inference]`.
- **U1/U2** — menu text path (Fault B) `[inference]`.
- **S1/S2, G1** — only if removals persist (Fault C) `[inference]`.
- **R9** — winning set combined, full DoD (CP-3) `[inference]`.

Fault D (refusal-triage) runs in parallel in Wave 0 and gates whether a tonemap-critical refusal fix becomes the highest-value next action (with a cache re-warm window) `[inference]`.

---

## 8. Tagging summary for this report

- **Observed facts** are taken from MASTER-CONTEXT §5/§10, plan §C.2 anchors, README status/switch table, and the source files read (`observe.rs`, `debug_null.rs`, `host.rs`, `dxgi.rs`). They are not new measurements by this role.
- **Inferences** are the mapping judgements, card pass/fail criteria, and experiment ordering judgments made here; none has been run yet.
- **Unknowns** (notably: whether any of the four new fixes works; whether a GCN-crash container hash exists; whether tonemap/exposure is blocked by a refused compute program; the actual cause of the black world) remain explicitly unvalidated per MASTER-CONTEXT §10 and plan §A.2. This report makes no success claim.

**End of report.** Single file owned by this role: `docs/agent-reports/symptom-map.md`.
