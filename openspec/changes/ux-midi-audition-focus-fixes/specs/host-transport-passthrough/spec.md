# Spec Delta

## Purpose

Prevents `egui` buttons and toggles from retaining keyboard focus so host transport shortcuts (such as Spacebar play/stop in FL Studio) continue functioning after UI clicks.

## ADDED Requirements

### Requirement: Non-text widgets do not retain keyboard focus
After rendering any UI frame, `NotefyUi` and the plugin editor SHALL surrender `egui` keyboard focus (`Memory::surrender_focus`) for any focused widget, since Notefy has no text-entry widgets.

#### Scenario: Clicking a menu or toggle button leaves no widget focused
- **WHEN** the user clicks any button in the menu bar (`File`, `Follow Host`, `Auto-Focus`, `Clear`, `#`/`b`) or timeline (`|<`, offscreen pill, `Guitar Tab`)
- **THEN** at the end of the frame `ctx.memory(|m| m.focused())` SHALL be `None` and `ctx.wants_keyboard_input()` SHALL be `false`

#### Scenario: Spacebar is not consumed by egui after button click
- **WHEN** the user clicks a button and then presses `Key::Space`
- **THEN** no `egui` button SHALL activate from the Spacebar event and `ctx.wants_keyboard_input()` SHALL remain `false`
