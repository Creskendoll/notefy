# Notefy — Manual Testing Runbook

This is the single source of truth for manual checks on the Windows development machine.
Use it before archiving `p0`, `p1a`, `p1b`, `p1c`/`p1-fixes`, `p2`/`p2-fixes`, and after any
change that touches the plugin wrapper, the UI or the installer instructions.

- `[AGENT]` checks need a terminal and a display; an agent can run them.
- `[USER]` checks need FL Studio, ears, or a real instrument; only the user can sign them off.
- Every `[USER]` check has an automated stand-in so the agent can still gate on something.

Record every result in the [results table](#results). A check is only "passed" when the
expected result was observed and evidence was attached.

---

## M0 — Pre-flight (automated gate) — `[AGENT]`

Run from the repository root before touching a DAW. All five must pass.

```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
powershell -ExecutionPolicy Bypass -File scripts/check-isolation.ps1
cargo test -p notefy-dsp --release -- --ignored --nocapture
```

Expected:

| Command | Expect |
| :--- | :--- |
| `cargo fmt --check` | exits 0, no output |
| `cargo clippy …` | exits 0, no warnings |
| `cargo test --workspace` | `0 failed`; the ignored `perf_budget` is the only ignored test |
| `scripts/check-isolation.ps1` | `crate isolation OK (egui 0.31.1 only)` |
| `perf_budget` | prints `…x real-time`, exits 0; must be under `0.5 s` for 10 s of A0 |

> The `bash` on `PATH` is WSL on this machine and WSL has no distribution installed, so
> `bash scripts/check-isolation.sh` fails. Use `scripts/check-isolation.ps1` (it locates Git for
> Windows). On Linux CI the `.sh` is still the entry point.

If any command fails: stop. Manual checks are not meaningful on a red build.

---

## M1 — FL Studio plugin acceptance — `[USER]`

Source task: `p0-bootstrap-and-contracts` 4.3.

### Build and install

```powershell
cargo xtask bundle notefy-plugin --release
```

Expected: `target\bundled\Notefy.vst3` (a folder) and `target\bundled\Notefy.clap` exist.

Copy the **whole** `Notefy.vst3` folder to the system VST3 directory:

```text
C:\Program Files\Common Files\VST3\Notefy.vst3
```

In FL Studio:

1. Open **Options → Manage plugins → Plugin Manager**.
2. Make sure the standard VST3 folder is in the search paths, then click **Find more plugins**
   (or **Scan for plugins**). `Notefy` should appear under **Installed → Effects**.
3. Put a instrument loop on a mixer track, then add **Notefy** to an **insert slot** of that
   mixer track.

### Check A — transparent audio

- Play the loudest part of the track with Notefy inserted and bypassed (FL plugin wrapper
  power button). The level meters must be identical and the sound unchanged.
- Optional null test: route the same source into two mixer inserts, insert Notefy on one, leave
  the other empty, invert the phase on one insert and set both faders to 0 dB. The master meter
  must read silence (or only converter noise). Anything audible is a bug.

Expected: Notefy is a transparent effect in p0/p1 — no gain change, no latency, no colouring.

### Check B — window

1. Click the plugin slot to open the editor.
2. Expected default size: **900 × 520**.
3. Drag the window smaller; it must stop at **480 × 300** and must not glitch or overlap.
4. Resize larger, then close and reopen the editor **five times in a row**.
5. Expected: the host does not crash, the window reopens, and the last size is restored
   (the size is persisted through `EguiState`).

Leave the project playing while you resize/close/reopen so audio keeps flowing.

---

## M2 — Standalone and preview smoke test — `[AGENT]`

Source tasks: `p0` 4.1 and 4.2; preview part of `p1c` 3.4.

```powershell
cargo run -p notefy-plugin -- --help
cargo run -p notefy-plugin -- --backend dummy
cargo run -p notefy-plugin -- --backend wasapi
cargo run -p notefy-ui --example preview --release
```

Expected:

- `--help` lists `auto`, `jack`, `wasapi`, `dummy` (Windows backend set for the pinned nih-plug).
- `--backend dummy` opens the plugin editor without audio; the window opens, resizes and closes.
- `--backend wasapi` opens with the default audio device; audio plays through the standalone.
- The preview opens at 900 × 520 and stays alive (no panic) while it renders the scripted melody.

If no display is available, mark M2 "blocked: no display" and leave it to the user; do not
fabricate a pass.

---

## M3 — Pitch-detection CLI — `[AGENT]` + `[USER]`

Source task: `p1a` 4.3.

### Synthetic files (deterministic, repeatable)

```powershell
$tmp = "$env:TEMP\notefy-manual"; New-Item -ItemType Directory -Force $tmp | Out-Null

cargo run -p notefy-dsp --example gen_test_wav -- --kind pluck --freq 82.41  --dur 2 --rate 48000 --out "$tmp\e2.wav"
cargo run -p notefy-dsp --example gen_test_wav -- --kind piano --freq 27.5   --dur 2 --rate 48000 --out "$tmp\a0.wav"
cargo run -p notefy-dsp --example gen_test_wav -- --kind saw   --freq 440    --dur 2 --rate 48000 --out "$tmp\a4.wav"
cargo run -p notefy-dsp --example gen_test_wav -- --kind sine  --freq 2093   --dur 2 --rate 48000 --out "$tmp\c7.wav"

cargo run -p notefy-dsp --example analyze_wav -- "$tmp\e2.wav"
cargo run -p notefy-dsp --example analyze_wav -- "$tmp\a0.wav"
cargo run -p notefy-dsp --example analyze_wav -- "$tmp\a4.wav"
cargo run -p notefy-dsp --example analyze_wav -- "$tmp\c7.wav"
```

Expected summary lines (median within **±5 cents** of the true frequency):

| File | Expected `median_freq_hz` |
| :--- | :--- |
| `e2.wav` (pluck, 82.41 Hz) | 82.41 |
| `a0.wav` (piano, 27.5 Hz) | 27.50 |
| `a4.wav` (saw, 440 Hz) | 440.00 |
| `c7.wav` (sine, 2093 Hz) | 2093.00 |

Also check:

- Each output starts with `time_sec,freq_hz,confidence,rms_db,voiced`.
- Running `gen_test_wav` twice produces **byte-identical** files.
- `analyze_wav missing.wav` prints a readable error and exits with code **2**
  (`$LASTEXITCODE` in PowerShell).

### Real recording — `[USER]`

1. Export a short solo recording of your instrument (16/24-bit int or 32-bit float WAV,
   mono or stereo) or use an existing file.
2. Run `cargo run -p notefy-dsp --example analyze_wav -- <file.wav>`.
3. Compare the printed median frequency with a tuner app playing the same sustained note.
4. A clean sustained note should agree within ±5 cents; a whole melody is expected to be a
   median, so judge whether the displayed note names are plausible.

This task is **optional** in `p1a`; if you skip it, say so explicitly and drop the task.

---

## M4 — Visualizer preview interaction — `[AGENT]` + `[USER]`

Source tasks: `p1c` 3.4 (interaction) and 3.5 (scaling/aesthetics).

```powershell
cargo run -p notefy-ui --example preview --release
```

The preview loops a 16 s melody (walking line, vibrato note, legato run, rest, A0 and C7).

### Interaction checklist — `[AGENT]`

| Step | Expected |
| :--- | :--- |
| Watch for 30 s | Timeline scrolls smoothly, playhead at the right edge, no flicker |
| Click **Freeze** | Timeline stops at the current `now`; HUD keeps showing the live note; button is highlighted |
| Click **Freeze** again | Timeline resumes live scrolling |
| Click **Clear** | Completed blocks disappear once; the active block stays; next frame the button does nothing |
| Click **`#` / `b`** | Label spelling flips (C#/Db) everywhere, including gutter and HUD; active note is not split |
| Hover a block | Tooltip shows label, relative start/end, duration in ms, signed cents, confidence % |
| Mouse wheel over the timeline | Pitch range scrolls and auto-framing stops; range stays inside A0–C8 |
| Double-click the timeline | Auto-framing resumes and the range animates back |
| Resize to 480 × 300 | HUD and timeline remain readable, no panic, no clipping of the controls |
| Press `Space` | Active note closes and new notes stop; press again to resume |
| Press `L` | Long sustained note is held; press again to resume |
| Press `E` | Hostile snapshot (NaN/inf, end < start, out-of-range MIDI, 100k events) renders without panic |

### Scaling and aesthetics — `[USER]`

1. Set Windows display scaling to **100 %**, open the preview, and judge readability.
2. Set scaling to **200 %**, reopen, and judge readability (no clipped labels, no giant HUD).
3. Send colour/size tweaks before `p3a` starts if anything looks wrong. Aesthetic judgement is
   explicitly the user's call.

## M5 — Plugin pipeline end-to-end — `[AGENT]` + `[USER]`

Source tasks: `p2-plugin-integration` 4.1 (done), 4.2 (optional), 4.3.

### Automated note-event CLI — `[AGENT]`

This is the automated stand-in for the live plugin scenario (p2 spec).

```powershell
$tmp = "$env:TEMP\notefy-manual"; New-Item -ItemType Directory -Force $tmp | Out-Null

cargo run -p notefy-dsp --example gen_test_wav -- --kind melody --freq 440 --dur 2 --rate 48000 `
  --melody "E2:0.5,G2:0.5,A2:0.5,R:0.3,A0:0.8,A4:0.5,C6:0.4" --out "$tmp\melody.wav"

cargo run -p notefy-dsp --example analyze_wav -- --notes "$tmp\melody.wav"
```

Expected: header `start_sec end_sec label cents confidence`, exactly six events, `count=6`,
each start within ±60 ms (E2/G2/A2/A4/C6) or ±100 ms (A0) of the script and end within ±100 ms.

Verified on 2026-11-27 (`main @ ac539a1`):

```text
0.0427 0.5387 E2 -0.0 0.99
0.5440 1.0293 G2 -0.0 0.99
1.0347 1.5413 A2 +0.3 0.99
1.8720 2.6187 A0 +0.6 0.97
2.6240 3.1253 A4 +0.0 1.00
3.1413 3.4987 C6 -0.1 1.00
count=6
```

### Standalone smoke — `[AGENT, optional]`

```powershell
cargo run -p notefy-plugin --release -- --backend dummy
```

Expected: the editor window opens at 900 × 520, resizes to 480 × 300, and closes without a panic.
With a working backend (`--backend wasapi`), play `$tmp\melody.wav` into the input and verify the
HUD and timeline react. If no display/loopback is available, record “blocked: no display” — do not
fabricate a pass.

### FL Studio pipeline acceptance — `[USER]`

Source task: p2 4.3. Build and install the bundle first (see M1).

1. Put a plain monophonic instrument loop on a mixer track and insert **Notefy** on that insert.
2. Play and verify:
   - the HUD shows the stabilized note and a tuning cents bar that moves with the pitch;
   - the timeline scrolls and draws note blocks matching what is played, smoothly (~60 fps);
   - **Freeze** stops the timeline while the HUD stays live; **Clear** removes completed blocks but
     keeps the active one; **`#` / `b`** flips the spelling everywhere;
   - display latency feels below ~200 ms for notes from A2 upward.
3. Play the same passage at **64-sample** and **1024-sample** buffer sizes; listen for glitches,
   clicks or dropouts (there must be none — Notefy is a transparent effect).
4. Close the editor during playback for > 2 s, reopen it: there must be no stale burst of old
   notes; the timeline resumes from the current audio position.
5. Stop and restart transport: no note stays stuck active; after ~250 ms the HUD shows `--`.
6. Repeat in a 44.1 kHz project and a 48 kHz project (or change the device sample rate): detection
   and note names stay correct.
7. Report anything odd, including CPU usage and the host/buffer settings used.

---

## Results

Copy this table into the change's final report (one row per check):

| Date | Machine / OS | Build (commit/tag) | Check | Result | Evidence |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 2026-11-27 | Windows 10 (dev box) | `main @ ac539a1` | M0 pre-flight (p2 verification) | pass | fmt/clippy/tests/isolation logs; see `p2-plugin-integration/VERIFICATION.md` |
| 2026-11-27 | Windows 10 (dev box) | `p1-fixes-from-main` (rebased onto `e453082`) | M0 pre-flight | pass | fmt/clippy/workspace tests/isolation clean; `perf_budget` 10 s A0 in 0.1344 s (74.4× real-time) |
| 2026-11-27 | Windows 10 (dev box) | `main @ ac539a1` | M5 automated `--notes` | pass | six-event output, `count=6` (see M5) |
| 2026-11-27 | Windows 10 (dev box) | `main @ ac539a1` | M5 bundle rebuild | pass | `Notefy.vst3`/`Notefy.clap` written 10:00 |
| 2026-11-27 | Windows 10 (dev box) | `p1-fixes-from-main` | M1 FL Studio | blocked: `[USER]` | not run by the agent |
| 2026-11-27 | Windows 10 (dev box) | `p1-fixes-from-main` | M2 standalone/preview | pass | `--help` lists auto/jack/wasapi/dummy; dummy and wasapi windows titled `Notefy`; preview 900×520 at 160 FPS |
| 2026-11-27 | Windows 10 (dev box) | `p1-fixes-from-main` | M3 synthetic WAVs | pass | medians 82.41 / 27.50 / 440.07 / 2092.96 Hz (all within ±5 c); repeat generation hash-identical; missing WAV exits 2 |
| 2026-11-27 | Windows 10 (dev box) | `p1-fixes-from-main` | M3 real recording | blocked: `[USER]` | optional check, not run |
| 2026-11-27 | Windows 10 (dev box) | `p1-fixes-from-main` | M4 interaction | pass (agent subset) | `Space`/`L`/`E` mode titles changed; edge-case snapshot stayed alive; mouse interactions covered by unit tests |
| 2026-11-27 | Windows 10 (dev box) | `p1-fixes-from-main` | M4 scaling 100/200 % | blocked: `[USER]` | needs display-scaling review |
| 2026-11-27 | Windows 10 (dev box) | `p2-fixes` branch | M0 pre-flight | pass | fmt/clippy/workspace tests/isolation clean; plugin 21 tests (incl. `assert_no_alloc` proofs) |
| 2026-11-27 | Windows 10 (dev box) | `p2-fixes` branch | M5 automated `--notes` | pass | six events, `count=6`, identical to the p2 reference output |
| 2026-11-27 | Windows 10 (dev box) | `p2-fixes` branch | M5 standalone `--backend dummy` | pass | window opened, title `Notefy`, no panic |
| | | | M5 FL Studio pipeline | pass / fail / blocked | live screenshot + buffer/CPU notes |
| 2026-11-27 | Windows 10 (dev box) | `p1-fixes-from-main` | p1c 3.4 preview screenshot | attached | [preview.png](preview.png) |

## Reporting a failure

Include, in this order:

1. Check ID (M0–M5) and the exact step that failed.
2. Build: `git rev-parse --short HEAD`, `cargo --version`, `rustc --version`, and whether the
   bundle was rebuilt after the last source change.
3. Host details for M1: FL Studio version, plugin format (VST3), sample rate, buffer size, and
   whether the project was playing.
4. Expected vs actual, with the log line or screenshot.
5. Reproduction steps, including the WAV file or a tiny project if relevant.

Open a new OpenSpec change for a failure; do **not** tick the failed source task and do **not**
"fix" it silently inside a docs-only change.

## Common pitfalls

- **`bash` opens WSL instead of the script.** Use `scripts/check-isolation.ps1` (it locates Git for Windows), or call `"C:\Program Files\Git\bin\bash.exe" scripts/check-isolation.sh` directly.
- **Plugin missing in FL Studio.** Make sure the whole `Notefy.vst3` folder was copied, not the
  inner `.vst3` binary; rescan in the Plugin Manager and restart FL Studio if the cache is stale.
- **First build is slow.** The pinned nih-plug / eframe dependencies take several minutes on a
  cold target directory; do not interpret the delay as a hang.
- **A stale bundle.** FL Studio loads the file from `C:\Program Files\Common Files\VST3`. After a
  rebuild, close the project/editor and copy the bundle again — `target\bundled` is not what the
  host loads.
- **No display.** M2/M4 cannot be faked. Mark them blocked and hand them to the user.
