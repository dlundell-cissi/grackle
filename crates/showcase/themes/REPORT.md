# Report

`cargo xtask themes` writes this file. Changes by hand are lost. It lists what may need an override. Overrides and the themes in `showcase/` are not in here.

## Blue that isn't blue

In these themes `base.blue` has a hue below 205° or above 300° in OKLCH, or is grey. `info` is made from it, or from its bright version. The accent is the most readable of blue, magenta and cyan, so it may be from it too.

| Theme | `base.blue` | Looks | Hue | `info.background` | `primary.background` |
|---|---|---|---|---|---|
| Cobalt Neon | `#8ff586` | green | 142° | `#8ff586` | `#8ff586` |
| Desert | `#cd853f` | orange | 62° | `#87ceff` | `#ffdead` |
| Dracula | `#bd93f9` | purple | 302° | `#bd93f9` | `#8be9fd` |
| Elemental | `#497f7d` | teal | 193° | `#79d9d9` | `#497f7d` |
| Everforest | `#7fbbb3` | teal | 185° | `#7fbbb3` | `#83c092` |
| Fairyfloss | `#c2ffdf` | green | 162° | `#c2ffdf` | `#c2ffdf` |
| Foxnightly | `#66a05b` | green | 141° | `#7dae74` | `#66a05b` |
| Geohot | `#ff004e` | pink | 17° | `#ff598c` | `#06919a` |
| Gruvbox Dark | `#458588` | teal | 199° | `#83a598` | `#689d6a` |
| Gruvbox Dark Hard | `#458588` | teal | 199° | `#83a598` | `#689d6a` |
| Gruvbox Dark Medium | `#83a598` | teal | 170° | `#83a598` | `#8ec07c` |
| Gruvbox Dark Medium Forest | `#b8bb26` | yellow | 111° | `#b8bb26` | `#b8bb26` |
| Gruvbox Dark Pale | `#83adad` | teal | 196° | `#83adad` | `#83adad` |
| Gruvbox Dark Soft | `#83a598` | teal | 170° | `#8faea2` | `#8ec07c` |
| Gruvbox Light | `#458588` | teal | 199° | `#076678` | `#b16286` |
| Gruvbox Light Hard | `#458588` | teal | 199° | `#076678` | `#b16286` |
| Gruvbox Material Dark | `#7daea3` | teal | 179° | `#7daea3` | `#89b482` |
| Gruvbox Material Dark Hard | `#7daea3` | teal | 179° | `#7daea3` | `#89b482` |
| Gruvbox Material Dark Medium | `#7daea3` | teal | 179° | `#7daea3` | `#89b482` |
| Gruvbox Material Dark Soft | `#7daea3` | teal | 179° | `#84b2a8` | `#89b482` |
| Harper | `#489e48` | green | 144° | `#489e48` | `#f5bfd7` |
| IC Green PPL | `#2ec3b9` | teal | 188° | `#2ec3b9` | `#2ec3b9` |
| IC Orange PPL | `#bd6d00` | orange | 63° | `#ffbe55` | `#f79500` |
| Maia | `#16a085` | teal | 175° | `#5cbdaa` | `#00cccc` |
| Mathias | `#c48dff` | purple | 305° | `#c48dff` | `#67d9f0` |
| Misterioso | `#338f86` | teal | 186° | `#23d7d7` | `#23d7d7` |
| Mona Lisa | `#515c5d` | grey | 203° | `#9eb2b4` | `#588056` |
| Mono Amber | `#ff9400` | orange | 62° | `#ff9400` | `#ff9400` |
| Mono Green | `#0bff00` | green | 142° | `#0bff00` | `#0bff00` |
| Mono Red | `#ff3600` | red | 33° | `#ff3600` | `#ff3600` |
| Mono White | `#fafafa` | grey | 146° | `#fafafa` | `#fafafa` |
| Mono Yellow | `#ffd300` | yellow | 94° | `#ffd300` | `#ffd300` |
| Monokai Pro | `#fc9867` | orange | 46° | `#fc9867` | `#78dce8` |
| Monokai Pro Ristretto | `#f38d70` | red | 37° | `#f38d70` | `#85dacc` |
| Morada | `#bc0116` | red | 26° | `#de808b` | `#70a699` |
| N0Tch2K | `#657d3e` | green | 126° | `#98bd5e` | `#657d3e` |
| Pali | `#8f74ab` | purple | 306° | `#af9cc3` | `#748fab` |
| Predawn | `#81b2b1` | teal | 194° | `#81b2b1` | `#81b2b1` |
| Shaman | `#449a86` | teal | 176° | `#449a86` | `#449a86` |
| Slate | `#264b49` | teal | 191° | `#7ab0d2` | `#15ab9c` |
| Sweet Terminal | `#f69154` | orange | 50° | `#f69154` | `#f69154` |
| Synthwave Alpha | `#6e29ad` | purple | 303° | `#af89d2` | `#00b0b1` |
| Terminix Dark | `#225555` | teal | 195° | `#449da1` | `#5e8d87` |
| Twilight | `#44474a` | grey | 248° | `#8f9192` | `#b4be7c` |
| Vag | `#7139a8` | purple | 304° | `#aa88cb` | `#4378ac` |
| Wild Cherry | `#883cdc` | purple | 300° | `#ac77e7` | `#9450e0` |
| Wzoreck | `#fb976b` | orange | 44° | `#fcac89` | `#34e2e2` |

## Derived light colours

Gogh's bright colour is used for `base.*.light` if it differs from the normal one by 0.04 or more (ΔE in OKLCH). Here it doesn't, so it is made from the normal one. That is 707 colours in 160 of the 290 themes.

These are so close to white already that the two still look alike:

- Mono White: `base.red.light`, `#fafafa`
- Mono White: `base.green.light`, `#fafafa`
- Mono White: `base.yellow.light`, `#fafafa`
- Mono White: `base.blue.light`, `#fafafa`
- Mono White: `base.magenta.light`, `#fafafa`
- Mono White: `base.cyan.light`, `#fafafa`

| Theme | Key | Normal | Gogh's bright one | Derived |
|---|---|---|---|---|
| 3024 | `base.red.light` | `#db2d20` | `#db2d20` | `#ff5543` |
| 3024 | `base.green.light` | `#01a252` | `#01a252` | `#3fc270` |
| 3024 | `base.yellow.light` | `#fded02` | `#fded02` | `#fff9a8` |
| 3024 | `base.blue.light` | `#01a0e4` | `#01a0e4` | `#52c0ff` |
| 3024 | `base.magenta.light` | `#a16a94` | `#a16a94` | `#c188b3` |
| 3024 | `base.cyan.light` | `#b5e4f4` | `#b5e4f4` | `#e4f8ff` |
| Aci | `base.red.light` | `#ff0883` | `#ff1e8e` | `#ff7ba6` |
| Aci | `base.green.light` | `#83ff08` | `#8eff1e` | `#c1ffa2` |
| Aci | `base.yellow.light` | `#ff8308` | `#ff8e1e` | `#ffb788` |
| Aci | `base.blue.light` | `#0883ff` | `#1e8eff` | `#63a7ff` |
| Aci | `base.magenta.light` | `#8308ff` | `#8e1eff` | `#9864ff` |
| Aci | `base.cyan.light` | `#08ff83` | `#1eff8e` | `#acffc1` |
| Aco | `base.red.light` | `#ff0883` | `#ff1e8e` | `#ff7ba6` |
| Aco | `base.green.light` | `#83ff08` | `#8eff1e` | `#c1ffa2` |
| Aco | `base.yellow.light` | `#ff8308` | `#ff8e1e` | `#ffb788` |
| Aco | `base.blue.light` | `#0883ff` | `#1e8eff` | `#63a7ff` |
| Aco | `base.magenta.light` | `#8308ff` | `#8e1eff` | `#9864ff` |
| Aco | `base.cyan.light` | `#08ff83` | `#1eff8e` | `#acffc1` |
| Adventure | `base.yellow.light` | `#eebb6e` | `#ffb670` | `#ffe0b4` |
| Adventure | `base.cyan.light` | `#bdcfe5` | `#bdcfe5` | `#e2efff` |
| Afterglow | `base.red.light` | `#ac4142` | `#ac4142` | `#ce605e` |
| Afterglow | `base.green.light` | `#7e8e50` | `#7e8e50` | `#9cad6e` |
| Afterglow | `base.yellow.light` | `#e5b567` | `#e5b567` | `#ffd89a` |
| Afterglow | `base.blue.light` | `#6c99bb` | `#6c99bb` | `#8ab8db` |
| Afterglow | `base.magenta.light` | `#9f4e85` | `#9f4e85` | `#c06ca4` |
| Afterglow | `base.cyan.light` | `#7dd6cf` | `#7dd6cf` | `#9ef7f0` |
| Argonaut | `base.red.light` | `#ff000f` | `#ff2740` | `#ff7869` |
| Argonaut | `base.blue.light` | `#008df8` | `#0092ff` | `#63afff` |
| Arthur | `base.cyan.light` | `#b0c4de` | `#b0c4de` | `#d0e5ff` |
| Atom | `base.red.light` | `#fd5ff1` | `#fd5ff1` | `#ffa7f5` |
| Atom | `base.magenta.light` | `#b9b6fc` | `#b9b6fc` | `#dcdbff` |
| Atom | `base.cyan.light` | `#85befd` | `#85befd` | `#bfddff` |
| Aura | `base.yellow.light` | `#ffca85` | `#ffca85` | `#ffe5c6` |
| Aura | `base.blue.light` | `#a277ff` | `#a277ff` | `#bca4ff` |
| Aura | `base.magenta.light` | `#a277ff` | `#a277ff` | `#bca4ff` |
| Aura | `base.cyan.light` | `#61ffca` | `#61ffca` | `#bcffe3` |
| Ayu | `base.red.light` | `#ea6c73` | `#f07178` | `#ff9699` |
| Ayu | `base.yellow.light` | `#f9af4f` | `#ffb454` | `#ffd9ae` |
| Ayu | `base.blue.light` | `#53bdfa` | `#59c2ff` | `#a1daff` |
| Ayu | `base.magenta.light` | `#cda1fa` | `#d2a6ff` | `#e4ccff` |
| Ayu | `base.cyan.light` | `#90e1c6` | `#95e6cb` | `#bdffe8` |
| Ayu Mirage | `base.red.light` | `#ed8274` | `#f28779` | `#ffaca0` |
| Ayu Mirage | `base.yellow.light` | `#facc6e` | `#ffd173` | `#ffe9bf` |
| Ayu Mirage | `base.blue.light` | `#6dcbfa` | `#73d0ff` | `#b9e6ff` |
| Ayu Mirage | `base.magenta.light` | `#dabafa` | `#dfbfff` | `#efe0ff` |
| Ayu Mirage | `base.cyan.light` | `#90e1c6` | `#95e6cb` | `#bdffe8` |
| Belafonte Day | `base.red.light` | `#be100e` | `#be100e` | `#fb5849` |
| Belafonte Day | `base.green.light` | `#858162` | `#858162` | `#b9b595` |
| Belafonte Day | `base.yellow.light` | `#eaa549` | `#eaa549` | `#ffddb6` |
| Belafonte Day | `base.blue.light` | `#426a79` | `#426a79` | `#739dad` |
| Belafonte Day | `base.magenta.light` | `#97522c` | `#97522c` | `#cf855e` |
| Belafonte Day | `base.cyan.light` | `#989a9c` | `#989a9c` | `#cdd0d2` |
| Belafonte Night | `base.red.light` | `#be100e` | `#be100e` | `#e23f33` |
| Belafonte Night | `base.green.light` | `#858162` | `#858162` | `#a39f7f` |
| Belafonte Night | `base.yellow.light` | `#eaa549` | `#eaa549` | `#ffca8a` |
| Belafonte Night | `base.blue.light` | `#426a79` | `#426a79` | `#5f8797` |
| Belafonte Night | `base.magenta.light` | `#97522c` | `#97522c` | `#b76f49` |
| Belafonte Night | `base.cyan.light` | `#989a9c` | `#989a9c` | `#b7b9bb` |
| Bim | `base.cyan.light` | `#5eeea0` | `#81eeb2` | `#bfffd6` |
| Borland | `base.yellow.light` | `#ffffb6` | `#ffffcc` | `#fcfdd9` |
| Brogrammer | `base.green.light` | `#2dc55e` | `#1dd361` | `#58e67d` |
| Brogrammer | `base.yellow.light` | `#ecba0f` | `#f3bd09` | `#ffde8b` |
| Brogrammer | `base.blue.light` | `#2a84d2` | `#1081d6` | `#4da3f4` |
| Brogrammer | `base.magenta.light` | `#4e5ab7` | `#5350b9` | `#6978d8` |
| Brogrammer | `base.cyan.light` | `#1081d6` | `#0f7ddb` | `#3da1f8` |
| C64 | `base.red.light` | `#883932` | `#883932` | `#a8564d` |
| C64 | `base.green.light` | `#55a049` | `#55a049` | `#74c068` |
| C64 | `base.yellow.light` | `#bfce72` | `#bfce72` | `#dfef92` |
| C64 | `base.blue.light` | `#40318d` | `#40318d` | `#594fad` |
| C64 | `base.magenta.light` | `#8b3f96` | `#8b3f96` | `#ab5db6` |
| C64 | `base.cyan.light` | `#67b6bd` | `#67b6bd` | `#87d6dd` |
| Catppuccin Frappe | `base.red.light` | `#e78284` | `#e67172` | `#ffa8a8` |
| Catppuccin Latte | `base.red.light` | `#d20f39` | `#de293e` | `#ff7077` |
| Chameleon | `base.red.light` | `#cc231c` | `#cc231c` | `#f04b3e` |
| Chameleon | `base.green.light` | `#689d69` | `#689d69` | `#86bd87` |
| Chameleon | `base.yellow.light` | `#d79922` | `#d79922` | `#f9b94c` |
| Chameleon | `base.blue.light` | `#366b71` | `#366b71` | `#54898f` |
| Chameleon | `base.magenta.light` | `#4e5165` | `#4e5165` | `#6a6d82` |
| Chameleon | `base.cyan.light` | `#458587` | `#458587` | `#64a4a6` |
| CLRS | `base.red.light` | `#f8282a` | `#fb0416` | `#ffa095` |
| Cobalt Neon | `base.yellow.light` | `#e9e75c` | `#e9f06d` | `#ffffa3` |
| Cobalt2 | `base.red.light` | `#ff0000` | `#f40e17` | `#ff7866` |
| Cobalt2 | `base.green.light` | `#38de21` | `#3bd01d` | `#6aff59` |
| Colorcli | `base.red.light` | `#d70000` | `#d70000` | `#ff7463` |
| Dark Pastel | `base.red.light` | `#ff5555` | `#ff5555` | `#ff968f` |
| Dark Pastel | `base.green.light` | `#55ff55` | `#55ff55` | `#b9ffb4` |
| Dark Pastel | `base.yellow.light` | `#ffff55` | `#ffff55` | `#fdffac` |
| Dark Pastel | `base.blue.light` | `#5555ff` | `#5555ff` | `#7584ff` |
| Dark Pastel | `base.magenta.light` | `#ff55ff` | `#ff55ff` | `#ffa6fc` |
| Dark Pastel | `base.cyan.light` | `#55ffff` | `#55ffff` | `#bbfffe` |
| Darkside | `base.yellow.light` | `#f2d42c` | `#efd64b` | `#fff1ae` |
| Darkside | `base.cyan.light` | `#1c98e8` | `#3d97e2` | `#5cb8ff` |
| Dissonance | `base.red.light` | `#dc322f` | `#dc322f` | `#ff5950` |
| Dissonance | `base.green.light` | `#56db3a` | `#56db3a` | `#7afd60` |
| Dissonance | `base.yellow.light` | `#ff8400` | `#ff8400` | `#ffb888` |
| Dissonance | `base.blue.light` | `#0084d4` | `#0084d4` | `#39a4f6` |
| Dissonance | `base.magenta.light` | `#b729d9` | `#b729d9` | `#d852fb` |
| Dissonance | `base.cyan.light` | `#ccccff` | `#ccccff` | `#e7e8ff` |
| Dracula | `base.green.light` | `#50fa7b` | `#69ff94` | `#b6ffc0` |
| Dracula | `base.yellow.light` | `#f1fa8c` | `#ffffa5` | `#f8ffbf` |
| Elic | `base.yellow.light` | `#ffc005` | `#ffd00a` | `#ffe2a6` |
| Elio | `base.yellow.light` | `#ffc005` | `#ffd00a` | `#ffe2a6` |
| Everblush | `base.red.light` | `#e57474` | `#ef7e7e` | `#ff9a98` |
| Everblush | `base.green.light` | `#8ccf7e` | `#96d988` | `#acf09d` |
| Everblush | `base.blue.light` | `#67b0e8` | `#71baf2` | `#93cfff` |
| Everblush | `base.magenta.light` | `#c47fd5` | `#ce89df` | `#e59ef6` |
| Everforest | `base.red.light` | `#e67e80` | `#e67e80` | `#ffa4a4` |
| Everforest | `base.green.light` | `#a7c080` | `#a7c080` | `#c7e19f` |
| Everforest | `base.yellow.light` | `#dbbc7f` | `#dbbc7f` | `#fcdc9e` |
| Everforest | `base.blue.light` | `#7fbbb3` | `#7fbbb3` | `#9edbd3` |
| Everforest | `base.magenta.light` | `#d699b6` | `#d699b6` | `#f8b8d6` |
| Everforest | `base.cyan.light` | `#83c092` | `#83c092` | `#a2e1b1` |
| Fairyfloss | `base.green.light` | `#c2ffdf` | `#c2ffdf` | `#e2ffef` |
| Fairyfloss | `base.blue.light` | `#c2ffdf` | `#c2ffdf` | `#e2ffef` |
| Fairyfloss | `base.magenta.light` | `#ffb8d1` | `#ffb8d1` | `#ffdee9` |
| Fairyfloss | `base.cyan.light` | `#c5a3ff` | `#c5a3ff` | `#deceff` |
| Flat Remix | `base.blue.light` | `#367bf0` | `#277fff` | `#649eff` |
| Flatland | `base.magenta.light` | `#695abc` | `#695abc` | `#8578dd` |
| Flatland | `base.cyan.light` | `#d63865` | `#d63865` | `#fa5b82` |
| Freya | `base.green.light` | `#859900` | `#859900` | `#a3b93a` |
| Freya | `base.yellow.light` | `#b58900` | `#b58900` | `#d5a83a` |
| Freya | `base.blue.light` | `#268bd2` | `#268bd2` | `#4cabf4` |
| Freya | `base.cyan.light` | `#2aa198` | `#2aa198` | `#52c1b7` |
| Front End Delight | `base.red.light` | `#f8511b` | `#f74319` | `#ff8d6e` |
| Geohot | `base.yellow.light` | `#ada110` | `#ada110` | `#cdc142` |
| Google | `base.red.light` | `#cc342b` | `#cc342b` | `#f0574a` |
| Google | `base.green.light` | `#198844` | `#198844` | `#42a761` |
| Google | `base.yellow.light` | `#fba922` | `#fba922` | `#ffd5a0` |
| Google | `base.blue.light` | `#3971ed` | `#3971ed` | `#6194ff` |
| Google | `base.magenta.light` | `#a36ac7` | `#a36ac7` | `#c389e8` |
| Google | `base.cyan.light` | `#3971ed` | `#3971ed` | `#6194ff` |
| Grass | `base.red.light` | `#bb0000` | `#bb0000` | `#df392c` |
| Grass | `base.green.light` | `#00bb00` | `#00bb00` | `#44dc3e` |
| Grass | `base.yellow.light` | `#e7b000` | `#e7b000` | `#ffd370` |
| Gruvbox Dark Medium | `base.red.light` | `#fb4934` | `#fb4934` | `#ff8b78` |
| Gruvbox Dark Medium | `base.green.light` | `#b8bb26` | `#b8bb26` | `#d8dc51` |
| Gruvbox Dark Medium | `base.yellow.light` | `#fabd2f` | `#fabd2f` | `#ffe1aa` |
| Gruvbox Dark Medium | `base.blue.light` | `#83a598` | `#83a598` | `#a2c5b7` |
| Gruvbox Dark Medium | `base.magenta.light` | `#d3869b` | `#d3869b` | `#f5a5ba` |
| Gruvbox Dark Medium | `base.cyan.light` | `#8ec07c` | `#8ec07c` | `#ade19b` |
| Gruvbox Dark Medium Forest | `base.red.light` | `#fb4934` | `#fb4934` | `#ff8b78` |
| Gruvbox Dark Medium Forest | `base.green.light` | `#b8bb26` | `#b8bb26` | `#d8dc51` |
| Gruvbox Dark Medium Forest | `base.yellow.light` | `#fabd2f` | `#fabd2f` | `#ffe1aa` |
| Gruvbox Dark Medium Forest | `base.blue.light` | `#b8bb26` | `#b8bb26` | `#d8dc51` |
| Gruvbox Dark Medium Forest | `base.magenta.light` | `#96bda2` | `#96bda2` | `#b5ddc1` |
| Gruvbox Dark Medium Forest | `base.cyan.light` | `#5f6c1f` | `#5f6c1f` | `#7c8a3f` |
| Gruvbox Dark Pale | `base.red.light` | `#d75f5f` | `#d75f5f` | `#fa7e7c` |
| Gruvbox Dark Pale | `base.green.light` | `#afaf00` | `#afaf00` | `#cecf40` |
| Gruvbox Dark Pale | `base.yellow.light` | `#ffaf00` | `#ffaf00` | `#ffd79f` |
| Gruvbox Dark Pale | `base.blue.light` | `#83adad` | `#83adad` | `#a2cdcd` |
| Gruvbox Dark Pale | `base.magenta.light` | `#d485ad` | `#d485ad` | `#f6a4cd` |
| Gruvbox Dark Pale | `base.cyan.light` | `#85ad85` | `#85ad85` | `#a4cda4` |
| Gruvbox Dark Soft | `base.red.light` | `#fb4934` | `#fb4934` | `#ff8b78` |
| Gruvbox Dark Soft | `base.green.light` | `#b8bb26` | `#b8bb26` | `#d8dc51` |
| Gruvbox Dark Soft | `base.yellow.light` | `#fabd2f` | `#fabd2f` | `#ffe1aa` |
| Gruvbox Dark Soft | `base.blue.light` | `#83a598` | `#83a598` | `#a2c5b7` |
| Gruvbox Dark Soft | `base.magenta.light` | `#d3869b` | `#d3869b` | `#f5a5ba` |
| Gruvbox Dark Soft | `base.cyan.light` | `#8ec07c` | `#8ec07c` | `#ade19b` |
| Gruvbox Light Medium | `base.red.light` | `#9d0006` | `#9d0006` | `#d94c40` |
| Gruvbox Light Medium | `base.green.light` | `#79740e` | `#79740e` | `#aca84e` |
| Gruvbox Light Medium | `base.yellow.light` | `#b57614` | `#b57614` | `#edab56` |
| Gruvbox Light Medium | `base.blue.light` | `#076678` | `#076678` | `#4b99ac` |
| Gruvbox Light Medium | `base.magenta.light` | `#8f3f71` | `#8f3f71` | `#c771a4` |
| Gruvbox Light Medium | `base.cyan.light` | `#427b58` | `#427b58` | `#75af8a` |
| Gruvbox Light Soft | `base.red.light` | `#9d0006` | `#9d0006` | `#d94c40` |
| Gruvbox Light Soft | `base.green.light` | `#79740e` | `#79740e` | `#aca84e` |
| Gruvbox Light Soft | `base.yellow.light` | `#b57614` | `#b57614` | `#edab56` |
| Gruvbox Light Soft | `base.blue.light` | `#076678` | `#076678` | `#4b99ac` |
| Gruvbox Light Soft | `base.magenta.light` | `#8f3f71` | `#8f3f71` | `#c771a4` |
| Gruvbox Light Soft | `base.cyan.light` | `#427b58` | `#427b58` | `#75af8a` |
| Gruvbox Material | `base.green.light` | `#c1d041` | `#c1d041` | `#e1f167` |
| Gruvbox Material | `base.yellow.light` | `#eecf75` | `#eecf75` | `#fff0c6` |
| Gruvbox Material | `base.magenta.light` | `#fd9bc1` | `#fd9bc1` | `#ffcfe0` |
| Gruvbox Material Dark | `base.red.light` | `#ea6962` | `#ea6962` | `#ff948b` |
| Gruvbox Material Dark | `base.green.light` | `#a9b665` | `#a9b665` | `#c9d684` |
| Gruvbox Material Dark | `base.yellow.light` | `#d8a657` | `#d8a657` | `#f9c677` |
| Gruvbox Material Dark | `base.blue.light` | `#7daea3` | `#7daea3` | `#9ccec2` |
| Gruvbox Material Dark | `base.magenta.light` | `#d3869b` | `#d3869b` | `#f5a5ba` |
| Gruvbox Material Dark | `base.cyan.light` | `#89b482` | `#89b482` | `#a8d4a1` |
| Gruvbox Material Dark Hard | `base.red.light` | `#ea6962` | `#ea6962` | `#ff948b` |
| Gruvbox Material Dark Hard | `base.green.light` | `#a9b665` | `#a9b665` | `#c9d684` |
| Gruvbox Material Dark Hard | `base.yellow.light` | `#d8a657` | `#d8a657` | `#f9c677` |
| Gruvbox Material Dark Hard | `base.blue.light` | `#7daea3` | `#7daea3` | `#9ccec2` |
| Gruvbox Material Dark Hard | `base.magenta.light` | `#d3869b` | `#d3869b` | `#f5a5ba` |
| Gruvbox Material Dark Hard | `base.cyan.light` | `#89b482` | `#89b482` | `#a8d4a1` |
| Gruvbox Material Dark Medium | `base.red.light` | `#ea6962` | `#ea6962` | `#ff948b` |
| Gruvbox Material Dark Medium | `base.green.light` | `#a9b665` | `#a9b665` | `#c9d684` |
| Gruvbox Material Dark Medium | `base.yellow.light` | `#d8a657` | `#d8a657` | `#f9c677` |
| Gruvbox Material Dark Medium | `base.blue.light` | `#7daea3` | `#7daea3` | `#9ccec2` |
| Gruvbox Material Dark Medium | `base.magenta.light` | `#d3869b` | `#d3869b` | `#f5a5ba` |
| Gruvbox Material Dark Medium | `base.cyan.light` | `#89b482` | `#89b482` | `#a8d4a1` |
| Gruvbox Material Dark Soft | `base.red.light` | `#ea6962` | `#ea6962` | `#ff948b` |
| Gruvbox Material Dark Soft | `base.green.light` | `#a9b665` | `#a9b665` | `#c9d684` |
| Gruvbox Material Dark Soft | `base.yellow.light` | `#d8a657` | `#d8a657` | `#f9c677` |
| Gruvbox Material Dark Soft | `base.blue.light` | `#7daea3` | `#7daea3` | `#9ccec2` |
| Gruvbox Material Dark Soft | `base.magenta.light` | `#d3869b` | `#d3869b` | `#f5a5ba` |
| Gruvbox Material Dark Soft | `base.cyan.light` | `#89b482` | `#89b482` | `#a8d4a1` |
| Gruvbox Material Light | `base.red.light` | `#c14a4a` | `#c14a4a` | `#fd7f7c` |
| Gruvbox Material Light | `base.green.light` | `#6c782e` | `#6c782e` | `#9eac62` |
| Gruvbox Material Light | `base.yellow.light` | `#b47109` | `#b47109` | `#eca651` |
| Gruvbox Material Light | `base.blue.light` | `#45707a` | `#45707a` | `#77a3ae` |
| Gruvbox Material Light | `base.magenta.light` | `#945e80` | `#945e80` | `#ca90b4` |
| Gruvbox Material Light | `base.cyan.light` | `#4c7a5d` | `#4c7a5d` | `#7eae8f` |
| Gruvbox Material Light Hard | `base.red.light` | `#c14a4a` | `#c14a4a` | `#fd7f7c` |
| Gruvbox Material Light Hard | `base.green.light` | `#6c782e` | `#6c782e` | `#9eac62` |
| Gruvbox Material Light Hard | `base.yellow.light` | `#b47109` | `#b47109` | `#eca651` |
| Gruvbox Material Light Hard | `base.blue.light` | `#45707a` | `#45707a` | `#77a3ae` |
| Gruvbox Material Light Hard | `base.magenta.light` | `#945e80` | `#945e80` | `#ca90b4` |
| Gruvbox Material Light Hard | `base.cyan.light` | `#4c7a5d` | `#4c7a5d` | `#7eae8f` |
| Gruvbox Material Light Medium | `base.red.light` | `#c14a4a` | `#c14a4a` | `#fd7f7c` |
| Gruvbox Material Light Medium | `base.green.light` | `#6c782e` | `#6c782e` | `#9eac62` |
| Gruvbox Material Light Medium | `base.yellow.light` | `#b47109` | `#b47109` | `#eca651` |
| Gruvbox Material Light Medium | `base.blue.light` | `#45707a` | `#45707a` | `#77a3ae` |
| Gruvbox Material Light Medium | `base.magenta.light` | `#945e80` | `#945e80` | `#ca90b4` |
| Gruvbox Material Light Medium | `base.cyan.light` | `#4c7a5d` | `#4c7a5d` | `#7eae8f` |
| Gruvbox Material Light Soft | `base.red.light` | `#c14a4a` | `#c14a4a` | `#fd7f7c` |
| Gruvbox Material Light Soft | `base.green.light` | `#6c782e` | `#6c782e` | `#9eac62` |
| Gruvbox Material Light Soft | `base.yellow.light` | `#b47109` | `#b47109` | `#eca651` |
| Gruvbox Material Light Soft | `base.blue.light` | `#45707a` | `#45707a` | `#77a3ae` |
| Gruvbox Material Light Soft | `base.magenta.light` | `#945e80` | `#945e80` | `#ca90b4` |
| Gruvbox Material Light Soft | `base.cyan.light` | `#4c7a5d` | `#4c7a5d` | `#7eae8f` |
| Hardcore | `base.blue.light` | `#66d9ef` | `#66d9ef` | `#b7f3ff` |
| Hardcore | `base.magenta.light` | `#9e6ffe` | `#9e6ffe` | `#b79dff` |
| Harper | `base.red.light` | `#f8b63f` | `#f8b63f` | `#ffdfae` |
| Harper | `base.green.light` | `#7fb5e1` | `#7fb5e1` | `#a2d5ff` |
| Harper | `base.yellow.light` | `#d6da25` | `#d6da25` | `#f7fc56` |
| Harper | `base.blue.light` | `#489e48` | `#489e48` | `#68be66` |
| Harper | `base.magenta.light` | `#b296c6` | `#b296c6` | `#d2b5e7` |
| Harper | `base.cyan.light` | `#f5bfd7` | `#f5bfd7` | `#ffe4f0` |
| Horizon | `base.red.light` | `#e95678` | `#ec6a88` | `#ff849b` |
| Horizon | `base.green.light` | `#29d398` | `#3fdaa4` | `#59f4b7` |
| Horizon | `base.yellow.light` | `#fab795` | `#fbc3a7` | `#ffdece` |
| Horizon | `base.blue.light` | `#26bbd9` | `#3fc4de` | `#54dcfa` |
| Horizon | `base.magenta.light` | `#ee64ac` | `#f075b5` | `#ff95c8` |
| Horizon | `base.cyan.light` | `#59e1e3` | `#6be4e6` | `#9bfeff` |
| Hurtado | `base.green.light` | `#a5e055` | `#a5df55` | `#caff8c` |
| Hurtado | `base.yellow.light` | `#fbe74a` | `#fbe84a` | `#fff7b7` |
| Hurtado | `base.cyan.light` | `#86e9fe` | `#86eafe` | `#ccf6ff` |
| Ibm 3270 (High Contrast) | `base.yellow.light` | `#ffff00` | `#ffff00` | `#fcffa3` |
| IR Black | `base.yellow.light` | `#fffeb7` | `#ffffcc` | `#fcfcd9` |
| Kanagawa | `base.red.light` | `#c34043` | `#c34043` | `#e66060` |
| Kanagawa | `base.green.light` | `#76946a` | `#76946a` | `#94b388` |
| Kanagawa | `base.yellow.light` | `#c0a36e` | `#c0a36e` | `#e0c38d` |
| Kanagawa | `base.blue.light` | `#7e9cd8` | `#7e9cd8` | `#9cbcfa` |
| Kanagawa | `base.magenta.light` | `#957fb8` | `#957fb8` | `#b49dd9` |
| Kanagawa | `base.cyan.light` | `#6a9589` | `#6a9589` | `#88b4a8` |
| Linux Vt | `base.red.light` | `#aa0000` | `#aa0000` | `#cd3629` |
| Linux Vt | `base.green.light` | `#00aa00` | `#00aa00` | `#40cb3a` |
| Linux Vt | `base.yellow.light` | `#ffff55` | `#ffff55` | `#fdffac` |
| Linux Vt | `base.blue.light` | `#5555ff` | `#5555ff` | `#7584ff` |
| Linux Vt | `base.magenta.light` | `#ff55ff` | `#ff55ff` | `#ffa6fc` |
| Linux Vt | `base.cyan.light` | `#00aaaa` | `#00aaaa` | `#43caca` |
| Liquid Carbon | `base.red.light` | `#ff3030` | `#ff3030` | `#ff8376` |
| Liquid Carbon | `base.green.light` | `#559a70` | `#559a70` | `#74b98e` |
| Liquid Carbon | `base.yellow.light` | `#ccac00` | `#ccac00` | `#edcc41` |
| Liquid Carbon | `base.blue.light` | `#0099cc` | `#0099cc` | `#3fb9ed` |
| Liquid Carbon | `base.magenta.light` | `#cc69c8` | `#cc69c8` | `#ee88e9` |
| Liquid Carbon | `base.cyan.light` | `#7ac4cc` | `#7ac4cc` | `#9ae5ed` |
| Liquid Carbon Transparent | `base.red.light` | `#ff3030` | `#ff3030` | `#ff8376` |
| Liquid Carbon Transparent | `base.green.light` | `#559a70` | `#559a70` | `#74b98e` |
| Liquid Carbon Transparent | `base.yellow.light` | `#ccac00` | `#ccac00` | `#edcc41` |
| Liquid Carbon Transparent | `base.blue.light` | `#0099cc` | `#0099cc` | `#3fb9ed` |
| Liquid Carbon Transparent | `base.magenta.light` | `#cc69c8` | `#cc69c8` | `#ee88e9` |
| Liquid Carbon Transparent | `base.cyan.light` | `#7ac4cc` | `#7ac4cc` | `#9ae5ed` |
| Maia | `base.yellow.light` | `#4c4f4d` | `#4e524f` | `#686b69` |
| Maia | `base.magenta.light` | `#43746a` | `#487d72` | `#609287` |
| Maia | `base.cyan.light` | `#00cccc` | `#00d1d1` | `#4beded` |
| Misterioso | `base.red.light` | `#ff4242` | `#ff3242` | `#ff8b82` |
| Misterioso | `base.yellow.light` | `#ffad29` | `#ffb929` | `#ffd8a7` |
| Mono Amber | `base.red.light` | `#ff9400` | `#ff9400` | `#ffc592` |
| Mono Amber | `base.green.light` | `#ff9400` | `#ff9400` | `#ffc592` |
| Mono Amber | `base.yellow.light` | `#ff9400` | `#ff9400` | `#ffc592` |
| Mono Amber | `base.blue.light` | `#ff9400` | `#ff9400` | `#ffc592` |
| Mono Amber | `base.magenta.light` | `#ff9400` | `#ff9400` | `#ffc592` |
| Mono Amber | `base.cyan.light` | `#ff9400` | `#ff9400` | `#ffc592` |
| Mono Cyan | `base.red.light` | `#00ccff` | `#00ccff` | `#a2e5ff` |
| Mono Cyan | `base.green.light` | `#00ccff` | `#00ccff` | `#a2e5ff` |
| Mono Cyan | `base.yellow.light` | `#00ccff` | `#00ccff` | `#a2e5ff` |
| Mono Cyan | `base.blue.light` | `#00ccff` | `#00ccff` | `#a2e5ff` |
| Mono Cyan | `base.magenta.light` | `#00ccff` | `#00ccff` | `#a2e5ff` |
| Mono Cyan | `base.cyan.light` | `#00ccff` | `#00ccff` | `#a2e5ff` |
| Mono Green | `base.red.light` | `#0bff00` | `#0bff00` | `#a7ffa0` |
| Mono Green | `base.green.light` | `#0bff00` | `#0bff00` | `#a7ffa0` |
| Mono Green | `base.yellow.light` | `#0bff00` | `#0bff00` | `#a7ffa0` |
| Mono Green | `base.blue.light` | `#0bff00` | `#0bff00` | `#a7ffa0` |
| Mono Green | `base.magenta.light` | `#0bff00` | `#0bff00` | `#a7ffa0` |
| Mono Green | `base.cyan.light` | `#0bff00` | `#0bff00` | `#a7ffa0` |
| Mono Red | `base.red.light` | `#ff3600` | `#ff3600` | `#ff856c` |
| Mono Red | `base.green.light` | `#ff3600` | `#ff3600` | `#ff856c` |
| Mono Red | `base.yellow.light` | `#ff3600` | `#ff3600` | `#ff856c` |
| Mono Red | `base.blue.light` | `#ff3600` | `#ff3600` | `#ff856c` |
| Mono Red | `base.magenta.light` | `#ff3600` | `#ff3600` | `#ff856c` |
| Mono Red | `base.cyan.light` | `#ff3600` | `#ff3600` | `#ff856c` |
| Mono White | `base.red.light` | `#fafafa` | `#fafafa` | `#fafafa` |
| Mono White | `base.green.light` | `#fafafa` | `#fafafa` | `#fafafa` |
| Mono White | `base.yellow.light` | `#fafafa` | `#fafafa` | `#fafafa` |
| Mono White | `base.blue.light` | `#fafafa` | `#fafafa` | `#fafafa` |
| Mono White | `base.magenta.light` | `#fafafa` | `#fafafa` | `#fafafa` |
| Mono White | `base.cyan.light` | `#fafafa` | `#fafafa` | `#fafafa` |
| Mono Yellow | `base.red.light` | `#ffd300` | `#ffd300` | `#ffeaa4` |
| Mono Yellow | `base.green.light` | `#ffd300` | `#ffd300` | `#ffeaa4` |
| Mono Yellow | `base.yellow.light` | `#ffd300` | `#ffd300` | `#ffeaa4` |
| Mono Yellow | `base.blue.light` | `#ffd300` | `#ffd300` | `#ffeaa4` |
| Mono Yellow | `base.magenta.light` | `#ffd300` | `#ffd300` | `#ffeaa4` |
| Mono Yellow | `base.cyan.light` | `#ffd300` | `#ffd300` | `#ffeaa4` |
| Monokai Dark | `base.red.light` | `#f92672` | `#f92672` | `#ff7a99` |
| Monokai Dark | `base.green.light` | `#a6e22e` | `#a6e22e` | `#cfff88` |
| Monokai Dark | `base.yellow.light` | `#f4bf75` | `#f4bf75` | `#ffe6c5` |
| Monokai Dark | `base.blue.light` | `#66d9ef` | `#66d9ef` | `#b7f3ff` |
| Monokai Dark | `base.magenta.light` | `#ae81ff` | `#ae81ff` | `#c7aeff` |
| Monokai Dark | `base.cyan.light` | `#2aa198` | `#2aa198` | `#52c1b7` |
| Monokai Pro | `base.red.light` | `#ff6188` | `#ff6188` | `#ffa0b1` |
| Monokai Pro | `base.green.light` | `#a9dc76` | `#a9dc76` | `#c9fd96` |
| Monokai Pro | `base.yellow.light` | `#ffd866` | `#ffd866` | `#ffedbc` |
| Monokai Pro | `base.blue.light` | `#fc9867` | `#fc9867` | `#ffc7ad` |
| Monokai Pro | `base.magenta.light` | `#ab9df2` | `#ab9df2` | `#cac2ff` |
| Monokai Pro | `base.cyan.light` | `#78dce8` | `#78dce8` | `#b9f7ff` |
| Monokai Pro Ristretto | `base.red.light` | `#fd6883` | `#fd6883` | `#ffa3ae` |
| Monokai Pro Ristretto | `base.green.light` | `#adda78` | `#adda78` | `#cdfb98` |
| Monokai Pro Ristretto | `base.yellow.light` | `#f9cc6c` | `#f9cc6c` | `#ffe9bc` |
| Monokai Pro Ristretto | `base.blue.light` | `#f38d70` | `#f38d70` | `#ffb9a5` |
| Monokai Pro Ristretto | `base.magenta.light` | `#a8a9eb` | `#a8a9eb` | `#c9cbff` |
| Monokai Pro Ristretto | `base.cyan.light` | `#85dacc` | `#85dacc` | `#a6fbed` |
| Monokai Soda | `base.red.light` | `#f4005f` | `#f4005f` | `#ff6b87` |
| Monokai Soda | `base.green.light` | `#98e024` | `#98e024` | `#beff70` |
| Monokai Soda | `base.blue.light` | `#9d65ff` | `#9d65ff` | `#b595ff` |
| Monokai Soda | `base.magenta.light` | `#f4005f` | `#f4005f` | `#ff6b87` |
| Monokai Soda | `base.cyan.light` | `#58d1eb` | `#58d1eb` | `#a1edff` |
| Neon Night | `base.red.light` | `#ff8e8e` | `#ff8e8e` | `#ffc2c0` |
| Neon Night | `base.green.light` | `#7efdd0` | `#7efdd0` | `#c5ffe7` |
| Neon Night | `base.yellow.light` | `#fcad3f` | `#fcad3f` | `#ffd9ac` |
| Neon Night | `base.blue.light` | `#69b4f9` | `#69b4f9` | `#a5d3ff` |
| Neon Night | `base.magenta.light` | `#dd92f6` | `#dd92f6` | `#efc1ff` |
| Neon Night | `base.cyan.light` | `#8ce8ff` | `#8ce8ff` | `#cbf4ff` |
| Neopolitan | `base.red.light` | `#800000` | `#800000` | `#a22d22` |
| Neopolitan | `base.green.light` | `#61ce3c` | `#61ce3c` | `#82f061` |
| Neopolitan | `base.yellow.light` | `#fbde2d` | `#fbde2d` | `#fff3b0` |
| Neopolitan | `base.blue.light` | `#253b76` | `#253b76` | `#3f5795` |
| Neopolitan | `base.magenta.light` | `#ff0080` | `#ff0080` | `#ff7aa3` |
| Neopolitan | `base.cyan.light` | `#8da6ce` | `#8da6ce` | `#acc6ef` |
| Neutron | `base.red.light` | `#b54036` | `#b54036` | `#d86053` |
| Neutron | `base.green.light` | `#5ab977` | `#5ab977` | `#7bda96` |
| Neutron | `base.yellow.light` | `#deb566` | `#deb566` | `#ffd587` |
| Neutron | `base.blue.light` | `#6a7c93` | `#6a7c93` | `#879ab2` |
| Neutron | `base.magenta.light` | `#a4799d` | `#a4799d` | `#c497bc` |
| Neutron | `base.cyan.light` | `#3f94a8` | `#3f94a8` | `#60b3c8` |
| Night Lion V2 | `base.blue.light` | `#64d0f0` | `#62cbe8` | `#aeebff` |
| Night Lion V2 | `base.cyan.light` | `#00dadf` | `#00ccd8` | `#5afbff` |
| Night Owl | `base.red.light` | `#ef5350` | `#ef5350` | `#ff877f` |
| Night Owl | `base.green.light` | `#22da6e` | `#22da6e` | `#56fc8e` |
| Night Owl | `base.blue.light` | `#82aaff` | `#82aaff` | `#b3ccff` |
| Night Owl | `base.magenta.light` | `#c792ea` | `#c792ea` | `#e2b8ff` |
| Nightfly | `base.yellow.light` | `#e3d18a` | `#ecc48d` | `#fff2bf` |
| Nightfly | `base.blue.light` | `#82aaff` | `#82aaff` | `#b3ccff` |
| Nightfly | `base.cyan.light` | `#7fdbca` | `#7fdbca` | `#a0fceb` |
| Nord | `base.red.light` | `#bf616a` | `#bf616a` | `#e17f87` |
| Nord | `base.green.light` | `#a3be8c` | `#a3be8c` | `#c3deab` |
| Nord | `base.yellow.light` | `#ebcb8b` | `#ebcb8b` | `#ffeecd` |
| Nord | `base.blue.light` | `#81a1c1` | `#81a1c1` | `#a0c1e2` |
| Nord | `base.magenta.light` | `#b48ead` | `#b48ead` | `#d4adcd` |
| Nord | `base.cyan.light` | `#88c0d0` | `#8fbcbb` | `#a8e0f1` |
| Novel | `base.red.light` | `#cc0000` | `#cc0000` | `#ff6554` |
| Novel | `base.green.light` | `#009600` | `#009600` | `#55cd4e` |
| Novel | `base.yellow.light` | `#d06b00` | `#d06b00` | `#ffa769` |
| Novel | `base.blue.light` | `#0000cc` | `#0000cc` | `#215dff` |
| Novel | `base.magenta.light` | `#cc00cc` | `#cc00cc` | `#ff6dfc` |
| Novel | `base.cyan.light` | `#0087cc` | `#0087cc` | `#5fbdff` |
| Ocean Dark | `base.red.light` | `#af4b57` | `#af4b57` | `#d16974` |
| Oceanic Next | `base.red.light` | `#db686b` | `#db686b` | `#fe8789` |
| Oceanic Next | `base.green.light` | `#a2c699` | `#a2c699` | `#c2e7b8` |
| Oceanic Next | `base.yellow.light` | `#f2ca73` | `#f2ca73` | `#ffedc7` |
| Oceanic Next | `base.blue.light` | `#7198c8` | `#7198c8` | `#8fb7e9` |
| Oceanic Next | `base.magenta.light` | `#bd96c2` | `#bd96c2` | `#ddb5e3` |
| Oceanic Next | `base.cyan.light` | `#74b1b2` | `#74b1b2` | `#93d1d2` |
| Omni | `base.red.light` | `#e96379` | `#e96379` | `#ff8e9d` |
| Omni | `base.green.light` | `#67e480` | `#67e480` | `#a5ffb2` |
| Omni | `base.yellow.light` | `#e89e64` | `#e89e64` | `#ffc395` |
| Omni | `base.blue.light` | `#78d1e1` | `#78d1e1` | `#a2f1ff` |
| Omni | `base.magenta.light` | `#988bc7` | `#988bc7` | `#b7aae8` |
| Omni | `base.cyan.light` | `#ff79c6` | `#ff79c6` | `#ffb6dc` |
| One Dark | `base.red.light` | `#e06c75` | `#e06c75` | `#ff8e95` |
| One Dark | `base.green.light` | `#98c379` | `#98c379` | `#b7e498` |
| One Dark | `base.yellow.light` | `#d19a66` | `#d19a66` | `#f2ba85` |
| One Dark | `base.blue.light` | `#61afef` | `#61afef` | `#95ceff` |
| One Dark | `base.magenta.light` | `#c678dd` | `#c678dd` | `#e797ff` |
| One Dark | `base.cyan.light` | `#56b6c2` | `#56b6c2` | `#77d6e3` |
| One Dark Classic - Cool | `base.red.light` | `#ef5f6b` | `#ef5f6b` | `#ff9094` |
| One Dark Classic - Cool | `base.green.light` | `#97ca72` | `#97ca72` | `#b6eb91` |
| One Dark Classic - Cool | `base.yellow.light` | `#ebc275` | `#ebc275` | `#ffe6b8` |
| One Dark Classic - Cool | `base.blue.light` | `#5ab0f6` | `#5ab0f6` | `#98cfff` |
| One Dark Classic - Cool | `base.magenta.light` | `#ca72e4` | `#ca72e4` | `#e797ff` |
| One Dark Classic - Cool | `base.cyan.light` | `#4dbdcb` | `#4dbdcb` | `#70deec` |
| One Dark Classic - Cool Light | `base.red.light` | `#ed4b3f` | `#ed4b3f` | `#ffa699` |
| One Dark Classic - Cool Light | `base.green.light` | `#45a345` | `#45a345` | `#7cda7a` |
| One Dark Classic - Cool Light | `base.yellow.light` | `#9c6600` | `#9c6600` | `#d39a4a` |
| One Dark Classic - Cool Light | `base.blue.light` | `#3775ff` | `#3775ff` | `#8eb4ff` |
| One Dark Classic - Cool Light | `base.magenta.light` | `#ac09ab` | `#ac09ab` | `#e657e3` |
| One Dark Classic - Cool Light | `base.cyan.light` | `#0084c4` | `#0084c4` | `#53bafd` |
| One Dark Classic - Dark | `base.red.light` | `#e86671` | `#e86671` | `#ff9096` |
| One Dark Classic - Dark | `base.green.light` | `#98c379` | `#98c379` | `#b7e498` |
| One Dark Classic - Dark | `base.yellow.light` | `#e5c07b` | `#e5c07b` | `#ffe2ae` |
| One Dark Classic - Dark | `base.blue.light` | `#61afef` | `#61afef` | `#95ceff` |
| One Dark Classic - Dark | `base.magenta.light` | `#c678dd` | `#c678dd` | `#e797ff` |
| One Dark Classic - Dark | `base.cyan.light` | `#56b6c2` | `#56b6c2` | `#77d6e3` |
| One Dark Classic - Darker | `base.red.light` | `#e55561` | `#e55561` | `#ff7f84` |
| One Dark Classic - Darker | `base.green.light` | `#8ebd6b` | `#8ebd6b` | `#adde8a` |
| One Dark Classic - Darker | `base.yellow.light` | `#e2b86b` | `#e2b86b` | `#ffda97` |
| One Dark Classic - Darker | `base.blue.light` | `#4fa6ed` | `#4fa6ed` | `#83c5ff` |
| One Dark Classic - Darker | `base.magenta.light` | `#bf68d9` | `#bf68d9` | `#e088fb` |
| One Dark Classic - Darker | `base.cyan.light` | `#48b0bd` | `#48b0bd` | `#6bd0dd` |
| One Dark Classic - Darker Light | `base.red.light` | `#d94c40` | `#d94c40` | `#ff9587` |
| One Dark Classic - Darker Light | `base.green.light` | `#479846` | `#479846` | `#7cce7a` |
| One Dark Classic - Darker Light | `base.yellow.light` | `#8f5f00` | `#8f5f00` | `#c59247` |
| One Dark Classic - Darker Light | `base.blue.light` | `#376ee8` | `#376ee8` | `#7fa9ff` |
| One Dark Classic - Darker Light | `base.magenta.light` | `#9c189a` | `#9c189a` | `#d558d1` |
| One Dark Classic - Darker Light | `base.cyan.light` | `#007bb2` | `#007bb2` | `#50b0ea` |
| One Dark Classic - Deep | `base.red.light` | `#f65866` | `#f65866` | `#ff9194` |
| One Dark Classic - Deep | `base.green.light` | `#8bcd5b` | `#8bcd5b` | `#aaee7c` |
| One Dark Classic - Deep | `base.yellow.light` | `#efbd5d` | `#efbd5d` | `#ffe2af` |
| One Dark Classic - Deep | `base.blue.light` | `#41a7fc` | `#41a7fc` | `#8ac6ff` |
| One Dark Classic - Deep | `base.magenta.light` | `#c75ae8` | `#c75ae8` | `#e285ff` |
| One Dark Classic - Deep | `base.cyan.light` | `#34bfd0` | `#34bfd0` | `#5ee0f1` |
| One Dark Classic - Deep Light | `base.red.light` | `#ea2f28` | `#ea2f28` | `#ff9587` |
| One Dark Classic - Deep Light | `base.green.light` | `#2c9c30` | `#2c9c30` | `#68d367` |
| One Dark Classic - Deep Light | `base.yellow.light` | `#975b00` | `#975b00` | `#ce8e47` |
| One Dark Classic - Deep Light | `base.blue.light` | `#2467ff` | `#2467ff` | `#7ea9ff` |
| One Dark Classic - Deep Light | `base.magenta.light` | `#a800a7` | `#a800a7` | `#e253df` |
| One Dark Classic - Deep Light | `base.cyan.light` | `#007bc1` | `#007bc1` | `#50b0fa` |
| One Dark Classic - Light | `base.red.light` | `#e45649` | `#e45649` | `#ffa599` |
| One Dark Classic - Light | `base.green.light` | `#50a14f` | `#50a14f` | `#86d883` |
| One Dark Classic - Light | `base.yellow.light` | `#986801` | `#986801` | `#ce9c4a` |
| One Dark Classic - Light | `base.blue.light` | `#4078f2` | `#4078f2` | `#8eb4ff` |
| One Dark Classic - Light | `base.magenta.light` | `#a626a4` | `#a626a4` | `#e062dc` |
| One Dark Classic - Light | `base.cyan.light` | `#0184bc` | `#0184bc` | `#53baf5` |
| One Dark Classic - Warm | `base.red.light` | `#e16d77` | `#e16d77` | `#ff9098` |
| One Dark Classic - Warm | `base.green.light` | `#99bc80` | `#99bc80` | `#b8dc9f` |
| One Dark Classic - Warm | `base.yellow.light` | `#dfbe81` | `#dfbe81` | `#ffdfa4` |
| One Dark Classic - Warm | `base.blue.light` | `#68aee8` | `#68aee8` | `#94cdff` |
| One Dark Classic - Warm | `base.magenta.light` | `#c27fd7` | `#c27fd7` | `#e39ef9` |
| One Dark Classic - Warm | `base.cyan.light` | `#5fafb9` | `#5fafb9` | `#7fcfd9` |
| One Dark Classic - Warm Light | `base.red.light` | `#db6052` | `#db6052` | `#ffa699` |
| One Dark Classic - Warm Light | `base.green.light` | `#599f58` | `#599f58` | `#8ed68b` |
| One Dark Classic - Warm Light | `base.yellow.light` | `#946a21` | `#946a21` | `#ca9d58` |
| One Dark Classic - Warm Light | `base.blue.light` | `#497be5` | `#497be5` | `#8eb4ff` |
| One Dark Classic - Warm Light | `base.magenta.light` | `#a0359d` | `#a0359d` | `#d96cd4` |
| One Dark Classic - Warm Light | `base.cyan.light` | `#2883b4` | `#2883b4` | `#63b8ec` |
| One Dark Classic - Warmer | `base.red.light` | `#de5d68` | `#de5d68` | `#ff7f87` |
| One Dark Classic - Warmer | `base.green.light` | `#8fb573` | `#8fb573` | `#aed592` |
| One Dark Classic - Warmer | `base.yellow.light` | `#dbb671` | `#dbb671` | `#fcd691` |
| One Dark Classic - Warmer | `base.blue.light` | `#57a5e5` | `#57a5e5` | `#80c5ff` |
| One Dark Classic - Warmer | `base.magenta.light` | `#bb70d2` | `#bb70d2` | `#dc8ff4` |
| One Dark Classic - Warmer | `base.cyan.light` | `#51a8b3` | `#51a8b3` | `#72c8d3` |
| One Dark Classic - Warmer Light | `base.red.light` | `#d0564a` | `#d0564a` | `#ff9587` |
| One Dark Classic - Warmer Light | `base.green.light` | `#50954f` | `#50954f` | `#84cb82` |
| One Dark Classic - Warmer Light | `base.yellow.light` | `#8b6115` | `#8b6115` | `#c0944f` |
| One Dark Classic - Warmer Light | `base.blue.light` | `#4071db` | `#4071db` | `#7fa9ff` |
| One Dark Classic - Warmer Light | `base.magenta.light` | `#962b94` | `#962b94` | `#ce62cb` |
| One Dark Classic - Warmer Light | `base.cyan.light` | `#1b7aab` | `#1b7aab` | `#59afe3` |
| One Dark Two | `base.green.light` | `#98c379` | `#a8cc8e` | `#b7e498` |
| One Dark Two | `base.yellow.light` | `#eac786` | `#edcf97` | `#ffeac5` |
| One Dark Two | `base.cyan.light` | `#62bac6` | `#78c4ce` | `#83dae7` |
| One Double Dark | `base.yellow.light` | `#e5c07b` | `#edc273` | `#ffe2ae` |
| One Double Light | `base.red.light` | `#e45649` | `#f24c2d` | `#ffa599` |
| One Half Black | `base.red.light` | `#e06c75` | `#e06c75` | `#ff8e95` |
| One Half Black | `base.green.light` | `#98c379` | `#98c379` | `#b7e498` |
| One Half Black | `base.yellow.light` | `#e5c07b` | `#e5c07b` | `#ffe2ae` |
| One Half Black | `base.blue.light` | `#61afef` | `#61afef` | `#95ceff` |
| One Half Black | `base.magenta.light` | `#c678dd` | `#c678dd` | `#e797ff` |
| One Half Black | `base.cyan.light` | `#56b6c2` | `#56b6c2` | `#77d6e3` |
| One Half Dark | `base.red.light` | `#e06c75` | `#e06c75` | `#ff8e95` |
| One Half Dark | `base.green.light` | `#98c379` | `#98c379` | `#b7e498` |
| One Half Dark | `base.yellow.light` | `#e5c07b` | `#e5c07b` | `#ffe2ae` |
| One Half Dark | `base.blue.light` | `#61afef` | `#61afef` | `#95ceff` |
| One Half Dark | `base.magenta.light` | `#c678dd` | `#c678dd` | `#e797ff` |
| One Half Dark | `base.cyan.light` | `#56b6c2` | `#56b6c2` | `#77d6e3` |
| One Light | `base.red.light` | `#da3e39` | `#da3e39` | `#ff8d82` |
| One Light | `base.green.light` | `#41933e` | `#41933e` | `#77c972` |
| One Light | `base.yellow.light` | `#855504` | `#855504` | `#ba8745` |
| One Light | `base.blue.light` | `#315eee` | `#315eee` | `#769eff` |
| One Light | `base.magenta.light` | `#930092` | `#930092` | `#cc4dc9` |
| One Light | `base.cyan.light` | `#0e6fad` | `#0e6fad` | `#50a3e5` |
| Oxocarbon Dark | `base.red.light` | `#ee5396` | `#ee5396` | `#ff87b5` |
| Oxocarbon Dark | `base.green.light` | `#42be65` | `#42be65` | `#66df84` |
| Oxocarbon Dark | `base.yellow.light` | `#ffe97b` | `#ffe97b` | `#fff5c1` |
| Oxocarbon Dark | `base.blue.light` | `#33b1ff` | `#33b1ff` | `#8fcfff` |
| Oxocarbon Dark | `base.magenta.light` | `#ff7eb6` | `#ff7eb6` | `#ffb8d3` |
| Oxocarbon Dark | `base.cyan.light` | `#3ddbd9` | `#3ddbd9` | `#68fdfa` |
| Palenight | `base.red.light` | `#f07178` | `#f07178` | `#ff9fa1` |
| Palenight | `base.green.light` | `#c3e88d` | `#c3e88d` | `#ebffd1` |
| Palenight | `base.blue.light` | `#82aaff` | `#82aaff` | `#b3ccff` |
| Panda | `base.red.light` | `#fb055a` | `#fb055a` | `#ff7488` |
| Panda | `base.green.light` | `#26ffd4` | `#26ffd4` | `#b3ffe9` |
| Panda | `base.blue.light` | `#5c9fff` | `#55adff` | `#95c1ff` |
| Panda | `base.cyan.light` | `#26ffd4` | `#26ffd4` | `#b3ffe9` |
| Paraiso Dark | `base.red.light` | `#ef6155` | `#ef6155` | `#ff9184` |
| Paraiso Dark | `base.green.light` | `#48b685` | `#48b685` | `#6bd6a4` |
| Paraiso Dark | `base.yellow.light` | `#fec418` | `#fec418` | `#ffe3a4` |
| Paraiso Dark | `base.blue.light` | `#06b6ef` | `#06b6ef` | `#76d4ff` |
| Paraiso Dark | `base.magenta.light` | `#815ba4` | `#815ba4` | `#9f79c4` |
| Paraiso Dark | `base.cyan.light` | `#5bc4bf` | `#5bc4bf` | `#7de5df` |
| Pixiefloss | `base.magenta.light` | `#ef6155` | `#ef6155` | `#ff9184` |
| Purple People Eater | `base.blue.light` | `#a5d6ff` | `#a5d6ff` | `#d5ecff` |
| Purple People Eater | `base.cyan.light` | `#c09aeb` | `#b694df` | `#dcbfff` |
| Red Alert | `base.red.light` | `#d62e4e` | `#e02553` | `#fa546b` |
| Red Sands | `base.green.light` | `#00bb00` | `#00bb00` | `#44dc3e` |
| Red Sands | `base.yellow.light` | `#e7b000` | `#e7b000` | `#ffd370` |
| Relaxed | `base.red.light` | `#bc5653` | `#bc5653` | `#de7570` |
| Relaxed | `base.yellow.light` | `#ebc17a` | `#ebc17a` | `#ffe5ba` |
| Relaxed | `base.magenta.light` | `#b06698` | `#b06698` | `#d184b7` |
| Rose Pine | `base.red.light` | `#eb6f92` | `#eb6f92` | `#ff9bb3` |
| Rose Pine | `base.green.light` | `#31748f` | `#31748f` | `#5092ae` |
| Rose Pine | `base.yellow.light` | `#f6c177` | `#f6c177` | `#ffe6c6` |
| Rose Pine | `base.blue.light` | `#9ccfd8` | `#9ccfd8` | `#bcf0f9` |
| Rose Pine | `base.magenta.light` | `#c4a7e7` | `#c4a7e7` | `#e2caff` |
| Rose Pine | `base.cyan.light` | `#ebbcba` | `#ebbcba` | `#ffe2e1` |
| Rose Pine Dawn | `base.red.light` | `#b4637a` | `#b4637a` | `#ed97ae` |
| Rose Pine Dawn | `base.green.light` | `#286983` | `#286983` | `#5d9cb8` |
| Rose Pine Dawn | `base.yellow.light` | `#ea9d34` | `#ea9d34` | `#ffdab0` |
| Rose Pine Dawn | `base.blue.light` | `#56949f` | `#56949f` | `#8bcad5` |
| Rose Pine Dawn | `base.magenta.light` | `#907aa9` | `#907aa9` | `#c5aee0` |
| Rose Pine Dawn | `base.cyan.light` | `#d7827e` | `#d7827e` | `#ffc1bd` |
| Rose Pine Moon | `base.red.light` | `#eb6f92` | `#eb6f92` | `#ff9bb3` |
| Rose Pine Moon | `base.green.light` | `#3e8fb0` | `#3e8fb0` | `#5faed0` |
| Rose Pine Moon | `base.yellow.light` | `#f6c177` | `#f6c177` | `#ffe6c6` |
| Rose Pine Moon | `base.blue.light` | `#9ccfd8` | `#9ccfd8` | `#bcf0f9` |
| Rose Pine Moon | `base.magenta.light` | `#c4a7e7` | `#c4a7e7` | `#e2caff` |
| Rose Pine Moon | `base.cyan.light` | `#ea9a97` | `#ea9a97` | `#ffc1bd` |
| Selenized Dark | `base.red.light` | `#fa5750` | `#ff665c` | `#ff9389` |
| Selenized Light | `base.red.light` | `#d2212d` | `#cc1729` | `#ff766f` |
| Selenized Light | `base.green.light` | `#489100` | `#428b00` | `#7cc74e` |
| Selenized Light | `base.yellow.light` | `#ad8900` | `#a78300` | `#e4bf53` |
| Selenized Light | `base.blue.light` | `#0072d4` | `#006dce` | `#5fa9ff` |
| Selenized Light | `base.magenta.light` | `#ca4898` | `#c44392` | `#ff86cb` |
| Selenized Light | `base.cyan.light` | `#009c8f` | `#00978a` | `#5ad2c4` |
| Seti | `base.red.light` | `#c22832` | `#c22832` | `#e64d4f` |
| Seti | `base.green.light` | `#8ec43d` | `#8ec43d` | `#ade561` |
| Seti | `base.yellow.light` | `#e0c64f` | `#e0c64f` | `#ffe77e` |
| Seti | `base.blue.light` | `#43a5d5` | `#43a5d5` | `#65c5f6` |
| Seti | `base.magenta.light` | `#8b57b5` | `#8b57b5` | `#aa75d6` |
| Seti | `base.cyan.light` | `#8ec43d` | `#8ec43d` | `#ade561` |
| Slate | `base.yellow.light` | `#c4c9c0` | `#d0ccca` | `#e4eae0` |
| Snazzy | `base.red.light` | `#fc4346` | `#fc4346` | `#ff8981` |
| Snazzy | `base.green.light` | `#50fb7c` | `#50fb7c` | `#b9ffc3` |
| Snazzy | `base.yellow.light` | `#f0fb8c` | `#f0fb8c` | `#f8ffc3` |
| Snazzy | `base.blue.light` | `#49baff` | `#49baff` | `#9ed7ff` |
| Snazzy | `base.magenta.light` | `#fc4cb4` | `#fc4cb4` | `#ff93cb` |
| Snazzy | `base.cyan.light` | `#8be9fe` | `#8be9fe` | `#cff6ff` |
| Solarized Darcula | `base.red.light` | `#f24840` | `#f24840` | `#ff8275` |
| Solarized Darcula | `base.green.light` | `#629655` | `#629655` | `#80b573` |
| Solarized Darcula | `base.yellow.light` | `#b68800` | `#b68800` | `#d6a73a` |
| Solarized Darcula | `base.blue.light` | `#2075c7` | `#2075c7` | `#4394e9` |
| Solarized Darcula | `base.magenta.light` | `#797fd4` | `#797fd4` | `#969ef6` |
| Solarized Darcula | `base.cyan.light` | `#15968d` | `#15968d` | `#44b5ac` |
| Solarized Dark Higher Contrast | `base.yellow.light` | `#a57706` | `#b27e28` | `#c59638` |
| Solarized Osaka Dark | `base.red.light` | `#db302d` | `#db302d` | `#ff574d` |
| Solarized Osaka Dark | `base.green.light` | `#849900` | `#849900` | `#a2b93a` |
| Solarized Osaka Dark | `base.yellow.light` | `#b28500` | `#b28500` | `#d2a439` |
| Solarized Osaka Dark | `base.blue.light` | `#268bd3` | `#268bd3` | `#4cabf5` |
| Solarized Osaka Dark | `base.magenta.light` | `#d23681` | `#d23681` | `#f6599f` |
| Solarized Osaka Dark | `base.cyan.light` | `#29a298` | `#29a298` | `#51c2b7` |
| Solarized Osaka Light | `base.red.light` | `#db302d` | `#db302d` | `#ff867a` |
| Solarized Osaka Light | `base.green.light` | `#849900` | `#849900` | `#b8cf53` |
| Solarized Osaka Light | `base.yellow.light` | `#b28500` | `#b28500` | `#e9ba52` |
| Solarized Osaka Light | `base.blue.light` | `#268bd3` | `#268bd3` | `#76c1ff` |
| Solarized Osaka Light | `base.magenta.light` | `#d23681` | `#d23681` | `#ff82b4` |
| Solarized Osaka Light | `base.cyan.light` | `#29a298` | `#29a298` | `#6ad9cd` |
| Solarized Osaka Night | `base.red.light` | `#e77d8f` | `#e77d8f` | `#ffa4b1` |
| Solarized Osaka Night | `base.green.light` | `#a8cd76` | `#a8cd76` | `#c8ee96` |
| Solarized Osaka Night | `base.yellow.light` | `#d8b172` | `#d8b172` | `#f9d191` |
| Solarized Osaka Night | `base.blue.light` | `#82a1f1` | `#82a1f1` | `#aac2ff` |
| Solarized Osaka Night | `base.magenta.light` | `#b69bf1` | `#b69bf1` | `#d3c1ff` |
| Solarized Osaka Night | `base.cyan.light` | `#90cdfa` | `#90cdfa` | `#ceeaff` |
| Sonokai | `base.red.light` | `#fc5d7c` | `#fc5d7c` | `#ff9aa7` |
| Sonokai | `base.green.light` | `#9ed072` | `#9ed072` | `#bef192` |
| Sonokai | `base.yellow.light` | `#e7c664` | `#e7c664` | `#ffe8a8` |
| Sonokai | `base.blue.light` | `#76cce0` | `#76cce0` | `#9cecff` |
| Sonokai | `base.magenta.light` | `#b39df3` | `#b39df3` | `#d1c3ff` |
| Sonokai | `base.cyan.light` | `#f39660` | `#f39660` | `#ffc19f` |
| Spacegray | `base.red.light` | `#b04b57` | `#b04b57` | `#d26974` |
| Spacegray | `base.green.light` | `#87b379` | `#87b379` | `#a6d398` |
| Spacegray | `base.yellow.light` | `#e5c179` | `#e5c179` | `#ffe3ad` |
| Spacegray | `base.blue.light` | `#7d8fa4` | `#7d8fa4` | `#9baec4` |
| Spacegray | `base.magenta.light` | `#a47996` | `#a47996` | `#c497b5` |
| Spacegray | `base.cyan.light` | `#85a7a5` | `#85a7a5` | `#a4c7c5` |
| Spacegray Eighties | `base.yellow.light` | `#fec254` | `#ffd256` | `#ffe1b1` |
| Spacegray Eighties | `base.blue.light` | `#5486c0` | `#4d84d1` | `#72a5e1` |
| Spring | `base.magenta.light` | `#8959a8` | `#8959a8` | `#be8cdf` |
| Spring | `base.cyan.light` | `#3e999f` | `#3e999f` | `#77cfd5` |
| Square | `base.red.light` | `#e9897c` | `#f99286` | `#ffb0a4` |
| Summer Pop | `base.red.light` | `#ff1e8e` | `#ff1e8e` | `#ff80ae` |
| Summer Pop | `base.green.light` | `#8eff1e` | `#8eff1e` | `#c8ffa8` |
| Summer Pop | `base.yellow.light` | `#fffb00` | `#fffb00` | `#ffffa5` |
| Summer Pop | `base.blue.light` | `#1e8eff` | `#1e8eff` | `#6fb1ff` |
| Summer Pop | `base.magenta.light` | `#e500e5` | `#e500e5` | `#ff5dfd` |
| Summer Pop | `base.cyan.light` | `#00e5e5` | `#00e5e5` | `#92fffe` |
| Sweet Eliverlara | `base.red.light` | `#ed254e` | `#ed254e` | `#ff6a77` |
| Sweet Eliverlara | `base.green.light` | `#71f79f` | `#71f79f` | `#c5ffd4` |
| Sweet Eliverlara | `base.yellow.light` | `#f9dc5c` | `#f9dc5c` | `#fff1b5` |
| Sweet Eliverlara | `base.blue.light` | `#7cb7ff` | `#7cb7ff` | `#b6d7ff` |
| Sweet Eliverlara | `base.magenta.light` | `#c74ded` | `#c74ded` | `#df7fff` |
| Sweet Eliverlara | `base.cyan.light` | `#00c1e4` | `#00c1e4` | `#64e0ff` |
| Sweet Terminal | `base.red.light` | `#f60055` | `#f60055` | `#ff6d81` |
| Sweet Terminal | `base.green.light` | `#06c993` | `#06c993` | `#4beab2` |
| Sweet Terminal | `base.yellow.light` | `#9700be` | `#9700be` | `#b73be0` |
| Sweet Terminal | `base.blue.light` | `#f69154` | `#f69154` | `#ffbe99` |
| Sweet Terminal | `base.magenta.light` | `#ec89cb` | `#ec89cb` | `#ffb5e4` |
| Symfonic | `base.red.light` | `#dc322f` | `#dc322f` | `#ff5950` |
| Symfonic | `base.green.light` | `#56db3a` | `#56db3a` | `#7afd60` |
| Symfonic | `base.yellow.light` | `#ff8400` | `#ff8400` | `#ffb888` |
| Symfonic | `base.blue.light` | `#0084d4` | `#0084d4` | `#39a4f6` |
| Symfonic | `base.magenta.light` | `#b729d9` | `#b729d9` | `#d852fb` |
| Symfonic | `base.cyan.light` | `#ccccff` | `#ccccff` | `#e7e8ff` |
| Synthwave | `base.green.light` | `#1ebb2b` | `#25c141` | `#4edc51` |
| Synthwave | `base.yellow.light` | `#fdf834` | `#fdf454` | `#ffffa8` |
| Synthwave | `base.cyan.light` | `#12c3e2` | `#19cde6` | `#61e2ff` |
| Synthwave Alpha | `base.red.light` | `#e60a70` | `#e60a70` | `#ff5890` |
| Tango | `base.red.light` | `#cc0000` | `#cc0000` | `#f13d2f` |
| Tango | `base.green.light` | `#4e9a06` | `#4e9a06` | `#6dba3a` |
| Tango | `base.yellow.light` | `#c4a000` | `#c4a000` | `#e5c03f` |
| Tango | `base.blue.light` | `#3465a4` | `#3465a4` | `#5183c4` |
| Tango | `base.magenta.light` | `#75507b` | `#75507b` | `#936d99` |
| Tango | `base.cyan.light` | `#06989a` | `#06989a` | `#40b8b9` |
| Teerb | `base.red.light` | `#d68686` | `#d68686` | `#f8a5a5` |
| Teerb | `base.green.light` | `#aed686` | `#aed686` | `#cef7a6` |
| Teerb | `base.blue.light` | `#86aed6` | `#86aed6` | `#a5cef7` |
| Teerb | `base.magenta.light` | `#d6aed6` | `#d6aed6` | `#f7cef7` |
| Tender | `base.yellow.light` | `#ffc24b` | `#facc72` | `#ffe2b0` |
| Tender | `base.blue.light` | `#b3deef` | `#c0eafb` | `#e4f7ff` |
| Tokyo Night Light | `base.red.light` | `#8c4351` | `#8c4351` | `#c37582` |
| Tokyo Night Light | `base.green.light` | `#485e30` | `#485e30` | `#789060` |
| Tokyo Night Light | `base.yellow.light` | `#8f5e15` | `#8f5e15` | `#c5914f` |
| Tokyo Night Light | `base.blue.light` | `#34548a` | `#34548a` | `#6386c0` |
| Tokyo Night Light | `base.magenta.light` | `#5a4a78` | `#5a4a78` | `#8b7bac` |
| Tokyo Night Light | `base.cyan.light` | `#0f4b6e` | `#0f4b6e` | `#457ca2` |
| TokyoNight | `base.red.light` | `#f7768e` | `#f7768e` | `#ffa9b5` |
| TokyoNight | `base.green.light` | `#9ece6a` | `#9ece6a` | `#beef8a` |
| TokyoNight | `base.yellow.light` | `#e0af68` | `#e0af68` | `#ffd08e` |
| TokyoNight | `base.blue.light` | `#7aa2f7` | `#7aa2f7` | `#a6c4ff` |
| TokyoNight | `base.magenta.light` | `#bb9af7` | `#bb9af7` | `#d6c2ff` |
| TokyoNight | `base.cyan.light` | `#7dcfff` | `#7dcfff` | `#c5e9ff` |
| TokyoNight Day | `base.red.light` | `#f52a65` | `#f52a65` | `#ff9fac` |
| TokyoNight Day | `base.green.light` | `#587539` | `#587539` | `#89a96b` |
| TokyoNight Day | `base.yellow.light` | `#8c6c3e` | `#8c6c3e` | `#c19f70` |
| TokyoNight Day | `base.blue.light` | `#2e7de9` | `#2e7de9` | `#83b6ff` |
| TokyoNight Day | `base.magenta.light` | `#9854f1` | `#9854f1` | `#c2a1ff` |
| TokyoNight Day | `base.cyan.light` | `#007197` | `#007197` | `#4ca5cd` |
| TokyoNight Moon | `base.red.light` | `#ff757f` | `#ff757f` | `#ffaeb0` |
| TokyoNight Moon | `base.green.light` | `#c3e88d` | `#c3e88d` | `#ebffd1` |
| TokyoNight Moon | `base.yellow.light` | `#ffc777` | `#ffc777` | `#ffe5c1` |
| TokyoNight Moon | `base.blue.light` | `#82aaff` | `#82aaff` | `#b3ccff` |
| TokyoNight Moon | `base.magenta.light` | `#c099ff` | `#c099ff` | `#d9c4ff` |
| TokyoNight Moon | `base.cyan.light` | `#86e1fc` | `#86e1fc` | `#caf2ff` |
| TokyoNight Storm | `base.red.light` | `#f7768e` | `#f7768e` | `#ffa9b5` |
| TokyoNight Storm | `base.green.light` | `#9ece6a` | `#9ece6a` | `#beef8a` |
| TokyoNight Storm | `base.yellow.light` | `#e0af68` | `#e0af68` | `#ffd08e` |
| TokyoNight Storm | `base.blue.light` | `#7aa2f7` | `#7aa2f7` | `#a6c4ff` |
| TokyoNight Storm | `base.magenta.light` | `#bb9af7` | `#bb9af7` | `#d6c2ff` |
| TokyoNight Storm | `base.cyan.light` | `#7dcfff` | `#7dcfff` | `#c5e9ff` |
| Tomorrow | `base.red.light` | `#c82829` | `#c82829` | `#ff6d63` |
| Tomorrow | `base.green.light` | `#718c00` | `#718c00` | `#a4c24f` |
| Tomorrow | `base.yellow.light` | `#eab700` | `#eab700` | `#ffe6a8` |
| Tomorrow | `base.blue.light` | `#4271ae` | `#4271ae` | `#74a5e6` |
| Tomorrow | `base.magenta.light` | `#8959a8` | `#8959a8` | `#be8cdf` |
| Tomorrow | `base.cyan.light` | `#3e999f` | `#3e999f` | `#77cfd5` |
| Tomorrow Night | `base.red.light` | `#cc6666` | `#cc6666` | `#ee8584` |
| Tomorrow Night | `base.green.light` | `#b5bd68` | `#b5bd68` | `#d5de88` |
| Tomorrow Night | `base.yellow.light` | `#f0c674` | `#f0c674` | `#ffebc5` |
| Tomorrow Night | `base.blue.light` | `#81a2be` | `#81a2be` | `#a0c2de` |
| Tomorrow Night | `base.magenta.light` | `#b294bb` | `#b294bb` | `#d2b3db` |
| Tomorrow Night | `base.cyan.light` | `#8abeb7` | `#8abeb7` | `#a9ded7` |
| Tomorrow Night Blue | `base.red.light` | `#ff9da4` | `#ff9da4` | `#ffcfd1` |
| Tomorrow Night Blue | `base.green.light` | `#d1f1a9` | `#d1f1a9` | `#f0ffde` |
| Tomorrow Night Blue | `base.yellow.light` | `#ffeead` | `#ffeead` | `#fff6d5` |
| Tomorrow Night Blue | `base.blue.light` | `#bbdaff` | `#bbdaff` | `#e2efff` |
| Tomorrow Night Blue | `base.magenta.light` | `#ebbbff` | `#ebbbff` | `#f5dfff` |
| Tomorrow Night Blue | `base.cyan.light` | `#99ffff` | `#99ffff` | `#d1ffff` |
| Tomorrow Night Bright | `base.red.light` | `#d54e53` | `#d54e53` | `#f96e70` |
| Tomorrow Night Bright | `base.green.light` | `#b9ca4a` | `#b9ca4a` | `#d9eb6d` |
| Tomorrow Night Bright | `base.yellow.light` | `#e7c547` | `#e7c547` | `#ffe796` |
| Tomorrow Night Bright | `base.blue.light` | `#7aa6da` | `#7aa6da` | `#99c6fc` |
| Tomorrow Night Bright | `base.magenta.light` | `#c397d8` | `#c397d8` | `#e4b6f9` |
| Tomorrow Night Bright | `base.cyan.light` | `#70c0b1` | `#70c0b1` | `#90e1d1` |
| Tomorrow Night Eighties | `base.red.light` | `#f2777a` | `#f2777a` | `#ffa6a5` |
| Tomorrow Night Eighties | `base.green.light` | `#99cc99` | `#99cc99` | `#b9edb8` |
| Tomorrow Night Eighties | `base.yellow.light` | `#ffcc66` | `#ffcc66` | `#ffe7ba` |
| Tomorrow Night Eighties | `base.blue.light` | `#6699cc` | `#6699cc` | `#84b8ed` |
| Tomorrow Night Eighties | `base.magenta.light` | `#cc99cc` | `#cc99cc` | `#edb8ed` |
| Tomorrow Night Eighties | `base.cyan.light` | `#66cccc` | `#66cccc` | `#88eded` |
| Vag | `base.red.light` | `#a87139` | `#b0763b` | `#c88f58` |
| Vag | `base.green.light` | `#39a871` | `#3bb076` | `#5dc88f` |
| Vag | `base.yellow.light` | `#71a839` | `#76b03b` | `#8fc85b` |
| Vag | `base.blue.light` | `#7139a8` | `#763bb0` | `#8e58c9` |
| Vag | `base.magenta.light` | `#a83971` | `#b03b76` | `#ca588f` |
| Vag | `base.cyan.light` | `#3971a8` | `#3b76b0` | `#578fc8` |
| Vaughn | `base.green.light` | `#60b48a` | `#60b48a` | `#80d4a9` |
| Vaughn | `base.blue.light` | `#5555ff` | `#5555ff` | `#7584ff` |
| Vaughn | `base.magenta.light` | `#f08cc3` | `#ec93d3` | `#ffbade` |
| Vs Code Dark+ | `base.red.light` | `#e9653b` | `#e65029` | `#ff8f6d` |
| Vs Code Light+ | `base.red.light` | `#cd3232` | `#cd3333` | `#ff786f` |
| Vs Code Light+ | `base.blue.light` | `#0752a8` | `#0752a8` | `#4386e1` |
| Wombat | `base.yellow.light` | `#ebd99c` | `#eee5b2` | `#fff7dc` |
| Wzoreck | `base.red.light` | `#fc6386` | `#fc6386` | `#ff9faf` |
| Wzoreck | `base.green.light` | `#a9dc76` | `#a9dc76` | `#c9fd96` |
| Wzoreck | `base.yellow.light` | `#fce94f` | `#fce94f` | `#fff7b6` |
| Wzoreck | `base.blue.light` | `#fb976b` | `#fb976b` | `#ffc6ae` |
| Wzoreck | `base.cyan.light` | `#34e2e2` | `#34e2e2` | `#88fffe` |
| Zenburn | `base.magenta.light` | `#dc8cc3` | `#ec93d3` | `#feabe4` |
