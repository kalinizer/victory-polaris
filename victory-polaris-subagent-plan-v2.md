# Plan v2 â€” victory-polaris campaign (supersedes v1)

Grounded on the public repository at HEAD `6e9b9d6` (`main`, 2026-11-30, merge of PR #9 from `polaris`). Every file:line anchor below was verified by reading the actual source. This version corrects three things in v1: (1) the campaign state has moved far past the orchestrator brief â€” most of v1's Wave 1 code work already exists as opt-in switches, so the campaign is now primarily a validation matrix; (2) one of the brief's queued experiments (`VICTORY_ROOT_VIEW_WINDOWS=512`) was already A/B-tested locally and refuted; (3) the validation harness, machine-side grading (observer), and known-bad lists are stronger than v1 assumed.

Evidence resolution rule (from MASTER-CONTEXT.md Â§11): local logs and measured A/B on the user's machine outrank MASTER-CONTEXT.md, which outranks README.md, which outranks the orchestrator brief. Tag every conclusion `observed fact` / `inference` / `unknown`. Believe the live window over the code.

**Addendum (2026-11-30):** the external "MASTER PLAN" supplied by the user was audited against this plan â€” verdicts in `victory-polaris-external-masterplan-audit.md`. Its adopted amendments are already folded in: Â§C.4 (unaudited-key sweep), the extended `diag-gaps` candidate list, the `refusal-triage` report taxonomy, and the Â§E exclusion of stacked external config bundles.

---

## A. State delta: brief (6c6952e) â†’ public HEAD (6e9b9d6)

### A.1 Commits that landed after the brief's HEAD

| Commit | Change |
|---|---|
| `78f60d6` + `58b3ea0` | `VICTORY_AMBIENT_FLOOR=<level>` â€” bounced-light floor under the estimated diffuse light |
| `861f01b` + `abef53c` | **Float material-depth fix** â€” console formats 118/119/120 hosted as D32_FLOAT 20/21/22, converter `asuint((float)u * asfloat(0x37800080))`, inverse `saturate(asfloat(bits)) * 65535.0 + 0.5`. Restored a non-black lit target |
| `77c5221` + `8001b7c` | `VICTORY_GI_STANDIN_SKIP=1` â€” skip upstream ScreenProbes ray/trace/temporal/filter passes on Polaris; counter-clears stay active |
| `f31f025` | 3 translator fixes for remaining refusal classes |
| `a6fb545` + `e2240aa` | `v_permlane16_b32` whole-wave modeling â€” **added then reverted** |
| `c7cfcb0` + `36b9e63` | zeroed writable buffer on sink-pool exhaustion â€” **added then reverted** |
| `de26936`, `d2c794a`, `a04176d`, `26b4dba` | in-process observer + adaptive autoplay (`VICTORY_OBSERVE=1`, `VICTORY_AUTOPLAY=1`); exact proven Y/Enter key schedule |
| `b3ab2b6` | `VICTORY_PIPELINE_WORKERS=<n>` cap on DXC compile concurrency (AMD driver faults) |
| `1742652`, `2f5a4d4`, `6bfa716`, `41c2a26`, `803bb5e` | the four new opt-in fixes: `VICTORY_GCN_SKIP`, `VICTORY_PLACED_UAV`, `VICTORY_PLACED_NORMAL`, `VICTORY_DEBUG_NULL_VIEWS` (all **unvalidated**) |
| `5653246` | `MASTER-CONTEXT.md` committed â€” the on-the-ground campaign brief |

### A.2 Where the campaign actually stands (MASTER-CONTEXT.md, verified)

- **The 3D world renders internally**: lit HDR target non-zero at gameplay (~1,000â€“4,500 draws/frame). But the user's live view is still largely black / poorly exposed (blown highlights, dark ground); the lit-image-to-screen chain is the open fault. Not visually confirmed.
- **Working verified config** (`WORKING-CONFIG.txt`, byte-identical to `loop-config.txt`): `VICTORY_CARD_BUFFERS_MB=4096`, `VICTORY_TEXTURE_MB=1536`, `VICTORY_TEXTURE_MAX=512`, `VICTORY_ROOT_VIEW_WINDOWS=256`, `VICTORY_ROOT_VIEW_MB=1`, `VICTORY_ROOT_VIEW_SINK_MB=64`, `VICTORY_MESH_BUFFER_MB=16`, `VICTORY_SNAPSHOT_POOL_MIB=64`, `VICTORY_AMBIENT=constant:0.8`, `VICTORY_AMBIENT_AIR=1.5`, `VICTORY_PIPELINE_WORKERS=2`, `VICTORY_DISPLAY_MODE=1920x1080`, `VICTORY_UI_DOWNSAMPLE=box4`.
- **A 45-minute run with zero device removals** (997 gameplay samples, verdict `WORKABLE`) was achieved with this config + observer/autoplay. Run A (same config, 24m45s) crashed once at t=1480 with `0x887A0006` after a 6-list submission: **the crash is nondeterministic, not a config delta.**
- **Root-view pressure A/B already done on this machine** (`analysis/research/rootview-research.md`): 256 windows â†’ ~11,000 nulls; **512 windows â†’ ~300 nulls but device failure at ~553 MiB**; cell-cover at 256 â†’ ~5,900 nulls, no extra memory. Null-view anomaly density was HIGHER in the 0-crash run â€” null views are a quality problem, **not a proven crash cause**.
- **The four new fixes are unvalidated**: the first validation run was broken (built without `--features diagnostics`, so `VICTORY_DEBUG_NULL_VIEWS`/`VICTORY_GCN_SKIP` were compiled out) and also bundled the unvalidated `VICTORY_ROOT_VIEW_CELL_COVER=1`; it OOM'd at `memory.rs:318`. The second was cancelled by the user. None may be claimed working.
- **Pause menu**: still a blurred gradient with no text; navigation by sound. `VICTORY_UI_RESOLUTION=1920x1080` is off by default (re-applying triggers the suspend/resume that ends the title).
- **7 compute programs refused at runtime** (no upstream fix for those classes) â€” untested suspects for the exposure/tonemap chain.
- Crash signatures: 11Ã— `0x887A0006` (6 of 12 after exactly 25 lists), 7Ã— `0x80004005` "host command list did not close", 1Ã— AMD DXC compiler crash (`amdxc64.dll+0x9f529c`, **no container hash identified yet**), OOMs at list close/prelude.

### A.3 Fault list for plan v2 (re-derived)

- **Fault A â€” world dark on screen**: lit HDR target populated but poorly exposed (blown highlights, dark ground) or black in live view. Suspects, in order: tonemap/exposure chain (one-shot lighting-table pipelines starved â†’ `VICTORY_SCREEN_PIPELINES`; refused compute programs), packed-light format (`VICTORY_LIGHT_FORMAT_FLOAT`), the stand-in ambient chain (`constant:` vs share estimate, `AMBIENT_FLOOR`), GI stand-in passes on a no-RT card (`GI_STANDIN_SKIP`), missing-texture vs lit-black (`VICTORY_DEBUG_NULL_VIEWS` settles it).
- **Fault B â€” pause menu blurred gradient, no text**: `UI_ALPHA` premul-vs-straight, single-draw `PRESENT_SHADER_COMBINE`, writer identification via `VICTORY_LOG_WRITERS` / `VICTORY_DUMP_INTERFACE_ONLY` / `VICTORY_DUMP_WRITERS`.
- **Fault C â€” nondeterministic device removal** (`0x887A0006`, 25-list pattern, no DRED breadcrumbs): validate `VICTORY_ROOT_VIEW_CELL_COVER`, `VICTORY_PLACED_*`, identify a GCN-crash container hash for `VICTORY_GCN_SKIP`; keep every memory cap at working-config values.
- **Fault D â€” 7 refused compute programs**: classify what they draw; any fix is translator work that forces a full cache re-warm (hours) â€” orchestrator decision required first.

---

## B. Standing rules (updated; paste into every subagent prompt)

1. Repository: `victory-polaris (repo root)`, branch `polaris`, push to `origin/polaris` (merge to `main` via PR, as in PR #9). Base for "no new behavior": working config + HEAD `6e9b9d6`.
2. **Build trap (MASTER-CONTEXT Â§2.5)**: `cargo build --profile diag` alone does NOT enable the diagnostics feature. Build with `cargo build --profile diag -p victory --features diagnostics --locked` (victory-gpu diagnostics ride along via the `victory` feature graph; the brief's longer form `--features diagnostics,victory-gpu/diagnostics` is also valid). **After building, verify each new switch by ASCII string search inside `target\diag\victory.exe`** â€” a switch compiled out silently invalidates a validation run (this already happened once, Â§5.5).
3. Never modify game files under the game dump dir (`VICTORY_GAME_DIR`). Never change the paging file.
4. Repo stays source-only/public: `cargo xtask policy` must pass (pre-commit hook); no captures, logs, saves, settings, absolute paths. Scratch/temp on the data drive, never the nearly-full system drive.
5. Never touch `WORKING-CONFIG.txt`, `loop-config.txt`, or `observe/` â€” validation runs use a separate config + output dir (e.g. `loop-config-fixes.txt`, `observe-fixes/`, harness `run-observe-fixes.ps1`, wrapper `launch-validation.ps1`, 45-min cap).
6. All campaign changes are **default-off switches, one per validation cycle**. "Add one switch at a time; don't batch unvalidated switches" (MASTER-CONTEXT Â§9.4).
7. **Cache re-warm rule**: the shader cache (25,985 containers) is keyed by the translator build fingerprint (`shader_cache.rs:16,142-143`); any change under `crates/victory-shader/src/emit/**` (including cache-keyed `VICTORY_GUARDED_DESCRIPTORS`, `shader_cache.rs:116`) invalidates every entry and costs hours. Translator changes need an explicit orchestrator-approved re-warm window.
8. Tests baseline: `cargo test --workspace --locked` must show **exactly** the 3 known hardware-dependent failures (`permutes_read_the_lane_named_and_zero_from_lanes_left_out`, `fspx_programs_run_with_the_hardwares_dot_products`, `image_atomics_of_64_bits`) plus 251 passed / 3 ignored; any other failure is a regression.
9. Subagent claims are verified by the orchestrator with `git -C <repo> grep -l -F <symbol> HEAD` before being believed (MASTER-CONTEXT Â§11).
10. No success claim without the human watching the live window. Success is not a PNG (the full-color captures are the composited 2D plane, not the 3D world).

---

## C. Pre-executed code audit (replaces the v1 `ambient-audit` and `ui-path-audit` roles â€” already done, read-only, at HEAD `6e9b9d6`)

### C.1 Config topology

There is **no central switch registry**. Behavior switches are parsed per-site with `std::env::var` at point of use; boolean helpers live in `crates/victory-gpu/src/switch.rs` (`on`, `on_by_default`). `victory.toml` (gitignored; template `victory.example.toml`) only carries paths via `crates/victory-core/src/config.rs`, which enforces `ensure_outside_repo` (victory-core/src/policy.rs) for cache/data dirs. Consequence: the v1 plan's central-config ownership conflict does not exist; any future code change touches only its own module.

### C.2 Verified anchors

| Subsystem | Anchor (file:line at `6e9b9d6`) | Fact |
|---|---|---|
| Ambient stand-in | `crates/victory-gpu/src/ambient.rs:122` | `VICTORY_AMBIENT` parsed; default share `0.6`; `constant:<level>` flat mode supported â€” working config already uses `constant:0.8` |
| Ambient floor | `ambient.rs:147-155`, written into light words at `ambient.rs:584` | `VICTORY_AMBIENT_FLOOR` exists, off by default |
| Air / shade / settle | `ambient.rs:132,142,173,219` | `AMBIENT_MOST` / `AMBIENT_AIR` (working config: `1.5`) / `AMBIENT_SETTLE` / `AMBIENT_SHADE` |
| Light format | `ambient.rs:32-33,74-85,454`; `resource.rs:246-276,350,1536,1962-1996` | `VICTORY_LIGHT_FORMAT_FLOAT=1` hosts packed R9G9B9E5/R32_UINT light as RGBA16F; **the format decision is one cached decision shared by resource creation, views, clears, copies and the Resolve gate** â€” the v1 "format gate" bug is already fixed; substituted targets are excluded from placed-view bit copies (`resource.rs:1969-1996`) |
| Root-view windows | `shadow.rs:295-319` | `VICTORY_ROOT_VIEW_WINDOWS` default 256, hard code ceiling 768, `unlimited` refused with warning; log line `loose windows: {n}/{m} ({x} MiB, shadow total {y} MiB)` at `shadow.rs:1655` |
| Root-view reach | `shadow.rs:1264` (`find_reaching`), call sites `draw.rs:638,1285,1480` | 64-cell check before a loose window (`shadow.rs:1843-1847`) |
| Cell cover | `shadow.rs:1353` | `VICTORY_ROOT_VIEW_CELL_COVER` exists, off by default, **unvalidated** (bundled in the failed Â§5.5 run) |
| Sink pool | `draw.rs:458` | warning `root-view sink pool spent: binding a null raw view` |
| GI stand-in skip | `draw.rs:1713-1718,3314-3350` | `VICTORY_GI_STANDIN_SKIP=1` skips ScreenProbes ray/filter dispatches; counter-clears stay active; `once!` log line on activation |
| Screen pipelines | `pipeline/make.rs:44-56` | `VICTORY_SCREEN_PIPELINES=1` gives no-input/no-depth fullscreen pipelines a separate queue + 20 s budget |
| Compositor | `host.rs:3393-3435` (Compositor, SOURCE with `SampleLevel(...,0)`), `host.rs:3423-3435` COMBINE_SOURCE, `host.rs:4251` (`PRESENT_SHADER_COMBINE`, exactly 2 planes), `host.rs:4016-4020,5123` (`PRESENT_BASE_SIZE`, on by default) | two-plane compose; single-draw combine opt-in |
| UI config | `host.rs:3336-3350` | `VICTORY_UI_DOWNSAMPLE=box4` (4-tap, glyph-stroke-safe) and `VICTORY_UI_ALPHA=premul\|straight`; **echo lines `[ui] downsample=... taps=...` and `[ui] alpha_mode=...`** at `host.rs:3346-3347` prove per-run application |
| Display mode | `dxgi.rs:233-272` | `VICTORY_DISPLAY_MODE=WxH`, echo `[display] mode=WxH (VICTORY_DISPLAY_MODE)` |
| Placed-view fixes | `descriptor.rs:536-541` (PLACED_NORMAL), `descriptor/host.rs:1452-1503` (PLACED_UAV) | both exist, off by default, unvalidated |
| Checkerboard diag | `descriptor/host/debug_null.rs:2,102,123` | `VICTORY_DEBUG_NULL_VIEWS=1`, diagnostics builds only; magenta = title wrote a view the host cannot show, cyan = no view at all |
| Refusal logging | `pipeline.rs:144,706`; `pipeline/host.rs:960,1087` | `shader does not translate; its pipelines' draws are dropped` (reason at `:706`), `host pipeline refused (compute)/(graphics)` |
| Shader diag | `pipeline/host.rs:585-624` | `VICTORY_SHADER_DIAG=1`: one probe verdict line + refusal counts bucketed by lane-mask/barycentric/other |
| GCN skip | `crates/victory-shader/src/emit/mod.rs:262-272`; `shader_cache.rs:97-101` | `VICTORY_GCN_SKIP=<16-hex BLAKE3 hashes>`, refusal reason `a program the host's GCN compiler crashes on (VICTORY_GCN_SKIP)` |
| Cache key | `shader_cache.rs:16,116,142-143` | build fingerprint keys the cache; emitter changes invalidate all 25,985 entries |
| Capture/dumps | `capture.rs:101-136,310-367,411-433` | `VICTORY_CAPTURE(_FRAMES/_WORLD)`, `VICTORY_DUMP_TARGETS`, `VICTORY_DUMP_WRITERS=<hashes>`, `VICTORY_LOG_WRITERS=1` (log-only rows), `VICTORY_DUMP_INTERFACE_ONLY=1` (interface-plane scope); destinations validated outside the repo |
| Observer | `crates/victory-gpu/src/observe.rs:1-232` | `VICTORY_OBSERVE=1` per-second JSONL (`# t_sec stage fps draws removed`, `# anomaly t=... dropped=... root_views=... null_views=...`), stage classification (boot/splash/gameplay/ended), device-removal record, `VICTORY_AUTOPLAY=1` stage-adaptive keys, `VICTORY_OBSERVE_DIR` |
| Diag profile | `Cargo.toml:62-66` | `[profile.diag]` inherits release; the `diagnostics` feature must be passed explicitly |

### C.3 Fast-path verdicts (what v1 called Wave 1)

| v1 role | Verdict |
|---|---|
| `lighting-format` (constant ambient + format substitution) | **No code needed.** Both exist; the Resolve-gate fix is in. Campaign cells: `LIGHT_FORMAT_FLOAT=1`, `AMBIENT` share-vs-constant A/B, `AMBIENT_FLOOR` |
| `rootview-budget` (windows/card cap/saturation lines) | **No code needed.** All switches and log lines exist. The brief's queued `ROOT_VIEW_WINDOWS=512` cell is **dropped â€” refuted locally** (device failure at ~553 MiB) |
| `shader-refusal` (probe + classification) | **No code needed for reporting** (`VICTORY_SHADER_DIAG=1`). Remaining work is analysis-only: classify the 7 refused compute programs; fixes are cache-costly translator changes â€” proposal-only |
| `ui-text` (alpha A/B, combine, dump scoping) | **No code needed.** `UI_ALPHA`, `UI_DOWNSAMPLE=box4`, `PRESENT_SHADER_COMBINE`, `UI_ALPHA_HIST`, `LOG_WRITERS`, `DUMP_INTERFACE_ONLY`, `DUMP_WRITERS` all exist; dump paths already validated outside the repo |

**Conclusion: Wave 1 code work is nil by default.** The campaign is: verify the diag build is current (Wave 2), then run the A/B matrix over existing switches (Wave 3), with read-only Wave 0 analysis in parallel. Code is written only if Wave 0 exposes a gap (conditional `diag-gaps` role).

### C.4 Keys used by the external MASTER PLAN but not audited at `6e9b9d6`

The user-supplied external MASTER PLAN references switches Â§C never examined. Before any of them is used, one read-only sweep (`rg`/`git grep`) must record, per key: exists? parsed where (file:line)? semantics + default? known-bad? Keys: `VICTORY_BUFFER_COPY_RECLAIM`, `VICTORY_BUFFER_COPY_IDLE_MS`, `VICTORY_IDLE_RECLAIM`, `VICTORY_RENDER_SCALE`, `VICTORY_MESH_POOL_MB`, `VICTORY_LOG_PLANES`, `VICTORY_D3D12_DRED`, `VICTORY_D3D12_GBV`, `VICTORY_SKIP_PIPELINES` (do not add a second skip mechanism â€” `VICTORY_GCN_SKIP` exists), `VICTORY_FALLBACK_HEAPS`, `VICTORY_GUARDED_DESCRIPTORS` (**cache-keyed**, `shader_cache.rs:116` â€” flipping it invalidates all 25,985 containers and needs an orchestrator-approved re-warm window). A key that does not exist is a **silent no-op**: record it as such in the ledger, never report it as a tested cell. This sweep rides with the Wave 0 pass and costs nothing.

---

## D. Waves and role cards

### Wave 0 (parallel, read-only, 4 roles)

Entry: repo at HEAD `6e9b9d6` (or later `origin/polaris`); newest local `observe/*.jsonl`, `observe/history.txt`, `crashes.log`, `run.log`, `loop-results.csv` available; working config snapshot taken.
Exit: baseline table + crash/refusal inventories + refusal-triage verdict + research verdict + CP cards.

#### Role: `log-forensics`

- **Mission:** Own the local baseline and the crash/refusal inventories from the machine's own artifacts; certify which config produced the newest results and which container hash (if any) crashed the AMD DXC compiler.
- **Inputs:** `observe/victory-observe.jsonl` + `observe/history.txt` (observer runs A/B), `victory-polaris-data/<title-id>/crashes.log` (186 lines), the latest `run.log` (e.g. line 88969-88981 region of the crash), `loop-results.csv`, `WORKING-CONFIG.txt`, `analysis/research/rootview-research.md`; MASTER-CONTEXT Â§5.
- **File ownership:** read-only everywhere; scratch under the tools root (`analysis/log-forensics/ (tools root)`), never in the repo.
- **Instructions:** Do not run the game, do not build, do not commit. (1) Reconstruct the per-stage baseline from the newest JSONL: stage/fps/draws/removals per section 5.1's table shape, plus anomaly density per gameplay-second (section 5.4's metric). (2) From `crashes.log` and `run.log`: list every `0x887A0006` with the list-count at removal (confirm/refute the "6 of 12 after exactly 25 lists" pattern), every `0x80004005` "host command list did not close", every OOM, and the `amdxc64.dll` crash event â€” **extract the container hash(es) in flight if `VICTORY_PIPELINE_LOG` or the log's shader-load lines allow; that hash is the `VICTORY_GCN_SKIP` candidate** (tag it `inference` until reproduced). (3) Count and categorize the `shader does not translate` and `host pipeline refused` lines; produce the table of the 7 refused compute programs: stage, reason class (lane mask / barycentric / other), container hash, frequency. (4) Verify the current `target\diag\victory.exe` provenance as far as the logs allow (which config/binary the newest run used; whether `[ui] alpha_mode=` / `[display] mode=` / `VICTORY_GI_STANDIN_SKIP` echo lines appear). (5) Note the PNG size signature for the capture folders used (black ~6,121 bytes vs full-color 1.4â€“2.5 MB) so Wave 3 can sanity-check captures without interpreting images. (6) Deliver the exact Select-String/rg patterns Wave 3 will grep (test them).
- **Expected output:** baseline table; crash inventory with list-count pattern verdict; GCN_SKIP hash candidates (or "none identifiable"); 7-refusal table; binary/config provenance verdict; grep pattern set. Every item tagged observed/inference/unknown.
- **Dependencies:** none; parallel with all Wave 0. Consumed by `refusal-triage`, `run-operator`, orchestrator.

#### Role: `symptom-map`

- **Mission:** Own the symptomâ†’switchâ†’observation mapping and the human checkpoint cards, updated for the new diagnostic (checkerboard) and the exposure framing.
- **Inputs:** README status section + debugging-switch table; MASTER-CONTEXT Â§5, Â§10; `log-forensics` report (refine, don't block).
- **File ownership:** read-only; report only.
- **Instructions:** Do not run the game, do not build, do not commit. Produce: (1) for each fault (A world dark/blown-out; B menu gradient; C removals; D refusals), the candidate switches, the machine-side signal (observer JSONL fields, echo lines, counter lines from Â§C.2) and the human-side signal; (2) the checkpoint cards: **CP-0 checkerboard** ("during the gameplay window: any magenta or cyan checkerboard areas on the world? magenta = the title wrote a view the host cannot show; cyan = nothing at all; all-black with no checkerboard = surfaces lit/drawn black, not missing textures"); **CP-1 exposure** ("is the ground/road visible with sensible color, are highlights blown, are characters silhouettes?"); **CP-2 menu** ("is pause-menu text readable now?"); **CP-3 final DoD** (combined). Each card states when to look (observer's stage field reaches `gameplay`; expect ~10-35 min after launch) and asks for a one-line verdict; (3) the false-positive list (PNG captures are the 2D composited plane; splash runs at ~30 fps vs gameplay ~1-2; the observer's stage classification removes cutscene ambiguity â€” trust `stage`, not timestamps).
- **Expected output:** mapping table; CP-0/CP-1/CP-2/CP-3 cards; discriminating-experiment ranking.
- **Dependencies:** none; parallel. Consumed by `run-operator`.

#### Role: `refusal-triage`

- **Mission:** Decide whether the exposure/tonemap chain is blocked by the 7 refused compute programs â€” the single most decision-relevant read-only question right now.
- **Inputs:** the 7-refusal table from `log-forensics`; `VICTORY_PIPELINE_LOG` file if present; repo anchors: `pipeline.rs:144,706`, `pipeline/host.rs:585-624,960-1087`; README Â§3 refusal-reason list; the title's pipeline names visible in logs (`CS_ScreenProbes_ActivateRays` is known â€” README run example skips it for compile cost).
- **File ownership:** read-only; report only.
- **Instructions:** Do not run the game, do not build, do not commit. (1) For each of the 7 refused compute programs, determine from pipeline names/log context what it feeds (exposure histogram? ScreenProbes temporal/filter? shadow denoise? UI?). (2) Cross-reference with the lit-HDR-presented-black chain: if the tonemap/exposure program is refused, the title's HDRâ†’SDR conversion never runs â€” that would explain "lit target non-zero, screen black/poorly exposed" and would make a translator fix the highest-value next action (with the cache re-warm cost). (3) Assess which refusal class each falls in (lane mask / barycentric / other) using `pipeline.rs:706`'s reason text and the bucket logic at `pipeline/host.rs:605-618`. (4) Deliver verdicts: (a) tonemap-critical (fix candidate, needs orchestrator decision + re-warm window), (b) GI-standin-only (already covered by `GI_STANDIN_SKIP`), (c) cosmetic/dormant. Any proposed fix is a proposal diff with a cache-key impact statement â€” never applied.
- **Expected output:** per-program classification table with the tonemap-critical verdict, using the 6-class taxonomy (translatable-with-lowering / reduced-precision / skip / null-output / ambient-stand-in / upstream-port), each with cache-key impact; recommendation ranked by expected visual impact vs re-warm cost.
- **Dependencies:** `log-forensics` (refusal table). Parallel with `symptom-map`, `research-scout`.

#### Role: `research-scout`

- **Mission:** Find only genuinely new external work (dated after 2026-11-28) or fixes matching faults Aâ€“D; the fork landscape has been audited (74 repos, MASTER-CONTEXT Â§7) â€” do not repeat it.
- **Inputs:** MASTER-CONTEXT Â§7 (audited repos) and Â§8 (rejected + reasons); README credits table; Â§C fault list.
- **File ownership:** read-only; report only.
- **Instructions:** Do not run the game, do not build, do not commit. Restate the Â§8 blocklist first (WAMD/XMEM RT-only switches; OOM-retry port; `ROOT_VIEW_WINDOWS=512`; `SHOW_AFTER`; VI skip lists/`LATE_WAIT`; `BARRIER_TEST`; `TEXTURE_VIEW_SWEEP`; wave32-host/paired-wave64/RDNA1/hardware-mesh/DLSS/Proton/Apple/DXR; `HOIST_CLAMPS`; texture budget gate; the four already-ported VI-Legacy fixes' siblings `LAZY_PRELUDE`, `EXACT_UAV_WRITES`, `ROOT_UAV_MB`, `OOM_ABORT`, `RAM_GATE=local`, `HEAP_GUARD` â€” already known, only report if a *measured* result on RX 580-class hardware exists). Search only for: (a) HDR tonemap/exposure pipeline starvation or refused-compute-program recoveries on FL 12_0 hosts; (b) WDDM L0 shared-memory pressure mitigations valid at Close()/Reset() of command lists (the LoverCatys port was rejected for wrong failure site â€” only new work addressing that site counts); (c) nondeterministic `0x887A0006` on Polaris with no DRED breadcrumbs; (d) `v_permlanex16` lowering alternatives that do not conflict with the live-join fix (the whole-wave modeling was reverted â€” find out why if discoverable). "No new actionable work" is an acceptable and expected verdict.
- **Expected output:** candidate table with applicability/conflict/cache-key verdicts, or a clean "none".
- **Dependencies:** none; parallel.

### Wave 1 (conditional, single role)

#### Role: `diag-gaps` (dispatch ONLY if Wave 0 shows a missing machine-side signal)

- **Mission:** Add the smallest diagnostics-only instrument that closes a gap Wave 0 proved. Named candidates (external MASTER PLAN audit Â§5): per-frame sink-pool-spent counter into the observer JSONL; hashing the container in flight at an `amdxc64` crash to feed `VICTORY_GCN_SKIP`; `GetDeviceRemovedReason` value recorded into the observer's device-removal record; last-submit breadcrumb (list id, frame, draw/dispatch counts) as additive JSONL fields (would settle or refute the "6 of 12 after exactly 25 lists" pattern); working-set/GPU-memory estimate fields if the observer lacks them.
- **Inputs:** Wave 0 reports; anchors in Â§C.2; MASTER-CONTEXT Â§9.
- **File ownership:** May edit: `crates/victory-gpu/src/observe.rs`, `crates/victory-gpu/src/capture.rs`, or the specific logging site named by Wave 0. Must not touch: `crates/victory-shader/src/emit/**` (cache key), presentation/compositor behavior, root-view/shadow accounting behavior, README (propose doc lines as text), anything under the game dir.
- **Instructions:** Working-tree edits only; no commit, no push, no game runs; `cargo check -p victory-gpu` and targeted tests at the end. Diagnostics must be default-off, gate on an existing `VICTORY_*` env key or extend the observer's JSONL schema additively (append fields; never reorder â€” the harness greps fixed strings). Any change that could alter the shader-cache build fingerprint is forbidden â€” if your edit touches a shared crate header that the fingerprint covers, stop and report. Include a unit test if the logic is pure. Deliver file:line changes, the verbatim new JSONL/log lines, check/test results, and a cache-key impact statement.
- **Expected output:** report as in v1 conventions (file:line, switch name + default + fallback, verbatim lines, skipped items).
- **Dependencies:** all Wave 0 reports. If dispatched, a Wave 2 build-verify pass becomes mandatory before Wave 3; otherwise Wave 2 is verification-only.

### Wave 2 (single role): `build-verify`

- **Mission:** Guarantee the binary the matrix runs on is current and actually contains the diagnostics switches.
- **Inputs:** Â§B rules; Â§C.2 anchors; MASTER-CONTEXT Â§9.1.
- **File ownership:** none (verification); may run the build.
- **Instructions:** (1) `git -C <repo> rev-parse HEAD` â€” confirm `polaris` HEAD â‰¥ `803bb5e` (contains the four fixes). (2) Build exactly: `cargo build --profile diag -p victory --features diagnostics --locked` from the repo root (add `,victory-gpu/diagnostics` if the log shows victory-gpu diagnostics missing). (3) **ASCII string search in `target\diag\victory.exe`** for each switch the matrix will use: `VICTORY_DEBUG_NULL_VIEWS`, `VICTORY_GCN_SKIP`, `VICTORY_PLACED_UAV`, `VICTORY_PLACED_NORMAL`, `VICTORY_AMBIENT_FLOOR`, `VICTORY_LIGHT_FORMAT_FLOAT`, `VICTORY_SCREEN_PIPELINES`, `VICTORY_GI_STANDIN_SKIP`, `VICTORY_UI_ALPHA`, `VICTORY_PRESENT_SHADER_COMBINE`, `VICTORY_ROOT_VIEW_CELL_COVER`. A missing string = the feature is compiled out = rebuild with the right features before any run (Â§5.5 lesson). (4) `cargo test --workspace --locked` â€” expect exactly the 3 known failures, nothing else. (5) `cargo xtask policy` passes. (6) Confirm the warm cache dir is intact and that no emitter change occurred since the last warm (if Wave 1 changed `emit/**`, a re-warm window is required â€” stop and schedule it instead of running). (7) If Wave 1 made edits: commit once on `polaris` (message enumerates switches), push `origin/polaris`, note that merge to `main` goes through a PR (PR #9 pattern).
- **Expected output:** build/test/policy results; switch-presence table (each switch: present/absent in binary); cache verdict; commit/push SHA if applicable.
- **Dependencies:** Wave 0 complete; Wave 1 report if dispatched. Exit condition for Wave 3.

### Wave 3 (single role + human): `run-operator`

- **Mission:** Execute the matrix one switch per cycle with the observer grading every run; route the human's live-window verdicts into the ledger; drive to DoD without claiming unconfirmed success.
- **Inputs:** matrix (Â§E); harness pattern (MASTER-CONTEXT Â§9.2-9.3): `loop-config-fixes.txt`, `observe-fixes/`, `run-observe-fixes.ps1`, `launch-validation.ps1`, 45-min cap; the exact proven key schedule; CP cards; `log-forensics` grep patterns.
- **File ownership:** May write: `loop-config-fixes.txt`, `observe-fixes/`, the harness scripts, the ledger under the tools root. Read-only: the repo. Never: `WORKING-CONFIG.txt`, `loop-config.txt`, `observe/`, the game dir, the paging file, the system drive for scratch.
- **Instructions:** Per cycle: (1) copy the working config into `loop-config-fixes.txt`, then add **exactly one** matrix cell's switch; record the file verbatim in the ledger; (2) launch via the harness with `VICTORY_MESH_EMULATION=1`, `VICTORY_OBSERVE=1`, `VICTORY_AUTOPLAY=1`, `VICTORY_OBSERVE_DIR=observe-fixes/`, `VICTORY_D3D12_DEBUG=1` (device-removal command naming; accept its timing cost), and the proven key schedule (README's exact `VICTORY_KEYS` Y/Enter string; adaptive autoplay may refine it; **never Enter-only** â€” it stalls at 14â€“18 draws/frame; never denser Esc/A schedules); the binary must be launched from the repo directory with the warmed cache found (cache-miss storm = wrong cwd = abort, do not count); (3) run the full 45â€“60 minutes (the world needs ~10-35 min to reach gameplay; short runs never reach it); (4) grade with the observer: stage reached, gameplay samples, fps/draws averages by stage, device removals, anomaly density, plus Â§C.2 counter lines (`loose windows:`, sink-pool-spent, `[ui]` echoes, `[display] mode=`, `VICTORY_GI_STANDIN_SKIP` once-line, GCN_SKIP refusal reason); (5) emit the CP card for the cell's fault at the observed gameplay-window start and record the user's one-line verdict (UNCONFIRMED is allowed mid-matrix, never at DoD); (6) apply Â§G stop/revert immediately; emergency stop = kill the harness (a `loop-stop.txt` if the autoloop variant is used); (7) append a ledger row: cycle id, cell, config verbatim, observer summary line (the `v1-â€¦ gp=â€¦ crash=â€¦ anom=â€¦ verdict=â€¦` format from `observe/history.txt`), CP verdict, classification observed/inference/unknown. One measurement cycle at a time; build nothing during a live cycle.
- **Expected output:** the ledger; per-cycle summaries; CP verdicts; the winning switch set with cycle ids; the DoD report; if DoD unmet, the prioritized next-hypothesis list (Â§J).
- **Dependencies:** Wave 2 exit; the human for CP cards (non-blocking).

---

## E. A/B matrix v2

Baseline for every cell = the working config (Â§A.2) **plus the harness keys** (`OBSERVE/AUTOPLAY/OBSERVE_DIR/D3D12_DEBUG/MESH_EMULATION`), which are identical in every cycle. Exactly one cell's switch may differ from the baseline per cycle.

**Excluded values (never use):** `VICTORY_ROOT_VIEW_WINDOWS=512` (refuted locally: device failure at ~553 MiB) and any value above 256; `VICTORY_ROOT_VIEW_MB=0/unlimited` (rejected by code, warned); `VICTORY_MESH_DRAW_BUDGET=0` / `VICTORY_MESH_POOL_MB` reductions below what working config needs; `VICTORY_CARD_BUFFERS_MB=512` (known budget warning) and any churn of the working memory preset; `VICTORY_PRESENT_LAST_TARGET` (known-bad on this tree: `0x80004005`); `VICTORY_SHOW_AFTER`, VI skip lists/`VICTORY_LATE_WAIT` (froze), `VICTORY_THIN`/`ASYNC_SUBMIT`/`JOIN_PARTS`/`RELAY`/`LAND`/`CARD_STEPS`/`TEXTURE_COPY`/`LEVELS_ON_DEMAND`/`INDIRECT_REST` (README do-not-port); WAMD/XMEM RT-only switches; OOM-retry ports; `VICTORY_D3D12_WARP=1` (diagnostic only); re-applying `VICTORY_UI_RESOLUTION` mid-campaign; cycles shorter than 45 minutes; Enter-only or Esc/A key schedules; two experimental switches in one cycle (the diagnostics bundle U3 is the only allowed multi-key cycle, and only because all its keys are non-behavioral). A wholesale external config bundle â€” specifically the MASTER PLAN Â§15 "stable run script" (~10 simultaneous deltas from the working config, a denser key schedule, unaudited keys like `VICTORY_RENDER_SCALE`, and cache-keyed `VICTORY_GUARDED_DESCRIPTORS`) â€” is **never** a cycle baseline; harvest it only as a post-R9 candidate, one validated switch at a time.

| Cell | Switch added to working config | Fault | Machine-side pass signal | Human card | Fail / revert |
|---|---|---|---|---|---|
| W0 | none (baseline reproduction) | â€” | verdict `WORKABLE` or better; removal count recorded; fresh baseline numbers | â€” | if baseline itself cannot complete 45 min twice, stop the campaign and work Fault C first |
| D1 | `VICTORY_DEBUG_NULL_VIEWS=1` | A | checkerboard warning line present at startup; observer unaffected otherwise | CP-0 (magenta/cyan/black read) | visual only; switch off after the read; **requires the Wave 2 string-search pass** |
| L1 | `VICTORY_SCREEN_PIPELINES=1` | A | no new removals; fps not worse; `slow lists` behavior visible in `VICTORY_GPU_TIMING` if enabled | CP-1 | any removal attributed to the separate queue; exposure worse |
| L2 | `VICTORY_LIGHT_FORMAT_FLOAT=1` | A | Resolve chain fires with the float format (no `host pipeline refused` increase); VRAM in envelope | CP-1 | Resolve gate errors; OOM; exposure worse |
| L3 | `VICTORY_AMBIENT=0.8` (share estimate) replacing `constant:0.8` | A | stand-in estimate lines fire; magenta-probe filter active | CP-1 | exposure worse or unstable |
| L4 | `VICTORY_AMBIENT_FLOOR=0.3` added | A | floor present in light words (no direct log; visual) | CP-1 | interiors blow out; highlights worse |
| L5 | `VICTORY_GI_STANDIN_SKIP=1` | A/D | `once!` skip line present; fps not worse; no indirect-arg breakage (draws stay ~2,000+) | CP-1 | world draws collapse; exposure worse |
| F1 | `VICTORY_PLACED_UAV=1` | A/C | no removals; null-placed-slot count drops vs baseline anomaly lines | CP-0 optional | any removal; OOM |
| F2 | `VICTORY_PLACED_NORMAL=1` | A/C | no removals; view-shape dedup (no direct counter; watch working set) | â€” | any removal; texture corruption signs |
| F3 | `VICTORY_ROOT_VIEW_CELL_COVER=1` | A/C | `loose windows:` line stays â‰¤256; null-view anomaly count drops (~11,000 â†’ ~5,900 per prior A/B); **no removal** | â€” | any removal; OOM at `memory.rs` (the Â§5.5 signature) â€” this switch must be validated solo, never bundled |
| U1 | `VICTORY_UI_ALPHA=straight` | B | `[ui] alpha_mode=straight` echo present | CP-2 | menu invisible/fully opaque â†’ revert |
| U2 | `VICTORY_PRESENT_SHADER_COMBINE=1` | B | combine path taken (exactly-2-planes branch at `host.rs:4251`) | CP-2 | window black/composite regression â†’ revert |
| U3 | diagnostics bundle: `VICTORY_UI_ALPHA_HIST=1` + `VICTORY_LOG_WRITERS=1` + `VICTORY_DUMP_INTERFACE_ONLY=1` | B | alpha histogram rows + writer rows in log; interface-plane dumps in the observe-fixes output dir (never repo) | â€” | non-behavioral; if disk fills, halt dumps only |
| U4 | `VICTORY_DUMP_WRITERS=<hash-of-text-writer>` once U3 identifies it | B | writer textures dumped; hash cross-checked against the 7-refusal table | â€” | â€” |
| S1 | `VICTORY_IDLE_FRAMES=1` | C | removal count vs W0; working set not climbing | â€” | worse removal rate â†’ revert |
| S2 | `VICTORY_MESH_DRAW_BUDGET=256` | C | working set stable; draws still â‰¥ ~2,000 | â€” | draws collapse â†’ revert |
| G1 | `VICTORY_GCN_SKIP=<hash>` | C | refusal reason `a program the host's GCN compiler crashes on (VICTORY_GCN_SKIP)` appears; no amdxc64 crash in cycle | â€” | only after `log-forensics` certifies a hash; refusing a needed shader â†’ pipeline refusals jump â†’ revert |
| R9 | winning set combined | all | full DoD protocol (Â§H) | CP-3 | any stop condition â†’ Â§G bisection |

**Order:** W0 â†’ D1 (cheapest settle, MASTER-CONTEXT Â§10) â†’ L1 â†’ L5 â†’ L2 â†’ L3 â†’ L4 â†’ F3 â†’ F1 â†’ F2 â†’ U1 â†’ U2 â†’ U3 â†’ U4 â†’ S1/S2 (only if removals persist) â†’ G1 (only when a hash exists) â†’ R9. Cells may be re-ordered by the orchestrator as Wave 0 evidence lands, but never re-ordered mid-cycle and never stacked.

---

## F. Validation protocol v2

1. **Harness** (per MASTER-CONTEXT Â§9.2-9.3): separate config and output dir; the harness owns `VICTORY_OBSERVE_DIR`; every run graded from the observer JSONL â€” no PNG interpretation.
2. **Keys**: the proven Y/Enter schedule from README (the exact `VICTORY_KEYS` string), or adaptive autoplay; Enter-only stalls are a known failure mode.
3. **Stage discipline**: grade only `stage=gameplay` samples from the JSONL (the observer removes the cutscene false-positive problem v1 worried about). Splash-plane numbers (~30 fps, ~4 draws) are never compared to gameplay numbers.
4. **Counters per cycle** (all machine-side): stage/fps/draws averages by stage; device removals; anomaly density per gameplay-second; null-view causes (`cause_window_refused` dominance per Â§5.4); `loose windows: n/m (x MiB, shadow total y MiB)`; sink-pool-spent warnings; `[ui]` and `[display]` echo lines (config applied); refusal counts by reason with `VICTORY_SHADER_DIAG=1` when hunting Fault D; `VICTORY_GPU_TIMING=1` slow-list lines when hunting Fault A starvation (adds overhead â€” use in dedicated cycles only).
5. **Capture discipline**: `VICTORY_CAPTURE(_FRAMES/_WORLD)` PNGs are sanity signals only (black â‰ˆ 6,121 bytes at 1080p vs full-color 1.4â€“2.5 MB); they are the composited 2D plane, never proof. Dump-target runs (`VICTORY_DUMP_TARGETS=1` + `VICTORY_CAPTURE_WORLD`) remain diagnostic-only, destinations outside the repo.
6. **Human-only observations**: CP-0 checkerboard read, CP-1 exposure read, CP-2 menu text, CP-3 final. The user's verdict beats every log line (MASTER-CONTEXT Â§11).
7. **Ledger**: one row per cycle in the tools root (`analysis/validation-ledger.md`), config verbatim, observer summary line, verdicts, tags.

---

## G. Stop and revert conditions

- **Immediate stop + revert of the active cell** (remove the switch from `loop-config-fixes.txt`, confirm with one clean W0-style run): any device removal (`0x887A0006`) or `0x80004005` "list did not close" that the baseline rate does not already exhibit; any OOM (`0x8007000E`, including the `memory.rs:318` heap signature); working-set growth beyond the Â§5 envelope (~7â€“9.5 GB) sustained; gameplay fps collapse vs W0 beyond noise (the W0 cell itself defines the noise band â€” compare like-for-like stage samples); a counter collapse (world draws â†’ hundreds, ambient chain lines vanish); human verdict "worse".
- Because everything is default-off, revert is a config edit; only a fault persisting at the exact working config is code-level â€” then bisect with `git stash`/revert on `polaris` and re-run W0 twice.
- **Bisection** if several switches are suspected: switch-level first (halve the non-baseline keys across cycles); the Â§5.5 lesson generalizes â€” never attribute a result to a switch that was not verified present in the binary.
- Nondeterminism handling: the crash rate is the metric, not single runs. A cell passes stability only with **zero removals in one 45â€“60 min run and no worse anomaly density**; a cell is condemned only after it shows a removal or repeated near-OOM signatures across **two** runs (the 45-min 0-crash run B proves single clean runs happen under baseline too).
- Escalate to the human only when a hard constraint blocks, or a revert fails to recover the W0 baseline.

---

## H. Definition of done

All of, in one labeled R9 cycle:

1. A 45â€“60 minute run on the winning switch set reaches `stage=gameplay` with **zero device removals, zero `0x80004005`, zero OOM**, observer verdict `WORKABLE` or better, memory inside the envelope.
2. The human, watching the live window during the gameplay stretch, confirms: the world (ground, buildings, props, characters) is visible with sensible lighting/exposure, and the pause menu shows readable text and options (they may open the pause menu themselves). Verdict recorded in the ledger with cycle id and timestamp.
3. The winning switch set is recorded as runtime values (candidate `WORKING-CONFIG` update, local only); README/MASTER-CONTEXT are updated **only** for fixes that validated, with observed/inference tags; anything unvalidated stays marked unvalidated (MASTER-CONTEXT Â§10 discipline).

Never sufficient: clean logs, high draw counts, PNG captures, dumps, or crash-free runs without the human's confirmation.

---

## I. Risk register v2

| Change | Switch | Likely failure mode | Early signal | Fallback (restores working config) |
|---|---|---|---|---|
| Checkerboard diag | `VICTORY_DEBUG_NULL_VIEWS=1` | diagnostics feature compiled out (the Â§5.5 trap) â†’ silent no-op | missing startup warning line at `debug_null.rs:123` | off; re-verify binary via Wave 2 string search |
| Screen pipelines queue | `VICTORY_SCREEN_PIPELINES=1` | separate queue reorders submission â†’ new removal signature | removal with a different list count than the 25-list pattern | off (default) |
| Float light format | `VICTORY_LIGHT_FORMAT_FLOAT=1` | VRAM growth (RGBA16F vs packed); unforeseen view-format refusal | Resolve/refused lines; VRAM climb | off (default, byte-for-byte title formats) |
| Ambient share estimate | `VICTORY_AMBIENT=0.8` vs `constant:0.8` | estimate noisier than flat constant in interiors; magenta garbage probes despite filter | flicker/unstable exposure (CP-1) | `VICTORY_AMBIENT=constant:0.8` |
| Ambient floor | `VICTORY_AMBIENT_FLOOR=0.3` | blown-out interiors; stacks with constant ambient | highlights blow out (CP-1) | unset (off) |
| GI stand-in skip | `VICTORY_GI_STANDIN_SKIP=1` | skipped passes fed something the frame needed (temporal history) | world draws collapse; exposure worse | off; counter-clears stay active by design |
| Placed UAV mirror | `VICTORY_PLACED_UAV=1` | extra views â†’ descriptor/memory pressure; wrong-content reads | removals; anomaly change | off (baseline null path) |
| Placed view words | `VICTORY_PLACED_NORMAL=1` | canonicalization changes view identity for aliasing titles | texture corruption signs | off (baseline representation) |
| Cell cover | `VICTORY_ROOT_VIEW_CELL_COVER=1` | implicated (bundled) in the Â§5.5 OOM at `memory.rs:318` | heap OOM at `Shared::rewrite` | off; validate solo, never bundled |
| UI alpha A/B | `VICTORY_UI_ALPHA=straight` | wrong blend equation â†’ menu invisible/opaque | CP-2 worse | `premul` (default) |
| Shader combine | `VICTORY_PRESENT_SHADER_COMBINE=1` | single-draw path regressions (this is the compositor's core) | window black | off |
| Writer dumps | `VICTORY_DUMP_INTERFACE_ONLY=1` + `VICTORY_DUMP_WRITERS` | 4K dumps fill disk; wrong dir risks policy | dump dir size; `git status` | off; destinations already validated outside repo |
| Idle/frame tuning | `VICTORY_IDLE_FRAMES=1`, `MESH_DRAW_BUDGET=256` | more reclamation churn â†’ removals | removal rate up | working-config values (`2`, `512`) |
| GCN skip | `VICTORY_GCN_SKIP=<hash>` | refusing a shader the frame needs | pipeline refusal jump | unset (no refusals) |
| Any translator fix (Fault D) | proposal-only | cache invalidation â†’ hours re-warm; new miscompiles | cache-miss storm at launch | not applied without orchestrator-approved re-warm window |
| Diag-gaps instruments | new JSONL fields | schema break for the harness greps | missing rows in ledger parse | additive-only fields, default-off gates |

---

## J. Orchestrator runbook v2

1. Dispatch all four Wave 0 roles at once (read-only). Collect; the pivotal verdict is `refusal-triage`'s "is tonemap/exposure refused?".
2. Dispatch `diag-gaps` only if a machine-side gap is proven; otherwise skip Wave 1 entirely.
3. Always run `build-verify` (Wave 2) before the first validation cycle â€” the Â§5.5 feature-flag failure makes this non-optional even with no code changes.
4. Hand the matrix to `run-operator`; collect ledgers and CP verdicts; only the human closes DoD.
5. Verify every subagent claim with `git -C <repo> grep -l -F <symbol> HEAD` before acting on it; keep conclusions tagged observed/inference/unknown.
6. If DoD is unmet after the matrix, next-round priorities: (1) a tonemap-critical refusal fix (with a scheduled re-warm window) if `refusal-triage` says so; (2) the 25-list removal pattern (log-side correlation of list counts with removals, then a targeted guard proposal); (3) WDDM L0 shared-memory pressure work only if new work targeting the Close()/Reset() site appears; (4) re-run `research-scout` with the new evidence.
7. Concurrency: 4 roles in Wave 0; Waves 2â€“3 single-owner. One game cycle at a time; no builds during live cycles.
