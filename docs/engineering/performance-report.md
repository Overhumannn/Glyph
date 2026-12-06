# Glyph performance report

Recorded on December 6, 2026. Both native series used the same Windows x64 environment, a private Win32 desktop, and identical synthetic fixtures. Launch includes process creation and application paint. Input latency starts when the harness posts a character and ends at the frame event that includes it. The second series used a build with file reading and rendering changes. Later selection-history and recovery fixes underwent functional checks. System load and filesystem cache can vary between runs.

| Windows measurement | Baseline | Follow-up |
| --- | ---: | ---: |
| Input to rendered frame, p95 of 100 characters | 9.61 ms | 8.24 ms |
| App-rendered scroll frames per second | 100.0 | 100.2 |
| Open a 100-page DOCX, median of five runs | 750.75 ms | 676.87 ms |
| Warm library launch in a new process, p95 of 20 runs | 66.31 ms | 56.76 ms |
| Idle editor working set | 79.50 MB | 65.31 MB |
| First frame of a 36-page PDF, median | 674.53 ms | 644.72 ms |
| First frame of a 500-page PDF, median | 644.35 ms | 666.35 ms |

The follow-up library used 20.64 MB and averaged 0.00% of total CPU capacity over ten seconds. The editor averaged 0.098%. Reactivating an existing window took a median of 30.45 ms. Display refresh, key-to-photon latency, battery use, and GPU consumption require separate instrumentation. See the [previous series and reproduction commands](benchmarks.md).

## Browser and large documents

The Edge profiler collected 419 CPU samples during 60 consecutive imports of the same synthetic file in the WebAssembly worker. The width of a flame graph box represents its share of the sampled stacks. [Flame graph](data/word-worker-profile.png) · [Speedscope profile](data/word-worker.speedscope.json) · [Profiler script](../../tools/profile_web_word.cjs)

For a 100-page DOCX containing 699 blocks, the median first codec call across five fresh Edge profiles changed from 618.9 ms to 69.4 ms. This includes worker startup and parsing after the HTML page loaded. The median subsequent call changed from 15.3 ms to 17.6 ms. [Browser benchmark script](../../tools/measure_web_word.cjs)

| Synthetic Windows workload | First-frame median of three runs |
| --- | ---: |
| 1,000-page DOCX | 708.55 ms |
| 1,000-page PDF | 682.07 ms |
| 8.7 MB DOCX with 32 images and nested and merged cells | 4,125.87 ms |

The web functional check searched 2,000 library entries, opened the last of 300 nested tabs, made 100 consecutive edits, and reopened the document 20 times. The figures on this page describe one test environment. Cross-editor measurements would require identical workloads and first-editable-frame definitions. [Synthetic workload generator](../../tools/generate_stress.py) · [Library workload](../../tools/test_web_scale.cjs)

[Baseline data](data/windows-audit-2026-12-06.json) · [Follow-up data](data/release-evidence.json) · [Windows harness](../../tools/measure_windows.py) · [File-opening harness](../../tools/measure_open_windows.py)
