# refusal-triage report (Wave 0)

Role: `refusal-triage`. Read-only. Repo: `victory-polaris`. No source modified, no game launched, no commits.

Evidence rule (MASTER-CONTEXT §11): every conclusion tagged `observed` / `inference` / `unknown`.

## 0. Central verdict

**The exposure/tonemap chain is NOT blocked by the 7 refused compute programs.** None of the 7 is a tonemap, exposure, HDR→SDR conversion, or screen-probe resolve program. The tonemap/exposure programs that the lit-HDR→screen chain depends on (`postfx_aces` bake LUT computes, `PS_ToneMap`, `LocalExposure` passes, and the ambient stand-in's trigger `CS_ScreenProbes_TemporalResolve`) all translate and are not in the refused set (observed: their container hashes do not appear among the 7 refusal hashes; verified by mapping every refused hash to its effect/technique/pass name via `victory shader-info --effects`).

Consequence: a translator fix for these 7 would not restore exposure. The "lit target non-zero, screen poorly exposed/blown highlights" symptom (README status, MASTER-CONTEXT §5.1) is not explained by these refusals. The exposure lever remains the non-translator matrix cells: `VICTORY_SCREEN_PIPELINES`, `VICTORY_LIGHT_FORMAT_FLOAT`, ambient share-vs-constant and `AMBIENT_FLOOR`, and the starved one-shot lighting tables (MASTER-CONTEXT §10, plan v2 §E cells L1–L5). Tag: inference.

No (a) tonemap-critical fix candidate exists among the 7. Tag: observed (from name mapping).

## 1. Method

1. Took the 7-refusal table from `docs/agent-reports/log-forensics.md` §3.2 (observed: 7 distinct container hashes, all `stage="compute"`, `cached=true`, each appearing once in `observe/run.log`).
2. Cross-referenced each hash against `E:\gtaxbox\shaders.rpf` using `victory shader-info --effects` (output captured to `E:\gtaxbox-tools\shader-info-effects.txt`), which maps a container's BLAKE3 prefix to `effect:technique pass N: ... CS_..._Wrapped <hash>`. This gave the human-readable program name for all 7 (observed).
3. Checked refusal reason text per `pipeline.rs:706` ("shader does not translate; its pipelines' draws are dropped", `error=` field) and bucketed by `pipeline/host.rs:605-618` (`note_refusal`: "lane mask"/"lane_mask" → lane-mask; "barycentric" → barycentric; else → other). Tag: observed (reason strings from run.log).
4. Cross-checked against the ambient stand-in's triggers (`ambient.rs:57-68`: `CS_ScreenProbes_TemporalResolve` = Resolve, `CS_CacheScreenSpaceRadiance` = Radiance, `CS_AccumulateLocalLightInscatteringVolume` = Air) and the GI skip list (`draw.rs:3316-3327`, 10 ScreenProbes hashes). None of the 7 is in either set (observed).
5. Cross-checked tonemap/exposure-related containers in the pack: grepped `shader-info-effects.txt` for "Tonemap"/"Exposure" and collected their compute hashes (`56a4ccd7485ca6c1`, `9cf35ba02ea589f6`, plus pixel `PS_ToneMap`/`PS_SimpleTonemap`/`PS_CalculateExposure` etc.). None of those hashes appears in the refused set (observed: 0 hits in `observe/run.log`).

## 2. The 7 refused compute programs — classification

Tag for all rows: observed (hashes, reasons, names); reason class observed (bucket logic); feed/role inference from the effect/technique name.

| # | Container hash | Effect / technique / pass name | Refusal reason (verbatim, from run.log) | Reason class (host.rs:605-618) | Feeds | Verdict |
|---|---|---|---|---|---|---|
| 1 | `2da4beb386509b77` | `alphaResolve` / `AlphaTransmissionPrefilterMip` / `CS_AlphaTransmissionPrefilterMip` | `GFX10 code at 0x4d0: a descriptor neither loaded nor built is not supported` | other | Alpha (glass/transmission) prefilter mip — transmission/glass rendering | (c) cosmetic/dormant |
| 2 | `90a0692af4320129` | `bvh_skinning` / `CSComputeSkinningPedBlendShapesVelocity` | `GFX10 code at 0x14dc: a lane mask read as data is not supported` | lane mask | Ped (character) blend-shape skinning velocity | (c) cosmetic/dormant |
| 3 | `82a2ad6d07417d36` | `bvh_skinning` / `CSComputeSkinningPedBlendShapesSecMotionVelocity` | `GFX10 code at 0x150c: a lane mask read as data is not supported` | lane mask | Ped blend-shape secondary motion velocity | (c) cosmetic/dormant |
| 4 | `aab1b3c7248ee5de` | `indirect_light_probes` / `CS_Alpha_Schedule` | `GFX10 code at 0x140: a descriptor neither loaded nor built is not supported` | other | Indirect light probe alpha scheduling (transparent/alpha indirect lighting) | (b) GI-standin-only (diffuse resolve covered by ambient stand-in; alpha scheduling is a quality nicety) |
| 5 | `5dc3b25986622949` | `water_shading` / `CS_TransmissionVolumetrics_Tiled` | `GFX10 code at 0x7e8: a whole-wave section step the simulation does not follow is not supported` | other | Water volumetric transmission (tiled) | (c) cosmetic/dormant |
| 6 | `6f225b641c5b0708` | `water_shading` / `CS_TransmissionVolumetrics_Tiled_LocalLights` | `GFX10 code at 0x7f8: a whole-wave section step the simulation does not follow is not supported` | other | Water volumetric transmission with local lights | (c) cosmetic/dormant |
| 7 | `926c46bab3b86bd6` | `water_shading` / `CS_TransmissionVolumetricsSubmerged` | `GFX10 code at 0x4258: a whole-wave section step the simulation does not follow is not supported` | other | Submerged water volumetrics | (c) cosmetic/dormant |

Totals for the 7: lane mask 2, barycentric 0, other 5. Tag: observed (matches log-forensics §3.2).

## 3. Cross-reference with the lit-HDR→screen chain

- The ambient stand-in triggers on `CS_ScreenProbes_TemporalResolve` (Resolve) and `CS_CacheScreenSpaceRadiance` (Radiance) (`ambient.rs:57-68`). Neither hash is in the 7 (observed: no overlap with the refused set). The stand-in therefore dispatches on programs that do translate.
- The tonemap/exposure programs in the pack (`postfx_aces` bake LUT computes `56a4ccd7485ca6c1`/`9cf35ba02ea589f6`, `PS_ToneMap`, `PS_SimpleTonemap`, `PS_CalculateExposure`/`PS_ResetExposure`/`PS_JustExposure`/`PS_NoExposure`/`PS_SetExposurePrevious`) are not in the refused set (observed: 0 hits in `observe/run.log`).
- Therefore "lit HDR target non-zero, screen poorly exposed" is not caused by any of these 7 being refused. Tag: inference. The refusal of these 7 drops their draws (glass prefilter, ped blend-shape velocity, water volumetrics, alpha scheduling) but leaves the core diffuse-light resolve and tonemap intact.

## 4. Six-class taxonomy with cache-key impact

Cache-key baseline: `shader_cache.rs:16,116,142-143` — the cache is keyed by the translator build fingerprint (`SOURCE_HASH` + encoding + `VICTORY_SHADER_LOOP_LIMIT` + `VICTORY_JOIN_FIX` + `VICTORY_GUARDED_DESCRIPTORS`). Any change under `crates/victory-shader/src/emit/**` invalidates all 25,985 containers and costs a multi-hour re-warm (`README` §"Warm the caches"). Translator fixes need an orchestrator-approved re-warm window.

| Class | Programs (#) | Cache-key impact | Notes |
|---|---|---|---|
| translatable-with-lowering | 4 of 7 (#1 descriptor, #2/#3 lane mask, #5/#6/#7 whole-wave) | **Full re-warm** (hours) — translator change touches `emit/lower.rs`/`resource.rs` | Feasible in principle but each sub-class is independently deferred: lane-mask join fix (`VICTORY_JOIN_FIX`) is cache-keyed and deferred (shader-diag §6.3); guarded descriptors is cache-keyed (plan v2 §C.4); whole-wave section step is the same class as the reverted `v_permlane16` whole-wave modeling (commit `e2240aa` reverted `a6fb545`) |
| reduced-precision | 0 of 7 | New cache entries only (no mass invalidation) | No candidate; wave32→wave64 already applied globally |
| skip | 7 of 7 (already effectively skipped — draws dropped at runtime) | **None** — runtime skip, no translator change | Current behavior; no cost, no visual gain beyond status quo |
| null-output | 0 of 7 (host pipeline refused path binds nothing) | None | Equivalent to skip today; would only matter if a partial output were wanted |
| ambient-stand-in | 1 of 7 (#4 alpha scheduling) | None (runtime, no translator change) | Diffuse resolve already covered by `VICTORY_AMBIENT`; alpha (transparent) indirect lighting remains un-covered, but not exposure-critical |
| upstream-port | 0 of the 7 (but 6 RT-shadow programs in the broader refused set: `17829ac71aab4e8d`, `32ed072b9f845048`, `559d9f0184e15fe3`, `a1b20bc47e3c9597`, `afeea48bbb9913ad`, `e8c962358d862e3f`) | Full re-warm if ported | RT directional/distant shadows need ray tracing hardware; infeasible on Polaris (FL 12_0, no RT). Skip/null-output recommended |

## 5. Recommendation (ranked by expected visual impact vs re-warm cost)

1. **Do not spend a re-warm window on these 7 for exposure.** None is tonemap-critical; exposure is governed by non-translator switches (plan v2 cells L1–L5). Tag: inference.
2. **Water volumetrics (#5, #6, #7)** — highest visual impact among the 7 (water rendering), but the refusal class (whole-wave section step) is the same one whose whole-wave modeling was added then reverted (`a6fb545` → `e2240aa`). Recommend: leave as skip unless a measured lowering is found; cost/benefit poor. Tag: inference.
3. **Ped blend-shape skinning (#2, #3)** — character facial animation; medium impact; lane-mask lowering deferred (wave64 hazards, shader-diag §6.3). Recommend: defer; no re-warm. Tag: inference.
4. **Alpha transmission prefilter (#1)** — glass/transmission quality; low-medium impact; descriptor-tracking gap. Recommend: defer; could be revisited if glass rendering is a priority. Tag: inference.
5. **Indirect light probe alpha scheduling (#4)** — partially covered by ambient stand-in for diffuse; alpha indirect lighting remains. Recommend: classify as ambient-stand-in; no action now. Tag: inference.
6. **RT shadows (broader set, 6 programs)** — infeasible on Polaris (no RT hardware). Recommend: null-output/skip; do not port. Tag: inference (hardware constraint observed: FL 12_0, no RT).

No proposed diff is applied. Any future translator fix for these classes requires an orchestrator-approved re-warm window and a proposal diff with a cache-key impact statement (plan v2 §B.7). Tag: observed (rule).

## 6. What would change this verdict

- If `VICTORY_SHADER_DIAG=1` is run on a current build and the `[shader] barycentrics=... refusals lane_mask=... barycentric=... other=...` line shows a barycentric refusal among tonemap/exposure-adjacent programs, re-triage. Tag: unknown (no such run exists; VICTORY_SHADER_DIAG was off in observe/run.log).
- If a future log shows a refused compute program whose `shader-info --effects` name contains "Tonemap"/"Exposure"/"Resolve"/"Radiance"/"ScreenProbes", reclassify as tonemap-critical. Tag: unknown.
- If the ambient stand-in is disabled (`VICTORY_AMBIENT=off`) and exposure collapses, that confirms the resolve path is the exposure driver and reinforces that these 7 are not it. Tag: inference.

## 7. Inputs / artifacts

- Refusal table: `docs/agent-reports/log-forensics.md` §3.2 (observed).
- Name mapping: `E:\gtaxbox-tools\shader-info-effects.txt` (generated this session via `victory shader-info --effects E:\gtaxbox\shaders.rpf`), cross-referenced by container BLAKE3 prefix.
- Repo anchors: `crates/victory-gpu/src/pipeline.rs:144,706`; `crates/victory-gpu/src/pipeline/host.rs:585-624,960-1087`; `crates/victory-gpu/src/ambient.rs:57-68`; `crates/victory-gpu/src/draw.rs:3316-3327`; `crates/victory-gpu/src/shader_cache.rs:16,116,142-143`.
- README §3 refusal-reason list; plan v2 §D role card `refusal-triage`.

No source files were modified. No game was launched. No commits made.
