---
tags:
  - tab_bar
  - appearance
---

# `tab_animation_duration_ms = 180`

{{since('nightly')}}

How long, in milliseconds, the [fancy tab bar](use_fancy_tab_bar.md) takes
to animate changes to its tabs:

* a tab that opens grows into place and fades in, and one that closes
  shrinks away and fades out, while the other tabs glide over to make room
  or fill the gap;
* tabs that are moved, by dragging them or with
  [MoveTab](../keyassignment/MoveTab.md), and tabs scrolled into view when
  there are too many to fit, slide to their new places, as does a dragged tab
  when it is let go;
* when another tab is activated, in half the time, the tabs' colors fade
  between the active and inactive styles, and with
  [connect_active_tab_to_pane](connect_active_tab_to_pane.md), the tab being
  left draws back up from the pane while the newly active tab reaches down to
  join it;
* an inactive tab's hover highlight fades in and out, in half the time.

Set it to `0` to turn the animations off. They are also off when
[animation_fps](animation_fps.md) is `1`.

```lua
config.tab_animation_duration_ms = 0
```
