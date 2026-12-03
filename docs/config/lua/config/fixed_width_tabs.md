---
tags:
  - appearance
  - tab_bar
---

# `fixed_width_tabs = true`

{{since('nightly')}}

When the [fancy tab bar](use_fancy_tab_bar.md) is in use, gives every tab the
same width, as web browsers such as Firefox do, rather than sizing each tab to
fit its title.

Tabs are [tab_max_width](tab_max_width.md) cells wide while there is room for
them. As more tabs are opened they all shrink evenly, down to
[tab_min_width](tab_min_width.md). Past that point the tab bar overflows: as
many tabs as fit are shown, with arrows at either end to scroll through the
rest, and the active tab is always kept in view.

When tabs get narrow, inactive tabs only show their close button while the
mouse is over them. After closing a tab with the mouse, the remaining tabs
keep their width until the mouse leaves the tab bar, so the next tab's close
button lands under the pointer.

Set it to `false` to size tabs to fit their titles:

```lua
config.fixed_width_tabs = false
```
