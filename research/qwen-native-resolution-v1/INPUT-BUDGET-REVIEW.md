# Qwen native input budget

Bardwidth 0.20.1, review revision 1  
Haytam Elbouhmidi, Mechanical Engineer

## Finding

The current 32-token cap is a substantial loss of image detail. The pinned native implementation reduces an ordinary 1280 × 720 capture to 224 × 128 pixels, which becomes a 7 × 4 grid of visual tokens. The unchanged 54-row native pilot therefore tested a strongly compressed representation of the interface.

That is a reason to test the input budget, not evidence that resolution caused every classification error. The completed pilot returned PLANNING for all six MAP and all six MENU examples, produced 16 false positives among 35 controls, and failed its fixed quality gate. Those results remain rejected and unchanged. No resolution setting has been selected from a new gameplay prediction.

## Exact source path

The runtime revision is `0f8f3d7b93ffb4db5b0ab5b159fe94b13d6593c9`.

The exported projector has a 16-pixel patch size, a spatial merge of two, 12 vision layers and 768 hidden features. Its `qwen3vl_merger` path selects `mtmd_image_preprocessor_qwen3vl`. For still images, that class inherits the dynamic-size preprocessor. It does not use the separate video-frame sizing routine.

`set_limit_image_tokens` multiplies the requested token budget by `16 × 16 × 2 × 2`, so each merged visual token corresponds to 1,024 resized pixels. The dynamic preprocessor rounds image edges to a 32-pixel grid. If the rounded area exceeds the maximum, it scales from the original aspect ratio and floors both edges to multiples of 32. It then performs one bicubic resize without padding and normalizes RGB with mean and standard deviation 0.5. There is no adaptive crop, image tiling or hidden second overview in this image path.

The maximum-area branch does not subsequently enlarge the image to meet the nominal minimum. Thus a configured minimum and maximum of 32 can correctly produce only 28 tokens. The arithmetic in `calculate_input_budget.py` reproduces all 54 actual token counts from the completed native run, including its 24, 28, 30 and 32-token cases. Internal resized dimensions below are calculated from the pinned source, rather than newly instrumented native measurements.

| Maximum cap | Calculated landscape input | Actual token grid | Calculated visual tokens | Token ratio to the current landscape case |
| --- | --- | --- | ---: | ---: |
| 32, completed baseline | 224 × 128 px | 7 × 4 | 28 | 1.00 |
| 64, proposed | 320 × 192 px | 10 × 6 | 60 | 2.14 |
| 96, proposed | 416 × 224 px | 13 × 7 | 91 | 3.25 |
| 128, proposed | 480 × 256 px | 15 × 8 | 120 | 4.29 |

The same source calculation over every existing capture predicts 108 to 128 visual tokens at a 128 cap. Every proposed size remains below its source capture dimensions. Keeping `image_min_tokens=32` avoids adding an unrelated minimum-resolution change.

The pinned original [Qwen3.5 processor configuration](https://huggingface.co/Qwen/Qwen3.5-0.8B/blob/2fc06364715b967f1860aea9cf38778875588b17/preprocessor_config.json) independently specifies 16-pixel patches and merge size two. Its default pixel range is 65,536 to 16,777,216, corresponding to 64 to 16,384 merged tokens. The current 32-cap experiment is below that published default minimum. The official [Qwen vision documentation](https://docs.qwencloud.com/developer-guides/multimodal/vision) also describes the 32 × 32 pixel-to-token relation. Neither source guarantees accurate game-state classification at any proposed budget.

The pinned runtime also emits a much larger minimum-token warning for grounding tasks. That warning concerns accurate spatial grounding and does not establish a mandatory threshold for this four-label classifier. A 128 cap would still be a deliberately compressed image budget.

## Timing evidence and estimate

Native run `49216159296` used an AMD EPYC 7763 host with four available CPUs and two inference threads. Its 54-row capture-plus-model median was 649.591 ms, with a 698.132 ms maximum. Median components were 170.075 ms for vision encoding, 220.427 ms for image-embedding prefill, 100.893 ms for trailing text prefill and 82.028 ms for generation. Prefix restoration is already included within the reported preprocessing component and must not be added a second time.

The following calculations scale only the two image-dependent stages. The first estimate uses the visual-token ratio. The second adds a simplified dense-transformer attention operation correction to vision encoding. Every other component is held at the measured row value. These are sensitivity calculations from one observed budget, not measured larger-input timings, confidence intervals or performance bounds.

| Proposed cap | Projected 54-row median, linear | Projected median with vision attention correction | Projected cached synthetic observations with correction |
| --- | ---: | ---: | ---: |
| 64 | 1.072 s | 1.082 s | 1.025 to 1.029 s |
| 96 | 1.496 s | 1.525 s | 1.484 to 1.485 s |
| 128 | 1.913 s | 1.970 s | 1.921 to 1.923 s |

Kernel batching, allocation, scheduling, suffix attention and changed generated output can alter those estimates. A fixed 128-cap retry has a material risk of failing the existing 1.6-second synthetic advancement gate. The smaller two candidates provide a bounded way to choose a useful budget by timing and synthetic validity before observing any new gameplay result.

These measurements and estimates exclude preceding OCR and the physical capture provider. A timely isolated model result is not proof that a complete Reader observation meets the production freshness limit.

## Proposed single protocol

`synthetic-resolution-protocol-v1.json` proposes exactly three predeclared maximum caps, 64, 96 and 128, in that order. It keeps the model, projector, runtime, prompt, native template, parser, minimum of 32, two threads, 1,024-token context and eight-token output limit unchanged.

Each cap starts in a fresh process and runs the same four synthetic observations. It must retain the complete cache proof, finish the distinct intervening image, return exact OTHER at EOG for all four observations, and keep both measured cached observations strictly below 1,600 ms. All three outcomes are saved. The selector reads synthetic records only and chooses the largest complete pass, or stops if none passes.

Before any gameplay prediction, it writes an immutable selection record containing every raw and audit hash, every gate result, the selected cap and selected configuration hash. The selected pilot runs the same 54 frozen exposed rows exactly once. Its fresh process repeats the existing canary gate. A failure of that recheck stops the experiment without falling back to another cap. The existing quality gates remain unchanged.

The harness has a 15-second diagnostic cancellation limit and a separate strict capture-plus-model eligibility limit below 2,400 ms. Both remain unchanged and distinct. The diagnostic cancellation limit must never be described as production freshness compliance.

Implementation is feasible within the existing harness. The largest proposed input is at most 128 image tokens, so 163 existing text tokens plus 128 image tokens and eight generated tokens remain below the 1,024-token context. Image prefill remains below the existing 512-token batch. The proposed code change is a separately reviewed cap and mode guard plus a synthetic-only selector. It does not require a new model or an inference-path rewrite.

No native execution, model inference, new capture, compilation, prompt change or production edit was performed for this review. The original 96 and replacement independent inputs remain unopened.

## Reproducible records

- `input-budget-review-v1.json` preserves all 54 associations, source-derived dimensions, observed token-count agreement, timing projections and source hashes.
- `calculate_input_budget.py` performs only file reads, hashing and arithmetic over completed evidence. It never loads model weights or image pixels.
- `synthetic-resolution-protocol-v1.json` is a proposed experiment awaiting root review. It does not authorize execution.
- The original failed pilot, labels, captured RGB reference, prompt and quality thresholds remain byte-identical.

Primary runtime references are the pinned [image preprocessor](https://github.com/ggml-org/llama.cpp/blob/0f8f3d7b93ffb4db5b0ab5b159fe94b13d6593c9/tools/mtmd/mtmd-image.cpp), [model configuration](https://github.com/ggml-org/llama.cpp/blob/0f8f3d7b93ffb4db5b0ab5b159fe94b13d6593c9/tools/mtmd/mtmd-model.cpp) and [Qwen vision graph](https://github.com/ggml-org/llama.cpp/blob/0f8f3d7b93ffb4db5b0ab5b159fe94b13d6593c9/tools/mtmd/models/qwen3vl.cpp). Their local byte hashes are recorded in the JSON review.
