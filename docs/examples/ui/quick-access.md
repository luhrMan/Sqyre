# Quick Access hub fans satellites without overlap

## Story

The edge hub radial fan lays out satellite buttons from the hub face without leaving the monitor or overlapping at high DPI.

## Rules

- Satellites fan inward from a right-edge hub.
- Near corners, satellites stay on the monitor.
- Hub buttons are disks; disabled hub emits nothing; relocate emits raw face only.
- Fan animation travels outward from the hub; dismiss token is reserved.

## Examples

- the one where the hub sits on the right edge → satellites fan inward  
  `Test: crates/sqyre-app/src/quick_access.rs::satellites_fan_inward_from_right_edge`
- the one where the hub is near a corner → satellites stay on-monitor  
  `Test: crates/sqyre-app/src/quick_access.rs::satellites_stay_on_monitor_near_corner`
- the one where DPI is high → satellites do not overlap  
  `Test: crates/sqyre-app/src/quick_access.rs::high_dpi_satellites_do_not_overlap`
- the one where the fan animates open → travel is outward from the hub  
  `Test: crates/sqyre-app/src/quick_access.rs::fan_animation_travels_out_from_hub`
- the one where the hub is disabled → no emissions  
  `Test: crates/sqyre-app/src/quick_access.rs::disabled_hub_emits_nothing`

## Questions

_(none)_

## Out of scope

- Overlay relocate editor mode (data editor)
- Recording suppressing the hub (see [recording-input.md](recording-input.md))
