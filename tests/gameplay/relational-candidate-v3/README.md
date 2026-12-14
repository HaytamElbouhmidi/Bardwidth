# Bardwidth 0.20.0 relational text candidate

Author: Haytam Elbouhmidi, Mechanical Engineer

This is an isolated source candidate based on production commit `c24cda8cea3c299fc6b1befa10b1892171dd001a`. Candidate revision 3 contains two test-only corrections after the revision 2 validation. Runtime detector code is unchanged from revision 2. Earlier source snapshots are preserved under `history/v1` and `history/v2`. Production source is unchanged by this candidate. Rustfmt has parsed revision 3, which has not been compiled or executed. No original-image candidate replay has run.

## Frozen comparison baseline

The exact c24 replay contains 265 unchanged exposed images. It recognizes 29 of 144 Menu or Planning targets, comprising 13 of 103 Menu and 16 of 41 Planning. There are zero false target outputs on the 121 non-target controls. These are saved baseline results, not results of this candidate.

The three gains since the earlier d52bc source are `1075740-6`, `1668690-2` and `2742830-2`. The fixture explicitly marks all three as baseline-positive regressions. They must not be credited to the new hand rule.

The fixture uses the actual c24 canonical Full lines, recorded refinement passes and stopping. It reconstructs only the same-capture interior detail retention from those recorded passes. It retains all 121 non-target controls and their passes. The earlier d52bc fixture draft is retained under `history`.

## Independent changes

| Patch | Behavior | Required evidence |
| --- | --- | --- |
| `00-recorded-evidence.patch` | Test-only evidence and typed support | Fixed c24 associations and labels |
| `01-reward-choices.patch` | Functional Take and New grammar, plural skip labels, repeated printed names allowed | Existing bounded prompt, two separated physical choice columns and an independent skip |
| `02-shop-grid.patch` | Ordinary repeated offers through a separate module | Exact shop exit, six distinct prices in two aligned rows, at least two associated name cells |
| `03-relational-hand.patch` | Lower action rows or vertical numbered skill rails through a separate module | Existing exact canonical turn parser, three physical labels, resource evidence and two distinct marker associations |

The numbered patches apply in order. The shop and hand call sites and modules can each be omitted. `candidate.patch` contains the combined source change. No production file is linked to the candidate directory.

### Reward choices

The prompt grammar accepts exact Choose, Select or Take followed by an optional article or One, optional New, then Card, Reward, Item, Spell or Upgrade. Skip remains exact, followed only by a bounded numeric amount or the plural form of one of those objects. Instructions with additional words are rejected.

The existing prompt position, title scale and relative choice geometry are unchanged. Different variants can share a printed name, but one physical box cannot occupy both columns. Explicit outcomes and lifecycle phases retain their existing precedence.

### Shop grid

The shop module requires an exact Leave or Exit action naming Shop, Store or Market. A bounded two-line label can be joined with the existing neighbor geometry. A continuing sentence cannot be shortened to that label.

The independent offer proof requires two rows of three physical prices, aligned by column, plus at least two named offer cells. The grid cannot reuse a price. More than 128 candidate price rows causes abstention, bounding the comparison work without truncating or choosing a favored row. Named-cell support is computed once for each candidate row.

The icon-only shop example `1296610-8` remains an explicit unresolved regression because it lacks the required name cells. It is not treated as recovered merely because an exit and prices are visible.

### Relational hands

The original two-sided hand and tactical-action rules are unchanged. The new alternative uses exact geometry and one-to-one box associations. Duplicate observations of the same box are removed. The selected numeric markers must also have non-overlapping bounds, including against a separately required resource value. Slightly shifted readings of one physical digit cannot supply two markers. Repeated card names at distinct physical positions are allowed.

A bottom row needs three compact labels, an independent outside resource counter and at least two separate numeric markers above the action cells. A counter that can act as a cell marker cannot also supply the independent resource. A vertical rail needs exact Mana, Energy, Action Points or Actions Remaining resource wording and its value, aligned action rows and two separate numeric markers. Neither path creates its own End Turn control.

The compact-label size allowance exists only inside this independently corroborated alternative. No global OCR, title, numeric-counter or confidence threshold is changed. More than 64 candidate labels or 64 numeric boxes causes abstention. There is no extra image pass, OCR model or runtime deadline change.

The exact-turn control can only come from canonical lines. Interior detail labels remain supporting evidence. Existing opponent checks and the capture-level sticky veto remain on the unchanged call path. Dialogue, Cinematic and explicit outcome handling still occurs before Planning.

The small-hand example `1076200-0` remains an explicit unresolved regression because it lacks two readable independent markers. Bare End Turn is still insufficient.

## Prepared tests and scope

Eleven new source tests cover repeated reward variants, instruction fragments, missing exits, duplicate price boxes, missing offer names, independent resources and markers, shifted overlapping digit observations, canonical turn requirements, opponent evidence, the three existing c24 recoveries, and all 121 non-target controls. The shop test also checks every recorded pass of those controls.

Revision 2 compiled successfully and ran all eleven focused tests. Nine passed and two reward assertions failed. Its exact source, executable, logs and result remain in `validation-v2-attempt1`. No failed record is replaced.

The first failed negative moved only the printed reward titles, leaving independent readable descriptions in the other choice columns. Revision 3 retains the recorded prompt, skip and all three printed title boxes as a minimal positive, then collapses every title box into one physical position for the negative. This now removes the independent physical alternatives being tested.

The second failed assertion expected Victory from a case whose unchanged c24 text baseline was Unknown. The original image label remains Victory and its baseline miss remains explicit. Revision 3 preserves that recorded Unknown result and separately adds a supported synthetic Victory heading to verify precedence, including over a valid reward menu. The frozen original lines and labels are unchanged.

Revision 3 tests remain unexecuted. Their remaining expected outcomes are hypotheses. Any further failure must be retained and diagnosed before an original-image replay.

After independent source review, compile and run the focused tests in an isolated checkout with a coordinated CPU handoff. Then replay the complete original 265 rows with the same capture, models and labels as c24. Preserve both results and report new gains, losses and false targets by row. A development score is not an independent generalization score or a native Reader freshness pass.

The original 96 and the replacement independent selection remain unopened. This candidate does not change their labels, selection or release gate.
