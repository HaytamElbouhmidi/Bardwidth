# Visual meter recognition findings

Version 0.19.0 development record

Haytam Elbouhmidi, Mechanical Engineer

## Demonstrated static behavior

The revised visual detector recognizes the original Hades low-health image `1145360-0` and split-boss image `1145360-5` through both the original-image entry path and a 384 × 216 px Triangle sample. The complete 54-image component replay preserves all 35 Abstain controls and produces no wrong visual scene assignments. These are inspected development fixtures with their original bytes and labels. They are not a fresh holdout or a measurement of the full OCR and scene-arbitration pipeline. The exact input, source and binary hashes are retained in [visual-native-0.19.0.json](visual-native-0.19.0.json).

| Static component result | Native sample | Original-image input |
| --- | ---: | ---: |
| Hades LowHealth recovery | 1 / 1 | 1 / 1 |
| Hades split Boss recovery | 1 / 1 | 1 / 1 |
| False triggers on controls | 0 / 35 | 0 / 35 |
| Wrong scene assignments | 0 / 54 | 0 / 54 |

The native visual sample increases from 192 × 108 px to 384 × 216 px, while the detector retains support for smaller input frames. The local low-health rule requires a framed, depleted player-like meter together with a surrounding red warning. It rejects a low fill by itself. The paired-boss rule requires two aligned, similarly sized meters with separate name-like labels and a centered HUD arrangement. It supports a dim inactive label and a narrow antialiased fill-tip cap while retaining the frame and empty-track requirements. These checks are implemented in [auto_cues.rs](../../src/auto_cues.rs) and [health.rs](../../src/auto_cues/health.rs).

The static component still abstains on the three original Combat images and the Hollow Knight boss image without a meter or banner. A single crowded action scene does not establish a health change. The original Dota control `570-1` also contains opposing colored bars and an attack effect, so those features alone cannot become a reliable Combat trigger. The original labels remain unchanged.

## Native-sample timing scope

The 54-image replay overlapped the end of a separate OCR research compilation. Its per-row timing observations are retained but explicitly excluded from performance claims. A preceding isolated diagnostic on the Hades split-boss sample used the same recorded visual binary, 31 repetitions, and no concurrent local build or inference work. It excludes decoding, resizing, native capture, OCR, scene arbitration and the application event loop. It is not a whole-application release benchmark.

| Isolated operation on one 384 × 216 px sample | Median | Nearest-rank p95 | Maximum |
| --- | ---: | ---: | ---: |
| Static visual detector | 0.307 ms | 2.175 ms | 3.050 ms |
| Temporal meter tracker | 0.311 ms | 3.411 ms | 3.740 ms |

The harness compiled the visual source at optimization level 3 against cached application image dependencies. Those dependencies were not rebuilt as an optimized release. The execution host is shared. The recorded temporal source predates the subsequent Gold meter family, which leaves the static detector and low-health module unchanged. The hashes and unrounded observations in the [component record](visual-native-0.19.0.json) identify the measured snapshot.

## Temporal combat implementation

The [temporal tracker](../../src/auto_cues/combat.rs) extracts compact framed red, green or gold meters from the game area. It requires a unique meter identity with consistent normalized geometry and fill color across fresh observations. It supports two evidence paths.

| Evidence path | Requirement | Confirmation |
| --- | --- | --- |
| Repeated loss | Two separate decreases, each at least two native sample pixels and 30 thousandths of the full meter, totaling at least 100 thousandths | The second qualifying loss |
| One material loss | A decrease of at least two native sample pixels and 100 thousandths of the full meter | A later fresh observation of the same intact meter without healing |

The 100-thousandths threshold means 10 percentage points of the full meter. The tracker compares the original pixel-count fractions by integer cross multiplication, so ratio rounding cannot reject an exact two-pixel loss or turn a one-pixel change into damage. The one-loss path still requires at least three observations: a baseline, a damage sample and a later confirming sample.

A confirmation holds for at most 750 ms while the meter remains observable. The event is consumed. An unchanged depleted meter cannot renew or recreate that hold. A later genuine damage event can produce new evidence. When older evidence expires, the previous fresh meter remains the comparison baseline so a new loss on that expiry sample is not discarded.

Fresh samples must be at least 100 ms apart and no more than 1,000 ms apart. Accumulated losses expire after 2 s. A missing or ambiguous identity, healing beyond the small rounding allowance, a discontinuous change, an excessive gap, a geometry change, a genre change, or an explicit reset breaks the sequence. Outer player/resource HUD regions are excluded. The caller clears the tracker when the capture source, its content epoch, capture availability, or applicable application mode changes.

Verified material damage supplies direct combat evidence. The coarse whole-frame motion classifier does not gate this rule. A stationary camera can show repeated attacks and damage while its global motion result remains Low. Movement, colored bars and attack effects alone still cannot produce a Combat decision.

## Scoped regression verification

The final standalone visual harness passes **30 tests**, including static low-health and paired-boss checks, extraction geometry, quantization and temporal controls. It compiles the production visual modules with cached application image dependencies, equivalent enum values and the actual cue constants. The exact source, harness, binary and log hashes are retained in [combat-video-development-0.19.0.json](combat-video-development-0.19.0.json). This component harness does not replace the integrated v0.19.0 application gate.

The temporal regressions cover repeated damage, one confirmed material loss, unchanged meters, animated scenery, one-frame fill flicker, healing, quantization jitter, repeated timestamps, missing identities, expired observations, source reset, ambiguous identity, displaced or resized meters, unsupported genres and unsupported gauge colors. They verify that a consumed event remains inactive after its hold expires and that new damage at the evidence-window boundary remains detectable. Extraction controls reject a wide or unrelated color gap and a bright region without the intact meter rails.

Earlier 21, 24 and 26-test snapshots remain in the record. They identify the source state for each intermediate replay rather than being presented as tests of the final policy.

## Genuine successive-frame investigation

The final component replay demonstrates a positive Combat sequence in the official Dota 2 Lich Chain Frost ability video. The investigation also retains genuine misses and unsuitable sources. Across all development snapshots, the record contains 11 replays and 354 frame observations from 99 distinct sampled source frames. Repeated runs of the same source are development comparisons, not independent examples or an accuracy denominator.

| Official source | Inspected source interval | Outcome |
| --- | --- | --- |
| [Hades II v1.0 Showcase](https://store.steampowered.com/app/1145350/) | 30.000–38.933 s | Promotional combat without the regular HUD, followed by dialogue and art. No supported meter sequence was established, so no machine replay was claimed. |
| [Risk of Rain 2, 1.0 Core](https://store.steampowered.com/app/632360/) | 30.013–38.956 s | Two earlier snapshots replay the same 34 original frames at approximately 267 ms intervals. Both produce no Combat decision. Sampling and identity ambiguity remain explicit. |
| [Dota 2, The Greeviling](https://store.steampowered.com/app/570/) | 21–42 s selected | Inspected original keyframes show a cinematic without a gameplay HUD. No machine combat replay was performed. |
| [Dota 2, Axe Counter Helix](https://www.dota2.com/hero/axe) | 0–6.25 s | The final replay observes 26 genuine frames at 250 ms intervals and produces no Combat decision. Modest measured losses and unstable meter geometry leave this real combat example unresolved. |
| [Dota 2, Lich Chain Frost](https://www.dota2.com/hero/lich) | 0–9.5 s | The final replay observes 39 genuine frames at 250 ms intervals and produces 3 positive observations from one confirmed damage event. Exact positive times are 3.75 s, 4.00 s, 4.25 s. |

The contiguous trailer fragments were selected before inspecting their frames or predictions. The ability demonstrations were subsequently chosen because they visibly show continuous combat and health meters. Gold support followed inspection of Risk of Rain 2. The later extraction and confirmation repairs followed inspection of Lich. These are inspected development examples, not untouched holdouts. Original media bytes and source labels remain unchanged. Raw publisher media are not redistributed in the repository.

The official ability assets and public metadata are recorded with full source URLs and SHA256 hashes in the development record. The original Dota videos are 1,920 × 1,080 px at 60 frames per second. The replay uses every fifteenth decoded source frame, preserving its presentation timestamp. It reads the exact 384 × 216 px RGB Triangle samples produced from those original frames. Each cached native image is hash-verified against the earlier replay record.

The production tracker is unchanged in the harness. A read-only accessor is appended to expose the already-observed bar histories. The earlier replay copied the production `Motion` implementation exactly and recorded its 64 × 36 px grayscale Triangle observations. The final replay preserves those values as context without gating explicit damage. Moba is supplied for the Dota examples and ActionRpg for Risk of Rain 2. Native capture, automatic genre selection, scene arbitration, audio behavior and the application event loop are outside this component replay.

## Chain Frost recovery

The intact enemy meter at normalized viewport bounds `[651, 263, 705, 273]` reads 952 thousandths full before the attack. At 3.5 s it falls to 809 thousandths, a loss of 143 thousandths or 14.3 percentage points of the full meter. That loss exceeds two sample pixels. Its full bounds stay unchanged, and the same 809-thousandths fill remains visible through 5.0 s.

| Source time | Meter fill | Recorded global motion | Combat result |
| --- | ---: | --- | --- |
| 3.25 s | 952 / 1,000 | Low | Not active |
| 3.50 s | 809 / 1,000 | Low | Not active |
| 3.75 s | 809 / 1,000 | Low | Confirmed |
| 4.00 s | 809 / 1,000 | Low | Confirmed |
| 4.25 s | 809 / 1,000 | Low | Confirmed |
| 4.50 s | 809 / 1,000 | Low | Not active |
| 5.00 s | 809 / 1,000 | Low | Not active |

The subsequent fresh sample confirms the material loss. Stable depletion does not extend the 750 ms hold. The production global motion trace remains Low throughout this recovered interval, which demonstrates why whole-frame motion could not be a prerequisite for direct damage evidence. The replay retains all later observations, including missing or ambiguous identities, instead of assuming that a meter remains trackable after it disappears.

Two parallel controls use the same final native samples. One resets the tracker before every frame. The other gives every frame the same timestamp. Both produce zero Combat decisions across all 65 final ability-video observations. They verify the need for usable history and fresh observations. They are deliberate temporal controls, not additional gameplay examples.

## Failed hypotheses and extraction repairs

### Risk of Rain 2

The longest stable candidate appears at source times 35.619, 35.886, 36.153 and 36.420 s. Its measured fill alternates between 900 and 894 thousandths as its apparent width changes by one sample pixel. Visual review identifies it as a colored background rail in the item-showcase shot, not an enemy meter. It produces no qualifying loss. This false meter candidate shows why geometry alone is insufficient.

A nearby candidate initially reads 928 thousandths at 37.487 s, then 1000 as its apparent full width shrinks. An exact native-pixel trace identifies a partial-track extraction defect. A short colored antialias transition and a tinted empty track can make a meter appear to end near its fill boundary. The bounded repair allows at most two intermediate pixels that connect the fill to a uniform, substantially darker track. It retains the existing frame, unique identity and temporal requirements.

With that extraction repair, the candidate at 37.487, 37.754 and 38.021 s reads 928, 800 and 733 thousandths, with normalized widths of 37, 39 and 39 thousandths of the viewport. The apparent decrease is larger than the evidence in the original image rows. Those rows contain approximately 46 of 54, 44 of 54 and 40 of 53 colored pixels, about 85, 81 and 75 percent. The first native span is underestimated, and the final image includes a colored transition during a bright attack effect. The visible change is near the material-loss boundary and does not clearly establish two native pixels of damage. This marginal observation did not justify weaker loss or identity thresholds.

At 38.021 s, another candidate reads 400 thousandths but has no preceding matched identity and disappears at the next sample. A possible earlier full candidate is displaced by 198 thousandths of screen width over about 0.534 s. Another meter moves only about 20 thousandths during a neighboring interval. The excerpt does not establish a common camera translation that can safely reconnect these observations. No broad translation rule was added.

### Axe and Lich

The original motion-gated tracker misses both official ability demonstrations. Production Motion reaches Low at 2.5 s despite visible attacks. Forcing the old motion flag true in a separate diagnostic still produces no Combat decisions, so global motion was not the only defect. The Axe example has modest measured losses and remains unresolved under the final material-loss requirements.

Lich has substantial visible damage. Initial extraction repeatedly shortens the measured full span during the damage animation, breaking the meter identity. A neutral damage trail is accepted only when its full rectangle has distinct top and bottom borders and connects to the dark track. This repair recovers some spans, but a later independent review finds an additional candidate-order defect.

At native frame 24, row 58, the fill ends at x = 263 px. The first dark candidate is only one pixel long because the next darker pixel exceeds the uniform-track color bound relative to that first edge pixel. The already-allowed next candidate begins at x = 264 px and reaches x = 271 px, passing the existing frame checks. Returning the first candidate truncated a 21-pixel meter to 14 pixels. The repair considers all candidates within the same bounded offset search and chooses the farther valid connected track. A separate one-pixel neutral cap followed by one blended transition is handled within that same bounded search. No width extrapolation or relaxed identity match is introduced.

After these extraction repairs, the actual 14.3-point loss persists across several fresh, intact meter observations. Requiring a second distinct hit still misses this clearly active combat interval. The final policy therefore adds one material loss plus later confirmation while preserving the existing two-hit path. Consuming the confirmed event prevents unchanged depletion from becoming a permanent Combat signal. The exact-pixel diagnosis, intermediate replays and final-policy outcomes remain separate in the evidence record.

## Remaining evidence boundary

The static low-health and split-boss recoveries are supported by the original-image and native-sample checks. The temporal tracker now has synthetic adversarial regressions and one demonstrated positive sequence from a continuous official ability video. Axe remains a genuine combat miss, Risk of Rain 2 remains ambiguous, and the original static Combat and barless Hollow Knight boss misses remain visible. These limits are not reclassified as passed controls.

The targeted video result establishes that verified damage can activate the production component across genuine successive frames, including a stationary-camera interval. It does not establish broad combat accuracy, support for every health HUD, or positive live-application coverage. Final application testing and release validation are recorded separately.
