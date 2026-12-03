# Spec Delta

## Purpose

Defines per-setting reset controls in the Settings drawer and the top-right loading indicator shown while settings changes re-analyze the recorded audio.

## ADDED Requirements

### Requirement: Per-setting reset restores the parameter default
The Settings drawer SHALL show a compact `"Reset"` button next to a setting only while that setting's value differs from its parameter default. Clicking `"Reset"` SHALL restore the parameter to its default through the host parameter setter. `"Noise Gate"` and `"Min Note Duration"` resets SHALL also request an immediate preview and re-analysis update. Settings already at their default MUST NOT show a `"Reset"` button.

#### Scenario: Default settings show no reset buttons
- **WHEN** the Settings drawer opens with every parameter at its default value
- **THEN** no `"Reset"` button is rendered in the settings grid

#### Scenario: Changed setting shows a reset button
- **WHEN** a setting such as `"Noise Gate"` differs from its default
- **THEN** a `"Reset"` button is rendered on that setting's row with a pointing-hand hover cursor

#### Scenario: Reset restores the default and re-analyzes
- **WHEN** the user clicks `"Reset"` on a changed `"Noise Gate"` or `"Min Note Duration"` setting
- **THEN** the host parameter is set back to its default and the resulting preview/re-analysis is applied immediately

### Requirement: Re-analysis shows the top-right loading indicator
Starting a settings-triggered re-analysis of recorded audio SHALL show the same top-right `LoadingProgress` indicator used for dropped-in audio analysis, labeled with the analyzed clip name. Progress updates SHALL advance the indicator without clearing existing board events. Finishing or failing the re-analysis SHALL clear the indicator.

#### Scenario: Re-analysis start shows loading
- **WHEN** a detection setting changes and the re-analysis job starts
- **THEN** the snapshot's `loading` is `Some` with the clip label and existing events are preserved

#### Scenario: Re-analysis progress advances the indicator
- **WHEN** the background re-analysis reports progress
- **THEN** the loading indicator's `progress` is updated while the board events stay unchanged

#### Scenario: Re-analysis completion clears loading
- **WHEN** the re-analysis finishes or fails
- **THEN** the loading indicator is cleared
