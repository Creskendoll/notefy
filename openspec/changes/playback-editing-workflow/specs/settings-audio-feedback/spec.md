## ADDED Requirements

### Requirement: Min Note Duration audio preview

Adjusting `Min Note Duration` (`10.0..=200.0 ms`) SHALL play a sine tone at `a4_hz` with exact duration `min_note_ms / 1000.0` seconds (no `150 ms` floor clamp), gain `0.2`, and raised-cosine fade `min(5 ms, duration / 4)`. The preview MUST fire on slider release and at most once per `250 ms` while dragging.

#### Scenario: Short min note duration plays exact short tone
- **WHEN** the user sets `Min Note Duration` to `20 ms` at `48000 Hz` sample rate and releases the slider
- **THEN** a sine tone of `960` samples (`20.0 ms` ± `1` sample) at `a4_hz` with peak amplitude `0.2` (±`0.005`) and `5 ms` fade-in/out is queued to the audition ring

#### Scenario: Minimum 10 ms duration uses proportional fade without distortion
- **WHEN** `Min Note Duration` is set to `10 ms` at `48000 Hz` (`480` samples)
- **THEN** fade length is `min(5 ms, 2.5 ms) = 2.5 ms` (`120` samples), the first and last samples are `0.0`, and the midpoint reaches `0.2` (±`0.005`)

#### Scenario: Drag throttling prevents continuous audio flooding
- **WHEN** the user drags the `Min Note Duration` slider continuously for `600 ms`
- **THEN** the preview tone triggers at most once per `250 ms` during the drag plus once on release, without blocking or allocating on the audio thread

#### Scenario: Invalid sample rate or non-finite duration is safely ignored
- **WHEN** `min_note_ms` is `NaN`, `<= 0.0`, or `sample_rate <= 0.0`
- **THEN** no samples are pushed and no `NaN` or `inf` reaches the audio thread

### Requirement: Noise Gate audio preview

When the user adjusts the `Noise Gate` slider (`-80.0..=-20.0 dB`), the system SHALL play a `200 ms` pure sine-wave preview tone at the current `a4_hz` reference pitch with `5 ms` raised-cosine fade and linear peak amplitude `10_f32.powf(noise_gate_db / 20.0)` clamped to `[0.0001, 0.25]`. The preview MUST trigger on slider release and while dragging at most once every `250 ms` whenever the value has changed.

#### Scenario: Higher noise gate plays louder than lower noise gate
- **WHEN** `Noise Gate` is adjusted to `-20.0 dB` versus `-50.0 dB` at `48000 Hz`
- **THEN** the `-20.0 dB` preview has peak amplitude `0.100` (±`0.002`) and the `-50.0 dB` preview has peak amplitude `0.00316` (±`0.0002`), both lasting `200 ms` (`9600` samples ± `1`)

#### Scenario: Extreme noise gate values stay bounded and finite
- **WHEN** `Noise Gate` is at `-80.0 dB` or clamped outside `[-80.0, -20.0]`
- **THEN** peak amplitude stays within `[0.0001, 0.25]` and every sample is finite

#### Scenario: Settings preview does not disrupt active note playback
- **WHEN** full sequence playback is currently active and the user adjusts `Noise Gate` or `Min Note Duration`
- **THEN** active sequence playback stops and flushes before the preview tone plays so the preview is clearly audible without overlapping sequence audio
