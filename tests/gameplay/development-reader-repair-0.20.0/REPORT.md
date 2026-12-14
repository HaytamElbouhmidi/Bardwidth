# Bardwidth v0.20.0 development Reader repair replay

Author: Haytam Elbouhmidi, Mechanical Engineer

## Result

The frozen d52bc checkpoint recovered four development cases without adding a false Menu or Planning result. It still does not meet the recognition release gate. The original seven target positives remain at five correct, with zero false scenes across their five controls. The additional Monster Train 2 hand-refinement Reader case still fails on both native platforms.

| Measure | Prior de276 checkpoint | d52bc checkpoint |
| --- | ---: | ---: |
| Complete selected development images | 265 | 265 |
| Exact Menu | 12 / 103 | 13 / 103 |
| Exact Planning | 10 / 41 | 13 / 41 |
| Combined exact Menu and Planning | 22 / 144 | 26 / 144 |
| False Menu or Planning among non-target rows | 0 / 121 | 0 / 121 |
| Any false scene among Abstain rows | 0 / 91 | 0 / 91 |
| Exact other events | 2 / 30 | 2 / 30 |
| Original target positives | 5 / 7 | 5 / 7 |
| Original controls with a false scene | 0 / 5 | 0 / 5 |

All 265 original IDs, labels and source hashes match the prior checkpoint. No selected image was removed, replaced or relabeled. Four predictions changed, all from Abstain to the expected label. They are FTL 212680-2 as Menu, Slay the Spire 646570-1 as Planning, and Gordian Quest 1668690-1 and 1668690-9 as Planning. Every other prediction is unchanged.

## Execution and scope

The replay used source commit `d52bc10f0e42363e87b065b740ee51cd7bc9b3c9` and evaluation checkout `1fdbbb24f4ca7f3439734f63e5e1e97c7245dc18`. The Linux release test binary SHA-256 was `8a439605707f502be500f28747bc440a0f1e47a7fef37e208d327f21b86d2d37`. Workflow [49198338261](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49198338261) completed all three datasets, with no acquisition or execution failure. Model, source, compiler and CPU metadata are in [execution.json](execution.json). Frozen input verification is in [acquisition.json](acquisition.json).

These are exposed development images. Sequential discovery may inspect several regions and does not apply the asynchronous Reader freshness gate. Its timing is an environment-dependent diagnostic. It does not measure physical native capture latency or establish unfamiliar-game coverage. The original 96-image set and future independent selection were not used. Current League, engine, adaptive music and capture repairs are absent from this source checkpoint.

The full selected denominator remains in the three reports:

- [Main 211](development-main-0.20.0.json)
- [Supplement 36](development-supplement-0.20.0.json)
- [Application controls 18](application-controls-0.20.0.json)

The complete unchanged-image comparison, exact report hashes and all four changed rows are in [comparison-with-de276.json](comparison-with-de276.json). The prior checkpoint remains unchanged in `tests/gameplay/development-text-refinement-0.20.0`.

## Remaining Reader failure

Native workflow [49196746950](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49196746950) failed the unchanged `2742830-2` Planning expectation on both Windows and Linux. Each platform passed 23 of the 24 required Reader cases. The earlier packaged Final Lap observation is separate and does not increase that denominator. Windows fixture acquisition succeeded after the scoped LF checkout rule. No frozen selection hash or expectation changed.

This replay preserves the complete failing image row in [case-2742830-2.json](case-2742830-2.json). The primary read finds the split End Turn control. The wide hand read joins several card names into one line. The second native left-half read recovers a distinct `shield steward` label at normalized bounds `[402,916,485,947]` and `sporetouch` at `[300,927,365,968]`. The final canonical Full lines retain the wider combined phrase and omit the distinct shield label. This is evidence for a merge or detail-corroboration investigation, not proof of a repaired classifier.

The complete native failure summaries are preserved under `tests/gameplay/native-reader-checkpoints-0.20.0/d52bc10f`. They retain the failed case without a fabricated matched-observation timing. Successful observation ages were 250.231 to 1251.281 ms on Linux and 375.611 to 1505.258 ms on Windows. These ages are original fixture capture time to accepted asynchronous observation, not model-only inference or physical display capture latency.
