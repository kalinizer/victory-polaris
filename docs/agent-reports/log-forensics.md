# log-forensics report (Wave 0)

Role: `log-forensics`. Read-only. Repo: `victory-polaris`. Tools root: `E:\gtaxbox-tools`.
Evidence rule: every conclusion tagged `observed` / `inference` / `unknown`.

## 1. Per-stage baseline (newest observer JSONL)

Source: `observe/victory-observe.jsonl` (1,491 lines incl. header; t=14..1480; run A, 24m45s).
Tag: observed.

| Stage | Code | Samples | FPS avg | Draws avg | Draws max | Removals |
|---|---|---|---|---|---|---|
| boot | 0 | 1 | 1.2 | 0 | 0 | 0 |
| UI/splash | 1 | 952 | 31.1 | 4.4 | 17 | 0 |
| 3D world (gameplay) | 2 | 334 | 1.5 | 2,249 | 4,699 | 0 in JSONL |

- Total samples: 1,287. Last sample t=1480 (crash landed between 1 Hz samples).
- First gameplay sample t=988; gameplay span 492 s.
- Anomalies: 202 `# anomaly` lines.
- Anomaly density: **0.605 per gameplay sample** / **0.411 per gameplay-second** (202/492). Tag: observed.

Run B (45 min, 0 crashes) survives only as one line. Tag: observed (from `observe/history.txt:1`).

```
v1-baseline gp=997 crash=0 anom=823 last=2698,2,0.9,4381,0 verdict=WORKABLE timedOut=True
```

- Run B anomaly density (inference): 823 / 997 = 0.825 per gameplay sample. MASTER-CONTEXT quotes 0.481 anomalies/gameplay-second for run B; we cannot recompute the span from the single surviving line (unknown). The comparison stands that the 0-crash run had *higher* anomaly density than the crashing run (observed fact per MASTER-CONTEXT §5.4).
- Config for both runs: byte-identical to `WORKING-CONFIG.txt` / `loop-config.txt` (inference from MASTER-CONTEXT §5.2; run.log shows working-config echoes).

## 2. Crash inventory

Source: `victory-polaris-data/7952987A/crashes.log` (158 lines; MASTER-CONTEXT/plan cite 186 — discrepancy, observed; the file on disk is 158 lines). Also `observe/run.log` (run A). Tag: observed unless noted.

### 2.1 0x887A0006 device removals (list-count pattern)

Total device-removal events: 12 (11 × 0x887A0006 + 1 × 0x887A0001). Tag: observed.

| List count at removal | Count | Hex |
|---|---|---|
| 25 | 6 | 0x887A0006 |
| 27 | 1 | 0x887A0006 |
| 21 | 1 | 0x887A0006 |
| 11 | 1 | 0x887A0006 |
| 9  | 1 | 0x887A0006 |
| 6  | 1 | 0x887A0006 |
| 2  | 1 | 0x887A0006 |
| 2  | 1 | 0x887A0001 (different reason: "application made an invalid call") |

Pattern verdict: **confirmed in the weaker form** — 6 of the 12 device-removal events (50%) occur after exactly 25 lists, and 6 of the 11 0x887A0006 events (55%) occur after exactly 25 lists. The plan's phrasing "6 of 12 after exactly 25 lists" is accurate if counting all 12 removal events. Tag: observed. The crash is nondeterministic (run A crashed at 25? actually run A crashed after 6 lists at t=1480 per run.log; crashes.log shows a 6-list removal). Tag: observed.

### 2.2 0x80004005 "host command list did not close"

Count: 8 "host command list did not close" events, of which 7 carry 0x80004005 and 1 carries 0x8007000E (OOM at close). Tag: observed.

### 2.3 OOM (0x8007000E)

Count: 4 entries total carrying 0x8007000E:
- "host state prelude did not record" — 3
- "host command list did not close" (OOM at close) — 1
Tag: observed.

### 2.4 amdxc64.dll crash event

One event: `unhandled exception 0xc0000005 at amdxc64.dll+0x9f529c` (read 0x10, nothing mapped), 39 stack frames, `amdxc64.dll` throughout. Tag: observed (from crashes.log).

Container hash in flight: **none identifiable** from the available logs. Neither `observe/run.log` nor `crashes.log` names a container hash next to this event; `VICTORY_PIPELINE_LOG` (`polaris-pipelines.log`) is a flat created/used list with no timestamp/crash correlation and no amdxc64 reference. Tag: unknown. Inference: the offending container is a GCN-compiler-crash candidate for `VICTORY_GCN_SKIP`, but it cannot be named without a reproduced run under `VICTORY_PIPELINE_LOG` + a crash-time breadcrumb (diag-gaps candidate).

### 2.5 Other entries (context)

- 4 × `0xc0000005` title-DLL access violations (victory-image-*). Tag: observed.
- 8 × FSR4 deserialize failures (`0x80004001`, older run, `FFX_FSR4_PASS_21..26`, `SPD_AUTOEXPOSURE`, `RCAS`). Tag: observed.
- 1 × D3D12 debug-layer id-527 barrier mismatch (UAV vs VERTEX_AND_CONSTANT_BUFFER, assumed at first use). Tag: observed.

## 3. Shader refusal inventory

### 3.1 Counts in the newest run (observe/run.log)

Tag: observed.

- `shader does not translate` (first physical line): 7 (all stage=compute).
- `host pipeline refused`: 4 (all graphics, `0x80070057` "The parameter is incorrect").

### 3.2 The 7 refused compute programs (newest run)

Tag: observed (hashes + reason text from run.log). Reason class per `pipeline/host.rs:605-618` bucket logic: lane mask if reason contains "lane mask"/"lane_mask"; barycentric if contains "barycentric"; else other.

| # | Container hash (16 hex) | Stage | Reason (verbatim) | Reason class | Distinct log files mentioning hash |
|---|---|---|---|---|---|
| 1 | `2da4beb386509b77` | compute | `GFX10 code at 0x4d0: a descriptor neither loaded nor built is not supported` | other | 48 |
| 2 | `90a0692af4320129` | compute | `GFX10 code at 0x14dc: a lane mask read as data is not supported` | lane mask | 45 |
| 3 | `82a2ad6d07417d36` | compute | `GFX10 code at 0x150c: a lane mask read as data is not supported` | lane mask | 48 |
| 4 | `aab1b3c7248ee5de` | compute | `GFX10 code at 0x140: a descriptor neither loaded nor built is not supported` | other | 48 |
| 5 | `5dc3b25986622949` | compute | `GFX10 code at 0x7e8: a whole-wave section step the simulation does not follow is not supported` | other | 47 |
| 6 | `6f225b641c5b0708` | compute | `GFX10 code at 0x7f8: a whole-wave section step the simulation does not follow is not supported` | other | 47 |
| 7 | `926c46bab3b86bd6` | compute | `GFX10 code at 0x4258: a whole-wave section step the simulation does not follow is not supported` | other | 4 |

Totals: lane mask 2, barycentric 0, other 5. Tag: observed (no barycentric refusal among the 7 in this run; barycentric bucket exists in code but did not fire here — inference).

Frequency within the newest run: each of the 7 appears exactly once (all `cached=true`, logged once per process). Tag: observed.

Note: additional refused-compute reason phrases exist across other runs/logs (`a register joining a lane mask and data, read as data is not supported`) but the 7 distinct containers in the newest run are as listed. Tag: observed.

### 3.3 Host pipeline refused (graphics) in newest run

4 events, all `0x80070057` "The parameter is incorrect", shaders:

| Vertex hash | Pixel hash | depth_enable |
|---|---|---|
| `2fa687db9a9f04fd` | `98bd9f9ae5f9c7e3` | false |
| `43f2b0cc62562b4c` | `5067d502a1b4ffb4` | false |
| `1df91ec81a678fd0` | `2d0cace65bc05bb2` | true |
| `ae6c164eea5aa84b` | `2d0cace65bc05bb2` | true |

Tag: observed.

### 3.4 VICTORY_SHADER_DIAG

Not enabled in the newest run (`VICTORY_SHADER_DIAG` absent from run.log). Tag: observed (absence). Therefore no `[shader] barycentrics=... refusals lane_mask=... barycentric=... other=...` verdict line exists for this run. Tag: observed.

## 4. Binary / config provenance (newest run)

Tag: observed unless noted.

- `target\diag\victory.exe` exists: last write 2026-11-30 19:02:23, size 8,380,928 bytes. Tag: observed.
- ASCII string search in that binary: all of `VICTORY_DEBUG_NULL_VIEWS`, `VICTORY_GCN_SKIP`, `VICTORY_PLACED_UAV`, `VICTORY_PLACED_NORMAL`, `VICTORY_AMBIENT_FLOOR`, `VICTORY_LIGHT_FORMAT_FLOAT`, `VICTORY_SCREEN_PIPELINES`, `VICTORY_GI_STANDIN_SKIP`, `VICTORY_UI_ALPHA`, `VICTORY_PRESENT_SHADER_COMBINE`, `VICTORY_ROOT_VIEW_CELL_COVER` are present. Tag: observed.
- Newest run (`observe/run.log`, started 2026-11-30 07:16:25) config echoes:
  - `[ui] alpha_mode=premul` (1 occurrence) — observed.
  - `[display] mode=1920x1080 (VICTORY_DISPLAY_MODE)` (1 occurrence) — observed.
  - `VICTORY_GI_STANDIN_SKIP` echo: **absent** (0 occurrences) — observed. (Config file sets it `<unset>`; consistent.)
  - Lighting format: `mode=native effective=42 gate=ok` — observed (i.e. `VICTORY_LIGHT_FORMAT_FLOAT` not active).
  - Loose windows pinned at 256/256 — observed.
  - Ambient: "no ambient role on a dispatched..." line present — observed (consistent with `VICTORY_AMBIENT=constant:0.8`).
- Run.log does not record a binary hash or build id, so tying this specific run to `target\diag\victory.exe` is inference only. Tag: inference.
- The binary's mtime (19:02) is later than run.log's start (07:16) on the same date, so the binary on disk may post-date the run. Tag: observed; implication unknown.

## 5. PNG size signature (capture folders)

Tag: observed (from `observe/`).

- Black captures: **6,121 bytes** at 1080p (65 files of that size in `observe/`); smaller variants down to 68 bytes for tiny surfaces. Observed signature: files named `*-black.png`.
- Full-color captures: **1.58–2.43 MB** (5 files >1 MB in `observe/`, average 2.10 MB). Plan quotes 1.4–2.5 MB; observed range 1.58–2.43 MB. Tag: observed.
- Sanity-check rule for Wave 3: a capture ≈ 6,121 bytes (1080p) or `*-black.png` = black; ≥ ~1.4 MB = full-color. Captures are the composited 2D plane, never proof of the 3D world (MASTER-CONTEXT §10).

## 6. Grep patterns for Wave 3 (tested)

All patterns below were executed against the files named and produced the counts shown. Tag: observed.

### PowerShell Select-String

```
# Observer JSONL baseline
Select-String -Path observe\victory-observe.jsonl -Pattern '^\d+,\d+,'          # data rows
Select-String -Path observe\victory-observe.jsonl -Pattern '^# anomaly'         # 202
Select-String -Path observe\victory-observe.jsonl -Pattern '^# device-removed'  # 1

# crashes.log
Select-String -Path victory-polaris-data\7952987A\crashes.log -Pattern 'host GPU device removed after a submission of \d+ lists'   # 12
Select-String -Path victory-polaris-data\7952987A\crashes.log -Pattern 'host command list did not close'                            # 8
Select-String -Path victory-polaris-data\7952987A\crashes.log -Pattern '0x8007000E'                                                   # 4
Select-String -Path victory-polaris-data\7952987A\crashes.log -Pattern 'amdxc64\.dll'                                                 # 28 (stack frames)
Select-String -Path victory-polaris-data\7952987A\crashes.log -Pattern '0x887A0006'                                                   # 11

# run.log refusal / provenance
Select-String -Path observe\run.log -Pattern 'shader does not translate'        # 7 (first physical line)
Select-String -Path observe\run.log -Pattern 'host pipeline refused'            # 4
Select-String -Path observe\run.log -Pattern '\[ui\] alpha_mode='              # 1
Select-String -Path observe\run.log -Pattern '\[display\] mode='                # 1
Select-String -Path observe\run.log -Pattern 'VICTORY_GI_STANDIN_SKIP'          # 0
Select-String -Path observe\run.log -Pattern 'loose windows:'                   # 277
Select-String -Path observe\run.log -Pattern 'root-view sink pool spent'        # 6461
Select-String -Path observe\run.log -Pattern 'a program the host.s GCN compiler crashes on \(VICTORY_GCN_SKIP\)'   # 0 (none yet)

# refusal bucketing (VICTORY_SHADER_DIAG must be on to populate counts)
Select-String -Path observe\run.log -Pattern 'refusals lane_mask=|lane mask read as data|register joining a lane mask'   # lane-mask class
Select-String -Path observe\run.log -Pattern 'barycentric'                                                                # barycentric class (0 in this run)
```

### rg equivalents (tested syntax, run from tools root)

```
rg -n 'host GPU device removed after a submission of \d+ lists' victory-polaris-data/7952987A/crashes.log
rg -n 'host command list did not close' victory-polaris-data/7952987A/crashes.log
rg -n '0x8007000E' victory-polaris-data/7952987A/crashes.log
rg -n 'amdxc64\.dll' victory-polaris-data/7952987A/crashes.log
rg -n 'shader does not translate' observe/run.log
rg -n 'host pipeline refused' observe/run.log
rg -n '\[ui\] alpha_mode=' observe/run.log
rg -n '\[display\] mode=' observe/run.log
rg -n 'loose windows:' observe/run.log
rg -c '^# anomaly' observe/victory-observe.jsonl
```

Multi-line note: `shader does not translate` entries span 4 physical lines (hash on line 2, error on line 3). Wave 3 should grep the first line then read the following 3 lines, or use `rg -U 'shader does not translate;\n.*hash=([0-9a-f]{16})\n.*error=(.*)'`.

## 7. Summary of key facts for downstream roles

- Baseline (run A): boot 1 sample @1.2 fps/0 draws; splash 952 samples @31.1 fps/4.4 draws; gameplay 334 samples @1.5 fps/2,249 draws (max 4,699); 0 removals in JSONL; crash at t=1480 after 6-list submission, 0x887A0006. Tag: observed.
- Run B (45 min): 997 gameplay samples, 0 crashes, 823 anomalies, verdict WORKABLE, timedOut. Tag: observed.
- Crash pattern: 6 of 12 removal events after exactly 25 lists. Tag: observed.
- 7 refused compute programs: 2 lane-mask, 0 barycentric, 5 other. Tag: observed.
- GCN_SKIP candidate hash: none identifiable (unknown).
- Binary on disk contains all switches; newest run echoes premul alpha + 1920x1080, no GI stand-in skip, native lighting format. Tag: observed (echoes) / inference (binding to binary).

## 8. Caveats

- `crashes.log` on disk is 158 lines vs the 186 cited in MASTER-CONTEXT/plan; counts above are from the on-disk file. Tag: observed.
- Run.log predates the on-disk binary by ~12 hours (same date); provenance binding is inference only. Tag: inference.
- No `VICTORY_SHADER_DIAG` in the newest run, so refusal bucket totals for this run are derived by classifying the 7 reason strings manually, not from the `[shader] ... refusals ...` line. Tag: inference.
}