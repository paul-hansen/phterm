---
tags:
  - appearance
  - tab_bar
---

# `tab_min_width = 6`

{{since('nightly')}}

When [fixed_width_tabs](fixed_width_tabs.md) is enabled, the narrowest that a
tab may shrink to, in cells, before the tab bar overflows and shows scroll
arrows instead of shrinking the tabs any further. Close buttons are not
included.

```lua
config.tab_min_width = 10
```
