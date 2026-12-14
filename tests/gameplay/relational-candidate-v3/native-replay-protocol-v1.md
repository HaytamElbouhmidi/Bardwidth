# Bardwidth 0.20.0 relational candidate native replay

Protocol version 1  
Author: Haytam Elbouhmidi, Mechanical Engineer

## Purpose and current status

This is a development accuracy experiment for relational OCR candidate revision 3. It compares that frozen candidate with the separate c24 development baseline on exactly the same 265 public original images. It does not select a release, change a production model or establish live Reader behavior.

The candidate's isolated release build and all 11 focused recorded-line tests passed. No original-image candidate replay or asynchronous Reader test has run at this protocol's freeze. The native workflow will rebuild the candidate, rerun those exact 11 tests and then execute the complete image replay.

The historical `README.md` and source-freeze records in this directory remain byte-exact. Their statements about tests not yet executed describe the time of those freezes. Their use of production for c24 is historical wording. This protocol calls c24 the separate development baseline. The released 0.20.0 tree at 8ea and its different 31/174 score are outside this comparison.

## Fixed ancestry and candidate

The new evaluation branch is `evaluation-relational-v0.20.0-r3`. Its single parent is the latest evidence commit `90100a5e54eecfc9cf948e2d894c6ce6e825df23`, tree `5bf74c73b3ea48929b96b470fd81cc387e4954e0`. That parent has 391 leaves and retains the complete earlier baseline reports. Every previous evidence file remains unchanged.

The candidate's source baseline is `c24cda8cea3c299fc6b1befa10b1892171dd001a`, tree `8ad579adc0ca7b14b5651869b7e8106ff623518a`, with 346 leaves. The new branch changes only the approved candidate files and the separate evaluation workflow, and adds the reviewed replay runner and candidate provenance. The existing `replay_development.py` is preserved.

| Record | SHA-256 |
| --- | --- |
| Revision 3 source freeze | `952ebf7c8e1d9900e20d4f321653c6a8ef8eb2e8c0c49a1dea2ca8be3306dcd5` |
| Combined candidate patch | `deebd83d69d79db6d63ea179b47c50977be4ef0b91c4cfd83b9b7819ab6eefcb` |
| Recorded OCR fixture | `09f8aa1cbead33dc85e8786285792ad735cf5482a25e2a72d97d918fdda7354e` |
| Completed isolated 11-test execution | `866cd61e2553584dfd2cafb624a63c570d36bc20e56e508b76d5795b7d119ce5` |
| Isolated release test executable | `deecaa465a7e38645314d5ad094747bdc43ba9138bf2f3baa00e58331ba38a7b` |

The candidate adds spatially corroborated reward choices, shop grids and hand or skill-rail evidence. It keeps exact canonical turn controls, independent physical cells, opponent-turn vetoes and established outcome precedence. Revision 3 changes two test oracles from revision 2, with runtime detector code unchanged. Both earlier failures and their rationale remain in this directory.

The native runner verifies all nine pinned candidate files before acquisition and execution. This count includes the unchanged `context.rs` and the recorded fixture. It verifies every other c24 source leaf, every unchanged parent evidence leaf, the exact parent tree and the exact workflow source. The new native binary is identified from this run's Cargo JSON and checked against the binary that passes the 11-test gate.

## Fixed image selection and baseline

| Dataset | Original images | Manifest SHA-256 |
| --- | ---: | --- |
| Development main | 211 | `f7a56da03913ea9804422384e7c8e7db9588cded83cf7a8b39ab05b492860fd1` |
| Development supplement | 36 | `cd30f73b763bf0099f84ca80e9d598297557010475b7b142cab891782ede5b3e` |
| Ordinary application controls | 18 | `e8cfb14544adcf146e897abd2a64bb5d916a40f2e0d10424efbb78becbfcef2a` |
| Total | 265 | Fixed by the three manifests above |

The original labels and split fields remain unchanged. There are 144 Menu or Planning targets and 121 other controls, including existing supported event labels. Every original ID and source SHA-256 must appear exactly once in each completed report. Acquisition or inference errors do not reduce the denominator and cannot be replaced with another image.

The exact c24 native baseline is workflow run `49208134939` from evaluation commit `be3ed32c0f5a2579827ddb07ef58efdca7708b04`. It has 29/144 exact target matches and 0/121 false Menu or Planning triggers. The three Planning recoveries `1075740-6`, `1668690-2` and `2742830-2` are already part of those 29 matches. Retaining them is not a new candidate gain.

These are exposed development images. The independent 96-image set and any new 128-slot blind selection are excluded. There is no held-out generalization claim from this replay.

## Accuracy mode and freshness boundary

The unchanged evaluator runs sequential discovery on each still image with `BARDWIDTH_GAMEPLAY_DISCOVERY=1`, baseline mode 0, scale 1, unseen declaration 0 and strict assertion mode 0. It starts with Full and uses the existing discovery sequence. The evaluator's established `context::read` path supplies no live capture deadline. This remains an accuracy-only diagnostic, exactly matching the earlier baseline mode.

The production source still keeps its absolute 2,400 ms worker deadline. This experiment does not extend it, remove it from production or replace it with a threshold applied to recorded elapsed times. The current candidate does not alter capture geometry, models, OCR acquisition, adaptive detail passes or Reader freshness logic.

Recorded inference durations describe this native diagnostic environment only. They do not establish live eligibility and are not paired performance evidence against another runner. Any integration requires a separate actual asynchronous Reader gate with fresh capture times and the unchanged production freshness limits.

## Native execution order

1. Check out the new branch and fetch the exact c24 source commit. Verify source, evidence, candidate and manifest pins.
2. Fetch every selected public original through the existing acquisition tool. Verify every original SHA-256 and both external model pins. Keep media and models in the runner's temporary directory, outside the repository and report artifact.
3. Build one native Linux release test executable with the unchanged Cargo manifest and lockfile. Preserve Cargo output and compiler errors.
4. List tests, require all 11 exact names from the preserved passing execution, then run each serially. Preserve each result and log. A missing, failed or timed-out test blocks image replay.
5. Run the three complete datasets serially using that exact executable and `RTEN_NUM_THREADS=1`. Clear inherited gameplay overrides before supplying the frozen environment.
6. Validate every report's compiled source hashes, model pins, mode, row IDs, original hashes, labels, split fields and match flags.
7. Compare all 265 rows with the pinned c24 reports. Retain every prediction change, new target gain, lost target match and new false Menu or Planning trigger. Report the full denominators.
8. Write a successful execution record only after all three reports and their baseline comparison validate. Preserve logs and structured failure records on any error.

The workflow reports actual compiler, architecture, CPU, thread setting and binary hash. Artifact names include the workflow run and attempt, so a subsequent run does not replace earlier evidence. Artifacts contain reports and text logs, with no original screenshots, executable or model files.

## Decision scope

A completed workflow means the frozen development experiment completed and its results can be assessed. It does not mean all targets passed. Misses, wrong outcomes and false triggers remain visible regardless of workflow completion.

The next review must examine the exact gains and regressions, preserve established controls and require the independent acceptance process before any general recognition claim. The separate runtime 0.20.1 work, released main branch and their validation results are unchanged by this evaluation branch.
