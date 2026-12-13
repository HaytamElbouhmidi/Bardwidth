# Recognition evaluation records

Version 0.20.0 by Haytam Elbouhmidi, Mechanical Engineer.

I preserved these frozen records from the native development checkpoint `3f60fe59620aa52f8c3f19fe04adea21319d2e9c`. This is an evaluation metadata snapshot, with no release publication.

## Evaluation separation

The independent selection contains 96 images from 12 titles. Its source selection and visible-evidence labels were frozen before inference. Implementation and calibration work must keep the independent manifest and its records unopened until the repair is frozen and the first independent run is authorized. Keeping a copy in this branch does not make it development data.

The development selection contains 211 images from 20 titles, followed by a fixed supplement of 36 images from four additional titles. All 247 selected images remain represented, including difficult and ambiguous examples. The selection deliberately expands map, menu, planning and ordinary-gameplay coverage. It is not a random sample. Label policy clarifications, historical scope mismatches and pre-freeze draft revisions remain recorded.

The application controls contain 18 original official screenshots across 10 application identities. Their labels were frozen as Abstain before prediction. The recorded source-page amendment precedes image selection and download. LibreOffice applications retain their shared grouping.

## Exact records

The four corpus manifests are stored in the parent gameplay directory. The `independent`, `development`, `supplement` and `application-controls` folders preserve their original selection policies, source ledgers and manual labels. Frozen file bytes have not been reformatted. The source URLs, byte counts and SHA-256 values identify original media without redistributing that media. Downloaded HTML and model weights are outside this snapshot.

`index.json` records the SHA-256 and Git blob identity of each preserved source record. Its source paths identify the original staging records. The current repository paths are in the `path` fields.

## Native CI evidence

The `ci` folder retains the initial Wayland fixture failures, the later X11 size expectation failure and the successful corrected run. It also preserves the first successful Windows Reader record separately.

The final checkpoint passed 657 Linux unit tests and 614 Windows unit tests. Both platforms passed all 15 required Reader fixtures. The native Linux capture, audio, UI and archive checks and Windows package compatibility checks passed. Release publication and signing were not performed by this development workflow.

Reader age is observation time minus the retained capture timestamp. These fixture-fed asynchronous measurements do not establish native foreground capture latency or independent-game accuracy. The repeated packaged Final Lap check is kept separately from the 15-case required suite.

The workflow record is [Desktop builds 49178431742](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49178431742).
