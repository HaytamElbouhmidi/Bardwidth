# Bardwidth Steam tag coverage audit

Version 0.14.0. Prepared by Haytam Elbouhmidi, Mechanical Engineer.

## Result

Complete current top 50 coverage is **not verified**.

| Measurement | Count |
| --- | ---: |
| Expected Steam tags | 429 |
| Tags with observations | 3 |
| Tags without observations | 426 |
| Observed rows at ranks 1 through 50 | 150 |
| Missing rank slots | 21300 |
| Rows with unresolved source AppIDs | 120 |
| Rows with identities verified against Steam Store | 30 |
| Rows with AppIDs supplied by chart exports | 0 |
| Known non-game chart rows | 4 |
| Rows with bundled metadata | 140 |
| Rows with a specific genre | 137 |
| Rows verified in actual gameplay | 0 |

Each expected tag requires ranks 1 through 50. A global chart cannot satisfy a tag. Fewer rows need explicit evidence that the chart is exhausted.

Collection time is not source update time. Current coverage requires source timestamps no older than 15 minutes, a source update window at most 10 minutes wide, and a tag inventory no older than 24 hours.

Title lookup and genre profiles are metadata checks. No game process, captured HUD, gameplay event or music transition was exercised by this audit.

## Observed charts

| Tag | Observed top 50 rows | Unresolved AppIDs | Bundled metadata | Specific genre | Source update time |
| --- | ---: | ---: | ---: | ---: | --- |
| [Action](https://steamdb.info/charts/?tagid=19) | 50 | 47 | 48 | 47 | Unavailable |
| [Racing](https://steamdb.info/charts/?tagid=699) | 50 | 37 | 49 | 49 | Unavailable |
| [Horror](https://steamdb.info/charts/?tagid=1667) | 50 | 36 | 43 | 41 | Unavailable |

## Missing tags and ranks

The JSON report gives every missing rank and every unresolved identity. All tags below lack the stated rank observations.

| Tag ID | Tag | Missing ranks |
| ---: | --- | --- |
| 9 | Strategy | 1 through 50 |
| 21 | Adventure | 1 through 50 |
| 84 | Design & Illustration | 1 through 50 |
| 87 | Utilities | 1 through 50 |
| 113 | Free to Play | 1 through 50 |
| 122 | RPG | 1 through 50 |
| 128 | Massively Multiplayer | 1 through 50 |
| 492 | Indie | 1 through 50 |
| 493 | Early Access | 1 through 50 |
| 597 | Casual | 1 through 50 |
| 599 | Simulation | 1 through 50 |
| 701 | Sports | 1 through 50 |
| 784 | Video Production | 1 through 50 |
| 809 | Photo Editing | 1 through 50 |
| 872 | Animation & Modeling | 1 through 50 |
| 1027 | Audio Production | 1 through 50 |
| 1036 | Education | 1 through 50 |
| 1445 | Software Training | 1 through 50 |
| 1616 | Trains | 1 through 50 |
| 1621 | Music | 1 through 50 |
| 1625 | Platformer | 1 through 50 |
| 1628 | Metroidvania | 1 through 50 |
| 1637 | Dogs | 1 through 50 |
| 1643 | Building | 1 through 50 |
| 1644 | Driving | 1 through 50 |
| 1645 | Tower Defense | 1 through 50 |
| 1646 | Hack and Slash | 1 through 50 |
| 1647 | Western | 1 through 50 |
| 1651 | Satire | 1 through 50 |
| 1654 | Relaxing | 1 through 50 |
| 1659 | Zombies | 1 through 50 |
| 1662 | Survival | 1 through 50 |
| 1663 | FPS | 1 through 50 |
| 1664 | Puzzle | 1 through 50 |
| 1665 | Match 3 | 1 through 50 |
| 1666 | Card Game | 1 through 50 |
| 1669 | Moddable | 1 through 50 |
| 1670 | 4X | 1 through 50 |
| 1671 | Superhero | 1 through 50 |
| 1673 | Aliens | 1 through 50 |
| 1674 | Typing | 1 through 50 |
| 1676 | RTS | 1 through 50 |
| 1677 | Turn-Based | 1 through 50 |
| 1678 | War | 1 through 50 |
| 1680 | Heist | 1 through 50 |
| 1681 | Pirates | 1 through 50 |
| 1684 | Fantasy | 1 through 50 |
| 1685 | Co-op | 1 through 50 |
| 1687 | Stealth | 1 through 50 |
| 1688 | Ninja | 1 through 50 |
| 1693 | Classic | 1 through 50 |
| 1695 | Open World | 1 through 50 |
| 1697 | Third Person | 1 through 50 |
| 1698 | Point & Click | 1 through 50 |
| 1702 | Crafting | 1 through 50 |
| 1708 | Tactical | 1 through 50 |
| 1710 | Surreal | 1 through 50 |
| 1714 | Psychedelic | 1 through 50 |
| 1716 | Roguelike | 1 through 50 |
| 1717 | Hex Grid | 1 through 50 |
| 1718 | MOBA | 1 through 50 |
| 1719 | Comedy | 1 through 50 |
| 1720 | Dungeon Crawler | 1 through 50 |
| 1721 | Psychological Horror | 1 through 50 |
| 1723 | Action RTS | 1 through 50 |
| 1730 | Sokoban | 1 through 50 |
| 1732 | Voxel | 1 through 50 |
| 1734 | Fast-Paced | 1 through 50 |
| 1738 | Hidden Object | 1 through 50 |
| 1741 | Turn-Based Strategy | 1 through 50 |
| 1742 | Story Rich | 1 through 50 |
| 1743 | Fighting | 1 through 50 |
| 1746 | Basketball | 1 through 50 |
| 1751 | Comic Book | 1 through 50 |
| 1752 | Rhythm | 1 through 50 |
| 1753 | Skateboarding | 1 through 50 |
| 1754 | MMORPG | 1 through 50 |
| 1755 | Space | 1 through 50 |
| 1756 | Great Soundtrack | 1 through 50 |
| 1759 | Perma Death | 1 through 50 |
| 1770 | Board Game | 1 through 50 |
| 1773 | Arcade | 1 through 50 |
| 1774 | Shooter | 1 through 50 |
| 1775 | PvP | 1 through 50 |
| 1776 | Espionage | 1 through 50 |
| 1777 | Steampunk | 1 through 50 |
| 3796 | Based On A Novel | 1 through 50 |
| 3798 | Side Scroller | 1 through 50 |
| 3799 | Visual Novel | 1 through 50 |
| 3810 | Sandbox | 1 through 50 |
| 3813 | Real Time Tactics | 1 through 50 |
| 3814 | Third-Person Shooter | 1 through 50 |
| 3834 | Exploration | 1 through 50 |
| 3835 | Post-apocalyptic | 1 through 50 |
| 3839 | First-Person | 1 through 50 |
| 3841 | Local Co-Op | 1 through 50 |
| 3843 | Online Co-Op | 1 through 50 |
| 3854 | Lore-Rich | 1 through 50 |
| 3859 | Multiplayer | 1 through 50 |
| 3871 | 2D | 1 through 50 |
| 3877 | Precision Platformer | 1 through 50 |
| 3878 | Competitive | 1 through 50 |
| 3916 | Old School | 1 through 50 |
| 3920 | Cooking | 1 through 50 |
| 3934 | Immersive | 1 through 50 |
| 3942 | Sci-fi | 1 through 50 |
| 3952 | Gothic | 1 through 50 |
| 3955 | Character Action Game | 1 through 50 |
| 3959 | Roguelite | 1 through 50 |
| 3964 | Pixel Graphics | 1 through 50 |
| 3965 | Epic | 1 through 50 |
| 3968 | Physics | 1 through 50 |
| 3978 | Survival Horror | 1 through 50 |
| 3987 | Historical | 1 through 50 |
| 3993 | Combat | 1 through 50 |
| 4004 | Retro | 1 through 50 |
| 4026 | Difficult | 1 through 50 |
| 4036 | Parkour | 1 through 50 |
| 4046 | Dragons | 1 through 50 |
| 4057 | Magic | 1 through 50 |
| 4064 | Thriller | 1 through 50 |
| 4085 | Anime | 1 through 50 |
| 4094 | Minimalist | 1 through 50 |
| 4102 | Combat Racing | 1 through 50 |
| 4106 | Action-Adventure | 1 through 50 |
| 4115 | Cyberpunk | 1 through 50 |
| 4136 | Funny | 1 through 50 |
| 4137 | Transhumanism | 1 through 50 |
| 4145 | Cinematic | 1 through 50 |
| 4150 | World War II | 1 through 50 |
| 4155 | Class-Based | 1 through 50 |
| 4158 | Beat 'em up | 1 through 50 |
| 4161 | Real-Time | 1 through 50 |
| 4166 | Atmospheric | 1 through 50 |
| 4168 | Military | 1 through 50 |
| 4172 | Medieval | 1 through 50 |
| 4175 | Realistic | 1 through 50 |
| 4182 | Singleplayer | 1 through 50 |
| 4184 | Chess | 1 through 50 |
| 4190 | Addictive | 1 through 50 |
| 4191 | 3D | 1 through 50 |
| 4195 | Cartoony | 1 through 50 |
| 4202 | Trading | 1 through 50 |
| 4231 | Action RPG | 1 through 50 |
| 4234 | Short | 1 through 50 |
| 4236 | Loot | 1 through 50 |
| 4242 | Episodic | 1 through 50 |
| 4252 | Stylized | 1 through 50 |
| 4255 | Shoot 'Em Up | 1 through 50 |
| 4291 | Spaceships | 1 through 50 |
| 4295 | Futuristic | 1 through 50 |
| 4305 | Colorful | 1 through 50 |
| 4325 | Turn-Based Combat | 1 through 50 |
| 4328 | City Builder | 1 through 50 |
| 4342 | Dark | 1 through 50 |
| 4345 | Gore | 1 through 50 |
| 4364 | Grand Strategy | 1 through 50 |
| 4400 | Abstract | 1 through 50 |
| 4434 | JRPG | 1 through 50 |
| 4474 | CRPG | 1 through 50 |
| 4486 | Choose Your Own Adventure | 1 through 50 |
| 4508 | Co-op Campaign | 1 through 50 |
| 4520 | Farming | 1 through 50 |
| 4535 | Dwarves | 1 through 50 |
| 4559 | Quick-Time Events | 1 through 50 |
| 4562 | Cartoon | 1 through 50 |
| 4598 | Alternate History | 1 through 50 |
| 4604 | Dark Fantasy | 1 through 50 |
| 4608 | Swordplay | 1 through 50 |
| 4637 | Top-Down Shooter | 1 through 50 |
| 4667 | Violent | 1 through 50 |
| 4684 | Wargame | 1 through 50 |
| 4695 | Economy | 1 through 50 |
| 4711 | Replay Value | 1 through 50 |
| 4726 | Cute | 1 through 50 |
| 4736 | 2D Fighter | 1 through 50 |
| 4747 | Character Customization | 1 through 50 |
| 4758 | Twin Stick Shooter | 1 through 50 |
| 4777 | Spectacle fighter | 1 through 50 |
| 4791 | Top-Down | 1 through 50 |
| 4821 | Mechs | 1 through 50 |
| 4835 | 6DOF | 1 through 50 |
| 4840 | 4 Player Local | 1 through 50 |
| 4845 | Capitalism | 1 through 50 |
| 4852 | Billiards | 1 through 50 |
| 4878 | Parody  | 1 through 50 |
| 4885 | Bullet Hell | 1 through 50 |
| 4947 | Romance | 1 through 50 |
| 4975 | 2.5D | 1 through 50 |
| 4994 | Naval Combat | 1 through 50 |
| 5030 | Dystopian  | 1 through 50 |
| 5055 | eSports | 1 through 50 |
| 5125 | Procedural Generation | 1 through 50 |
| 5154 | Score Attack | 1 through 50 |
| 5160 | Dinosaurs | 1 through 50 |
| 5179 | Cold War | 1 through 50 |
| 5186 | Psychological | 1 through 50 |
| 5230 | Sequel | 1 through 50 |
| 5300 | God Game | 1 through 50 |
| 5348 | Mod | 1 through 50 |
| 5350 | Family Friendly | 1 through 50 |
| 5363 | Destruction | 1 through 50 |
| 5372 | Conspiracy | 1 through 50 |
| 5379 | 2D Platformer | 1 through 50 |
| 5382 | World War I | 1 through 50 |
| 5390 | Time Attack | 1 through 50 |
| 5395 | 3D Platformer | 1 through 50 |
| 5407 | Benchmark | 1 through 50 |
| 5411 | Beautiful | 1 through 50 |
| 5432 | Programming | 1 through 50 |
| 5502 | Hacking | 1 through 50 |
| 5537 | Puzzle Platformer | 1 through 50 |
| 5547 | Arena Shooter | 1 through 50 |
| 5608 | Emotional | 1 through 50 |
| 5613 | Detective | 1 through 50 |
| 5652 | Collectathon | 1 through 50 |
| 5673 | Modern | 1 through 50 |
| 5708 | Remake | 1 through 50 |
| 5711 | Team-Based | 1 through 50 |
| 5716 | Mystery | 1 through 50 |
| 5727 | Baseball | 1 through 50 |
| 5752 | Robots | 1 through 50 |
| 5765 | Gun Customization | 1 through 50 |
| 5794 | Science | 1 through 50 |
| 5796 | Bullet Time | 1 through 50 |
| 5851 | Isometric | 1 through 50 |
| 5900 | Walking Simulator | 1 through 50 |
| 5914 | Tennis | 1 through 50 |
| 5923 | Dark Humor | 1 through 50 |
| 5941 | Reboot | 1 through 50 |
| 5981 | Mining | 1 through 50 |
| 6041 | Horses | 1 through 50 |
| 6052 | Noir | 1 through 50 |
| 6054 | Elves | 1 through 50 |
| 6129 | Logic | 1 through 50 |
| 6214 | Birds | 1 through 50 |
| 6276 | Inventory Management | 1 through 50 |
| 6310 | Diplomacy | 1 through 50 |
| 6378 | Crime | 1 through 50 |
| 6426 | Choices Matter | 1 through 50 |
| 6506 | 3D Fighter | 1 through 50 |
| 6621 | Pinball | 1 through 50 |
| 6625 | Time Manipulation | 1 through 50 |
| 6650 | Nudity | 1 through 50 |
| 6691 | 1990's | 1 through 50 |
| 6702 | Mars | 1 through 50 |
| 6730 | PvE | 1 through 50 |
| 6815 | Hand-drawn | 1 through 50 |
| 6835 | Poker | 1 through 50 |
| 6869 | Nonlinear | 1 through 50 |
| 6910 | Naval | 1 through 50 |
| 6915 | Martial Arts | 1 through 50 |
| 6948 | Rome | 1 through 50 |
| 6971 | Multiple Endings | 1 through 50 |
| 7038 | Golf | 1 through 50 |
| 7107 | Real-Time with Pause | 1 through 50 |
| 7108 | Party | 1 through 50 |
| 7178 | Party Game | 1 through 50 |
| 7208 | Female Protagonist | 1 through 50 |
| 7250 | Linear | 1 through 50 |
| 7309 | Skiing | 1 through 50 |
| 7328 | Bowling | 1 through 50 |
| 7332 | Base Building | 1 through 50 |
| 7368 | Local Multiplayer | 1 through 50 |
| 7423 | Sniper | 1 through 50 |
| 7432 | Lovecraftian | 1 through 50 |
| 7481 | Controller | 1 through 50 |
| 7556 | Dice | 1 through 50 |
| 7569 | Grid-Based Movement | 1 through 50 |
| 7622 | Offroad | 1 through 50 |
| 7702 | Narrative | 1 through 50 |
| 7743 | 1980s | 1 through 50 |
| 7926 | Artificial Intelligence | 1 through 50 |
| 7948 | Soundtrack | 1 through 50 |
| 8013 | Software | 1 through 50 |
| 8075 | TrackIR | 1 through 50 |
| 8093 | Minigames | 1 through 50 |
| 8122 | Level Editor | 1 through 50 |
| 8253 | Music-Based Procedural Generation | 1 through 50 |
| 8369 | Investigation | 1 through 50 |
| 8666 | Runner | 1 through 50 |
| 8945 | Resource Management | 1 through 50 |
| 9130 | Hentai | 1 through 50 |
| 9157 | Underwater | 1 through 50 |
| 9204 | Immersive Sim | 1 through 50 |
| 9271 | Trading Card Game | 1 through 50 |
| 9541 | Demons | 1 through 50 |
| 9551 | Dating Sim | 1 through 50 |
| 9564 | Hunting | 1 through 50 |
| 9592 | Dynamic Narration | 1 through 50 |
| 9626 | Animals | 1 through 50 |
| 9803 | Snow | 1 through 50 |
| 10235 | Life Sim | 1 through 50 |
| 10383 | Transportation | 1 through 50 |
| 10397 | Memes | 1 through 50 |
| 10437 | Trivia | 1 through 50 |
| 10617 | Samurai | 1 through 50 |
| 10679 | Time Travel | 1 through 50 |
| 10695 | Party-Based RPG | 1 through 50 |
| 10808 | Supernatural | 1 through 50 |
| 10816 | Split Screen | 1 through 50 |
| 11014 | Interactive Fiction | 1 through 50 |
| 11095 | Boss Rush | 1 through 50 |
| 11104 | Vehicular Combat | 1 through 50 |
| 11123 | Mouse Only | 1 through 50 |
| 11333 | Villain Protagonist | 1 through 50 |
| 11634 | Vikings | 1 through 50 |
| 12057 | Tutorial | 1 through 50 |
| 12095 | Sexual Content | 1 through 50 |
| 12190 | Boxing | 1 through 50 |
| 12472 | Management | 1 through 50 |
| 12686 | Vampires | 1 through 50 |
| 13070 | Solitaire | 1 through 50 |
| 13276 | Tanks | 1 through 50 |
| 13382 | Archery | 1 through 50 |
| 13577 | Sailing | 1 through 50 |
| 13782 | Experimental | 1 through 50 |
| 13906 | Game Development | 1 through 50 |
| 14139 | Turn-Based Tactics | 1 through 50 |
| 14720 | Nostalgia | 1 through 50 |
| 14906 | Intentionally Awkward Controls | 1 through 50 |
| 15045 | Flight | 1 through 50 |
| 15277 | Philosophical | 1 through 50 |
| 15564 | Fishing | 1 through 50 |
| 15868 | Motocross | 1 through 50 |
| 15954 | Silent Protagonist | 1 through 50 |
| 16094 | Mythology | 1 through 50 |
| 16250 | Gambling | 1 through 50 |
| 16598 | Space Sim | 1 through 50 |
| 16689 | Time Management | 1 through 50 |
| 17015 | Werewolves | 1 through 50 |
| 17305 | Strategy RPG | 1 through 50 |
| 17337 | Lemmings | 1 through 50 |
| 17389 | Tabletop | 1 through 50 |
| 17770 | Asynchronous Multiplayer | 1 through 50 |
| 17894 | Cats | 1 through 50 |
| 18594 | FMV | 1 through 50 |
| 19568 | Cycling | 1 through 50 |
| 19780 | Submarine | 1 through 50 |
| 19995 | Dark Comedy | 1 through 50 |
| 20486 | Wolves | 1 through 50 |
| 21006 | Underground | 1 through 50 |
| 21635 | Language Learning | 1 through 50 |
| 21725 | Tactical RPG | 1 through 50 |
| 21978 | VR | 1 through 50 |
| 22602 | Agriculture | 1 through 50 |
| 22955 | Mini Golf | 1 through 50 |
| 23491 | Cleaning | 1 through 50 |
| 24003 | Word Game | 1 through 50 |
| 25085 | Touch-Friendly | 1 through 50 |
| 25959 | Wuxia | 1 through 50 |
| 26921 | Political Sim | 1 through 50 |
| 27758 | Voice Control | 1 through 50 |
| 28444 | Snowboarding | 1 through 50 |
| 29482 | Souls-like | 1 through 50 |
| 30358 | Nature | 1 through 50 |
| 31275 | Text-Based | 1 through 50 |
| 31579 | Otome | 1 through 50 |
| 32322 | Deckbuilding | 1 through 50 |
| 33572 | Mahjong | 1 through 50 |
| 35079 | Job Simulator | 1 through 50 |
| 37376 | Falling Blocks | 1 through 50 |
| 42089 | Jump Scare | 1 through 50 |
| 42152 | Dialogue Heavy | 1 through 50 |
| 42804 | Action Roguelike | 1 through 50 |
| 44868 | LGBTQ+ | 1 through 50 |
| 46348 | Zoo | 1 through 50 |
| 47827 | Wrestling | 1 through 50 |
| 49213 | Rugby | 1 through 50 |
| 52406 | Cult | 1 through 50 |
| 56690 | On-Rails Shooter | 1 through 50 |
| 61357 | Electronic Music | 1 through 50 |
| 71389 | Spelling | 1 through 50 |
| 87918 | Farming Sim | 1 through 50 |
| 91114 | Shop Keeper | 1 through 50 |
| 96359 | Skating | 1 through 50 |
| 97070 | Assassins | 1 through 50 |
| 97376 | Cozy | 1 through 50 |
| 117648 | 8-bit Music | 1 through 50 |
| 123332 | Bikes | 1 through 50 |
| 129761 | ATV | 1 through 50 |
| 150626 | Gaming | 1 through 50 |
| 158638 | Cricket | 1 through 50 |
| 176981 | Battle Royale | 1 through 50 |
| 180368 | Faith | 1 through 50 |
| 189941 | Instrumental Music | 1 through 50 |
| 198631 | Mystery Dungeon | 1 through 50 |
| 198913 | Motorbike | 1 through 50 |
| 220585 | Colony Sim | 1 through 50 |
| 252854 | BMX | 1 through 50 |
| 255534 | Automation | 1 through 50 |
| 323922 | Musou | 1 through 50 |
| 324176 | Hockey | 1 through 50 |
| 337964 | Rock Music | 1 through 50 |
| 353880 | Looter Shooter | 1 through 50 |
| 454187 | Traditional Roguelike | 1 through 50 |
| 507423 | Foxes | 1 through 50 |
| 552282 | Wholesome | 1 through 50 |
| 560542 | Incremental | 1 through 50 |
| 603297 | Hardware | 1 through 50 |
| 615955 | Idler | 1 through 50 |
| 620519 | Hero Shooter | 1 through 50 |
| 723991 | Bullet Heaven | 1 through 50 |
| 745697 | Social Deduction | 1 through 50 |
| 760247 | Xianxia | 1 through 50 |
| 769306 | Escape Room | 1 through 50 |
| 776177 | 360 Video | 1 through 50 |
| 791774 | Card Battler | 1 through 50 |
| 847164 | Volleyball | 1 through 50 |
| 856791 | Asymmetric VR | 1 through 50 |
| 889937 | Decorating | 1 through 50 |
| 916648 | Creature Collector | 1 through 50 |
| 1023537 | Boomer Shooter | 1 through 50 |
| 1084988 | Auto Battler | 1 through 50 |
| 1091588 | Roguelike Deckbuilder | 1 through 50 |
| 1100686 | Outbreak Sim | 1 through 50 |
| 1100687 | Automobile Sim | 1 through 50 |
| 1100688 | Medical Sim | 1 through 50 |
| 1100689 | Open World Survival Craft | 1 through 50 |
| 1199779 | Extraction Shooter | 1 through 50 |
| 1220528 | Hobby Sim | 1 through 50 |
| 1239876 | Organizing | 1 through 50 |
| 1254546 | Football (Soccer) | 1 through 50 |
| 1254552 | Football (American) | 1 through 50 |
| 1320952 | Desktop Companion | 1 through 50 |
| 1352486 | Capybaras | 1 through 50 |

## Source boundaries

SteamDB observations establish the displayed ranks and player counts for the three retrieved pages. Steam Store metadata can verify a title, an AppID and community tags. Store metadata does not supply the missing SteamDB rankings.

SteamDB's [FAQ](https://steamdb.info/faq/) prohibits automated scraping and crawling. The direct chart request returned HTTP 403, and no retry or challenge bypass was attempted. This tool imports permitted local exports and does not fetch SteamDB pages.

The [Valve tag inventory](https://store.steampowered.com/tagdata/populartags/english) defines the expected tag set. The underlying game catalog also contains a historical third party snapshot described in THIRD-PARTY-NOTICES.md. A bundled profile is not a fresh Store verification.
