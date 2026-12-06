# Earlier benchmark series

These measurements come from a Windows x64 environment on December 6, 2026. The series used an optimized build, Rust 1.96.0, and Criterion 0.8.2. Each figure describes the workload shown. [Follow-up measurements and larger workloads](performance-report.md)

## Windows application

| Workload | Result | Original target |
| --- | --- | --- |
| Reactivate an open window by launching the shortcut, 12 attempts | 25.9 ms median, 21.6–52.7 ms range | 1–50 ms |
| Launch a new process with a warm file cache, 24 attempts | 40.9 ms median, 63.6 ms p95, 36.5–66.1 ms range | 1–50 ms |
| First launch of a new executable in this Windows session | 139.3 ms to first library paint | 1–200 ms for a cold launch |
| Idle CPU, library and editor | 0.000% and 0.065% of total CPU | Up to 0.5% |
| Idle working set, library and editor | 20.4 MB and 62.2 MB | Up to 75 MB |
| Post character event to frame completion | 6.88 ms median, 8.12 ms p95, 9.04 ms max | Up to 16 ms p95 |
| Continuous text scrolling | 100.0 frames/s, 13.26 ms p95 frame interval | 60–120 frames/s |

Eighteen of 24 warm launches completed within 50 ms. On the first launch, 97.2 ms elapsed before the first mark in `main`. The harness retained the current Windows session and filesystem cache.

A separate installed-build check measured the time from launch to opening a card's context menu. It took 154.9 ms on the first attempt. The next nine attempts had a 49.9 ms median and a range of 44.4–79.9 ms.

Launching the editor in a new process and painting a 200-paragraph document took 1.33 s. Private committed memory was 4.77 MB for the library and 103.19 MB for the editor. Windows accounts for this separately from the working set. [Raw measurements](data/windows-performance.json)

## Document core

~~~sh
cargo bench --locked -p glyph-validation --bench baseline
~~~

The reproducible fixture contains 1,000 paragraphs with two formatting runs each. It includes Cyrillic, Arabic script, and emoji. Criterion takes 30 measurements after warm-up.

| Workload | Estimate | 95% confidence interval |
| --- | ---: | ---: |
| Insert a character in the middle of a document and undo | 2.07 µs | 1.98–2.17 µs |
| Shape and wrap one styled paragraph with Parley | 72.0 µs | 70.9–73.7 µs |
| Read and validate a `.glyph` file with 1,000 paragraphs from a warm file cache | 2.21 ms | 2.14–2.30 ms |

The first workload measures core transactions. The second uses a warmed font database. The third covers ZIP, UTF-8 JSON, and model invariant checks. Criterion flagged several slow samples in the first two.

## Reproduce the Windows measurements

The harness creates a separate Win32 desktop and a temporary library of six text documents. It starts a new process 25 times. Timing starts at process creation and ends at the first completed `WM_PAINT`, when the cards and hit areas are ready. Preview content loads asynchronously. A second series of 12 attempts measures the response when reactivating an open window. A first launch after reboot would be a separate workload.

The editor check opens a UTF-8 file with 200 paragraphs, waits two seconds, and samples processor time for 30 seconds along with working-set size. One megabyte is 1,000,000 bytes. The table gives CPU as a share of total logical processor capacity. The JSON also gives per-logical-processor percentages, five intervals, and private committed memory.

The harness posts 160 `WM_CHAR` events and pairs each event with the completed frame for that edit. The scrolling measure counts app-rendered frames. Display presentation, keyboard hardware, and panel response need separate instruments.

Run the following from the repository root on Windows with Python and the [build prerequisites](../development/build-from-source.md). Set `GPUI_FXC_PATH` to the Windows SDK shader compiler as described there.

~~~powershell
cargo build --locked --release -p glyph --features "packaged-library,perf-probes" --bins
py tools/measure_windows.py target/release/glyph-home.exe --editor-exe target/release/glyph.exe --idle 30 --out measurements.json
~~~
