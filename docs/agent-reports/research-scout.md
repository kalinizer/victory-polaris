# research-scout report

Role: read-only `research-scout` (Wave 0). Repo: `victory-polaris`, branch `polaris`, HEAD `59c1464` (docs commit; code HEAD effectively `803bb5e`+). Date of scout: 2026-11-30. No file modifications except this report; no game launch, no commits.

## §8 blocklist restated (do not port / already known)

Per MASTER-CONTEXT.md §8 and plan v2 §E, the following are explicitly rejected or already-known and are NOT re-reported unless a *measured* result on RX 580-class hardware exists:

- WAMD five switches + XMEM `VICTORY_BVH_SIZES_WAIT` — RT-only, 0/74 repos contain them.
- OOM-retry port (LoverCatys) — wrong failure site (retries list creation; our failures are at `Close()/Reset()` of existing lists, `host.rs:2285,2499-2533`); would need ~15 structures the target lacks.
- `VICTORY_ROOT_VIEW_WINDOWS=512` (and anything above 256) — locally refuted: device failure at ~553 MiB.
- `VICTORY_SHOW_AFTER` — large `PendingListFlip` subsystem, README do-not-port, quality trade (grey frames).
- VI skip lists / `VICTORY_LATE_WAIT` — froze at 3.5 min with device removal.
- `VICTORY_BARRIER_TEST` — diagnostics only; PR334 canonical buffer-state tracking already in target (`indirect.rs:239,247`).
- `VICTORY_TEXTURE_VIEW_SWEEP` — docs only, no code.
- Wave32-host / paired-wave64 / RDNA1 / hardware-mesh / DLSS / Proton / Apple / DXR fixes — wrong hardware or lineage.
- `VICTORY_HOIST_CLAMPS` — no-op in this branch.
- Texture budget gate — deliberately removed (`dbe60ff`): refused a texture the world needed.
- VI-Legacy siblings `VICTORY_LAZY_PRELUDE`, `VICTORY_EXACT_UAV_WRITES`, `VICTORY_ROOT_UAV_MB`, `VICTORY_OOM_ABORT`, `VICTORY_RAM_GATE=local`, `VICTORY_HEAP_GUARD` — already known; only report if a *measured* result on RX 580-class hardware exists. (VI-Legacy measured envelope on RX 580: 25,005 cached shaders, 2.66–3.21 FPS median, 0 GPU TDRs — recorded; no new measured data found in this scout.)

Also not re-run: the 74-repo fork landscape audit (MASTER-CONTEXT §7) and the refused-list / crash inventories owned by `log-forensics`.

## Scope of search

Searched only for the four task targets:
(a) HDR tonemap/exposure pipeline starvation or refused-compute-program recoveries on FL 12_0 hosts;
(b) WDDM L0 shared-memory pressure mitigations valid at `Close()/Reset()` of command lists;
(c) nondeterministic `0x887A0006` on Polaris with no DRED breadcrumbs;
(d) `v_permlanex16` lowering alternatives that do not conflict with the live-join fix.

Sources checked: GitHub commit search (date filters `>2026-11-28`), code search across `crates/victory-shader` and `crates/victory-gpu`, recent commits of the VIctory-family forks updated after 2026-11-28 (Xyqc/XyVI, zocram4cc/victory-linux-perf, NitricAcidDev/VIctory-Omega-Fork, Goatundertale-sys/VIctory-Polaris, Ri4x/victory-polaris, bymsec/victory-rx580, real69xaros/victory-lowend-guide, edsuuu/VI-BR-PORT, readmet3xt-lab/foxhound), upstream `Marvisak/VIctory` and `yoraudev/VIctory`, `LoverCatys/ruff-lab`, and Belobug-line forks (`grosterr/VIctory-Belobug-AMD`). Web search for VIctory/Polaris post-2026-11-28 work. No new repos beyond those already in the 74-audit set were found to contain relevant code.

## Candidate table

| # | Source (repo / commit) | Date | Target | Summary of work | Applicability to polaris | Conflict with live-join fix | Cache-key impact | Verdict |
|---|---|---|---|---|---|---|---|---|
| 1 | `Xyqc/XyVI` @ `90c9276` "Lane masks in high operand words detected" | 2026-11-30 | (a)/(d) refused-compute lane-mask bucket | `lower.rs::reads_mask_as_data`: a scalar pair can hold a number in its low word and a tracked lane mask in its high word; the base code only checked the base register, so the mask was lowered as data. Fix checks every dword of the pair (`(0..dwords)`). | High — directly addresses the "a lane mask read as data" refusal class that populates the lane-mask bucket; portable (no platform gates; same pre-fix code exists in upstream/main NVIDIA tree). | Low (inference) — change is confined to `reads_mask_as_data` in `lower.rs`; live-join fix (`ea4953a`/`0eeca5b`) lives in the same file but in different functions (mask joins at uniform joins). No textual overlap in the diff. Must be verified by build/test before porting. | Yes — `crates/victory-shader/src/emit/**` change invalidates the 25,985-container cache; needs orchestrator-approved re-warm window. | Candidate (proposal-only; verify with `git grep`/build first). |
| 2 | `grosterr/VIctory-Belobug-AMD` (Belobug line) wave.rs permlane16 modeling | 2026-11-24 (external, not yet ported) | (d) v_permlanex16/permlane16 lowering | Unifies `v_permlane16_b32` and `v_permlanex16_b32` under whole-wave modeling with condition `exec == all \|\| v.opsel & 1 != 0` (the `fi`/opsel-bit-0 case, which reads inactive lanes too) and routes results through `moved(...)` for lane provenance. Our own attempt (`a6fb545`) only guarded `exec == all` and did not use `moved`; it was reverted (`e2240aa`). | Medium — the `fi` case is precisely the gap the reverted attempt missed; explains why a wave reduction reading a row total left the value unknown and was refused. | Low (inference) — confined to `wave.rs`; live-join fix is in `lower.rs`. No overlap. | Yes — `emit/**` change. | Candidate alternative to the reverted modeling; needs a measured A/B on Polaris before any claim. |
| 3 | `Xyqc/XyVI` CONTINUATION Addenda 32/35 (docs only) | 2026-11-30 | (a)/(d) refused-compute inventory | Extracted containers for 2 refused compute programs; classified 208 refusals as 198 non-programs + 10 real translation gaps; identified "LDS last resort" recovering 3 refused computes (speckled face, foliage). | Informational only — no code change shipped; gives target hashes for `VICTORY_GCN_SKIP`/translator work. | n/a (docs) | n/a | Not a fix; feed to `refusal-triage`/`log-forensics`. |
| 4 | `LoverCatys/ruff-lab` Wave 13 @ `92c5eb2` "async bury off relay" | 2026-11-28 | (b) | Releases retired COM objects on a separate thread so WDDM `Release` calls do not hold `line.settling = true` and stall `relay_wait`. | Low — off-thread COM release reduces relay stalls but does not address the `Close()/Reset()` site of existing command lists where our OOMs occur (`host.rs:2285,2499-2533`). Wrong failure site per §8. | n/a | n/a | Reject (wrong failure site); not counted. |
| 5 | `NitricAcidDev/VIctory-Omega-Fork` launcher exposure of `VICTORY_LOOPS_WAVE=2` | 2026-11-30 | (a) | Extends the "loops closed by each host wave together" fix from console wave64 compute programs to all compute programs (1,304 take the form, 28 keep old). NVIDIA 32-lane host focus. | Low — targets 32-lane NVIDIA hosts and the water-tile blocky-square class; our host is 64-lane-minimum Polaris. No code change in the commit (launcher/docs only); the underlying switch is not present in our tree and would be a translator change with its own cache. | Unknown — not assessed against live-join; conceptually a loop-modeling change in `emit/**`. | Yes if ported. | Not applicable to Polaris lineage; decline. |
| 6 | `zocram4cc/victory-linux-perf` @ `116d1f8` "idle sweep no longer runs the card empty" | 2026-11-30 | (c) adjacent | Changes the 1.5 s settle so the host-object sweep no longer empties the card; measured 214→71 frames ≥50 ms in 5 min, no device lost. Linux/unified-memory focused. | Low — improves frame-time hitching but does not address the nondeterministic `0x887A0006` at 25 lists on Polaris; different platform (Linux/RADV) and memory model. | n/a | n/a | Decline (platform/hardware mismatch; not a removal fix). |

## Verdicts by target

- (a) HDR tonemap/exposure pipeline starvation / refused-compute recovery on FL 12_0 hosts: **no genuinely new external recovery found.** The only actionable translator work is candidate #1 (lane-mask high-word fix) which addresses the lane-mask refusal class, not the tonemap program directly. Whether the tonemap/exposure program is among the refused compute programs remains the `refusal-triage` question; no external fix answers it. Tag: observed (search exhausted for the stated terms); inference (candidate #1 may indirectly help if the tonemap program is lane-mask-limited).
- (b) WDDM L0 shared-memory pressure at `Close()/Reset()`: **no new work addressing that site.** LoverCatys Wave 13 (#4) releases COM objects off the relay thread but does not move mitigation to the `Close()/Reset()` site; the LoverCatys port remains rejected for the wrong failure site. Tag: observed.
- (c) Nondeterministic `0x887A0006` on Polaris with no DRED breadcrumbs: **no new external fix found.** The `diag-gaps` candidate (record `GetDeviceRemovedReason` + last-submit breadcrumb) remains the only path to settle the 25-list pattern. Tag: observed.
- (d) `v_permlanex16` lowering alternatives not conflicting with live-join: **one concrete alternative found** — the Belobug-line modeling (#2) with the `fi`/opsel-bit-0 condition and `moved` tracking, which directly fills the gap that caused our attempt to be reverted. Candidate #1 (lane-mask high-word fix) is adjacent and also touches the refusal path. Both are translator changes under `emit/**` and therefore carry the cache re-warm cost. Tag: inference (compatibility with live-join fix assessed by file/function separation, not by build).

## "No new actionable work" partial verdict

For (b) and (c) the verdict is a clean **none** — no new external work matches. For (a) and (d) there are two candidate translator changes (#1, #2) that are genuinely new relative to our tree and do not appear to conflict with the live-join fix, but both are proposal-only, cache-costly, and unmeasured on RX 580-class hardware. They should be treated as inputs to `refusal-triage` and an orchestrator-approved re-warm window, not as ready-to-port fixes. No candidate is claimed to work; none has a measured result on RX 580-class hardware.

## Tagging summary

- Observed facts: search coverage and absence of new WDDM `Close()/Reset()` work or new Polaris `0x887A0006` fixes; presence of candidate #1 commit and its diff; presence of Belobug `fi` condition; VI-Legacy measured envelope.
- Inferences: compatibility of #1/#2 with the live-join fix (by file/function separation, not build-verified); that candidate #1 may help the lane-mask refusal class; that #2 fills the gap in the reverted attempt.
- Unknowns: whether either candidate reduces refusals or changes the visual output on Polaris; whether the tonemap/exposure program is lane-mask-limited; any measured result on RX 580-class hardware for #1/#2.