# Scandinavian Flick

A rally game in Rust: five rallies against fourteen rivals, fifteen stages (thirteen on real roads), four cars, damage, a co-driver, ghosts, replays, a photo mode and multiplayer.
It draws with [wgpu](https://wgpu.rs) and is a native program; no browser is involved.

| System | State |
| --- | --- |
| macOS, Apple silicon | Built, tested and played |
| Windows 10/11, 64-bit | Built on a Mac and played on one Windows PC; also runs on a 2012 laptop whose graphics only offer OpenGL 4.0, at about 3 pictures a second |

## Quick start

With [Rust](https://rustup.rs) installed, in the project folder, on either system:

```
cargo run --release
```

The first build takes longest; later ones only rebuild what changed.
Always use `--release` to play: the ordinary build is slower.

## Getting the files

Models, pictures, sounds, roads, the recorded numbers in `tests/ref` and the original game are kept with [Git LFS](https://git-lfs.com). Install it before cloning. If you have already cloned without it, or the game cannot read its files, run this in the project folder and build again:

```sh
git lfs install
git lfs pull
```

## Build on macOS

```sh
# Once: Apple's command line tools and Rust
xcode-select --install
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# Build and start
cargo build --release
./target/release/scandinavian-flick
```

Make a folder that runs without the project:

```sh
mkdir -p dist/scandinavian-flick
cp target/release/scandinavian-flick dist/scandinavian-flick/
cp -R assets dist/scandinavian-flick/
```

## Build on Windows

Use PowerShell. Once, install Microsoft's C++ build tools (Rust needs their linker) and Rust:

```powershell
winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
winget install Rustlang.Rustup
```

Open a **new** PowerShell window, so that `cargo` is found, and go to the project folder:

```powershell
rustup default stable-x86_64-pc-windows-msvc
cargo build --release
.\target\release\scandinavian-flick.exe
```

Make a folder that runs without the project:

```powershell
New-Item -ItemType Directory -Force dist\scandinavian-flick
Copy-Item target\release\scandinavian-flick.exe dist\scandinavian-flick\
Copy-Item -Recurse -Force assets dist\scandinavian-flick\
```

When copying the project from another computer, leave out `target`. It is several gigabytes and is made again by the build.

### If something goes wrong on Windows

- **`link.exe` not found**: the C++ build tools are missing; run the first `winget` line again, then open a new window.
- **No picture, or it crashes at the start**: update the graphics driver, then try each graphics system in turn:

  ```powershell
  $env:WGPU_BACKEND = "vulkan"; .\target\release\scandinavian-flick.exe
  $env:WGPU_BACKEND = "dx12";   .\target\release\scandinavian-flick.exe
  Remove-Item Env:WGPU_BACKEND   # back to automatic
  ```

- **"The assets folder is missing"**: `assets` must lie beside the `.exe`.
- **It stops or closes by itself**: the game writes `game-log.txt` beside the `.exe`. It names the graphics card, the free memory at each step, how fast it draws, and the last thing that worked.
- **The bar at the left** shows the way along the road. The yellow arrow is you, with the distance left; the pale, slightly transparent one is the ghost of your best drive. At a rally the blue one is the fastest rival, and online each player has one in their colour, yours being white.
- **Achievements** in the main menu are just for fun: six so far, one of them secret. They do not change the drive. The computer cannot earn them for you, and two players at one computer do not collect any. The list is in `src/feats.rs`; a new one is one more line there.
- On old graphics cards that only offer OpenGL the game draws without edge smoothing and at first at half the resolution. The first time, it also turns off **Shade in corners** and **Sunbeams** and sets **Scenery** to Light in Settings → Graphics; you can turn them on again.
- To see the full error, start the game from PowerShell and set `$env:RUST_BACKTRACE = "1"` first.

## Build for Windows on a Mac

This makes a Windows `.exe` with the GNU tools:

```sh
brew install mingw-w64
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

The program is `target/x86_64-pc-windows-gnu/release/scandinavian-flick.exe`. Copy it to the PC together with `assets`.

## Rally weekend

Six stages over three days, against fourteen rivals. Pick the rally, your car and how quick the rivals are, then start.

- **Before a stage** the briefing shows what to watch for, the time to beat and your tyres.
- **Between stages** there are 30 minutes of service. Damage stays on the car until it is repaired. Each minute over costs 10 seconds; more than 15 minutes late is not allowed. Tyres and setup are chosen here too.
- **If you give up a stage** you can rejoin with the fastest time plus 5:00, except on the last one.
- **The last stage** gives extra points to the five fastest.

The rally is saved after every stage and service, so you can leave and continue later. Single stages use the same rivals.

| Rally | Stages | Surface |
| --- | --- | --- |
| Northland | Kaarnajoki, Col de Sarvaz (the original game, invented) | Gravel, snow |
| Finland | Lankamaa, Ouninpohja | Fast gravel |
| Sweden | Ransby, Vargåsen with Colin's Crest | Snow and ice |
| Monte Carlo | Col de Braus, Col de Turini | Asphalt with patches of ice |
| Estonia | Prangli, Nõuni, Postitee | Fast gravel, and asphalt on the old Tartu–Võru post road |

Each rally is a file in `assets/rallies` with its stages; the game reads it at the start. A rally that needs a road which is not there is left out.

Under Single stage the stages are sorted by country; the two invented ones are under "Other".

## Multiplayer

Up to eight players, each on their own computer, or two at one computer. The others are see-through cars with their names; nobody can bump into anybody.

1. One player chooses **Multiplayer**, then **Host on the local network** or **Host over the Internet**.
2. The others choose **Join a game**. Games in the same network are listed there. For one over the Internet they type the code that the host sees.
3. The host chooses the stage, the car, the tyres and the driving help. They are the same for everybody. Then the host starts.

- **Start times:** 2 minutes between two cars, as at the rally weekend. The host can choose less, or all together. From the second stage on the slowest starts first.
- **The clock does not stop.** With the menu open the car brakes, and the time goes on.
- **A car or road that somebody lacks** comes from the host: the guest gets it in the lobby, sees how far it is, and can then drive. The same happens when a guest has another version of it. It stays in memory until the game is closed; nothing is written into `assets`, and best times and replays with it are not saved. If the host starts too early, the others wait up to a minute and a half for it.
- **All need the same version of the game.** When a stage, the way cars drive or the messages change, raise `PROTO` in `src/net/mod.rs`.

**Watching the others:** when you have finished or given up, the page with the times has **Watch** beside everybody who is still driving. C changes the camera, Q / E the player, Esc goes back to the times. Dents are not shown on a car you watch.

**Tracks beside the road:** a car that leaves the road presses down grass, ferns and low bushes, tears up the turf and leaves ruts in deep snow. They stay until the next start, and you see those of the other players too. They are only to look at: grip stays the same.

**Split screen** is for two players at one computer: **Multiplayer**, then **Split screen**. There you also choose what each of them drives with, and whether the pictures are one above the other or side by side. In the pause menu one can give up while the other drives on. Only the first player's best times are kept.

The bar between the pictures shows the way along the road for both: each has a pointer on their own side and their distance left at one end. Once both have passed a split, its number takes the colour of whoever was faster there.

| Two on one keyboard | Left | Right |
| --- | --- | --- |
| Drive | W A S D | Arrows |
| Handbrake | Space | Right Shift |
| Gear up / down | E / Q | . / , |
| Camera, look back | C, B | /, N |
| Back to the road (hold) | R | Enter |

It draws the stage twice, so it runs slower than one player. Trees and plants close by have fewer triangles there than in a whole window; these models are made while a stage loads. `--bench 10 --split over` or `--split beside` measures it.

**Over the Internet** there is no server and no relay. Host and guest each leave an encrypted note with their address in BitTorrent's public table, at a place that follows from the code. Then both send to each other at the same moment, so that both routers let the answers in. This means:

- Players learn each other's IP address. The nodes of the table see the addresses that ask them, as with any BitTorrent program.
- It does not work between all networks. If both routers use another port for every connection, as phone networks often do, the game says so. Another network for one of the two helps.
- To join can take up to about half a minute.

If nothing is found in the local network, allow the game in the firewall: Windows asks at the first start (choose private networks), and macOS asks for access to the local network. The host uses UDP port 48621, or one of the next four.

## Real roads

**Real**, from open data: the line of the road, the hills, lakes, fields and forests, where buildings stand and how large they are, and the public roads that cross or leave the stage.
**Made up**, because the data does not have it: the width of the road (on stages that turn from road to road it follows how important each one is), streams under bridges, dead trees, most jumps, ice, single trees, walls and rails, how the buildings look, and what closes the crossings: barriers, bales and parked cars.
Side roads are kept for up to 300 m; where two arms fork within a few metres only the larger one is there.
Tight hairpins are opened up a little so that the cars get round, and the lines are smoothed.
The stages lie on roads known from rallies or typical of the country; start and finish are not those of a real event.

Credits:

- Roads, land and buildings: © [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors, Open Database License (ODbL). The files `assets/roads/*/land.road.br` are made from this data and fall under the same licence, except those of the two invented roads, `forest` and `snow`.
- Heights: [Terrain Tiles](https://registry.opendata.aws/terrain-tiles/) on AWS, by Mapzen/Tilezen, from [several public sources](https://github.com/tilezen/joerd/blob/master/docs/attribution.md).

### Add a road

The game does not need this; the finished files are in `assets/roads`.

1. Add the road to `ROADS` in `tools/roads.py`: a few places it passes, as latitude and longitude.
2. Save two answers of the [Overpass API](https://overpass-turbo.eu) as JSON in a folder, here `map`. `S,W,N,E` is a box reaching at least 1 km beyond the road:
   - `map/all_NAME.json`: `[out:json];(way(S,W,N,E)[highway];way(S,W,N,E)[natural];way(S,W,N,E)[landuse];way(S,W,N,E)[building];);out tags geom(S,W,N,E);`
   - `map/rel_NAME.json`: `[out:json];relation(S,W,N,E)[~"^(natural|landuse)$"~"."];out tags geom;`
   - For the real land around it, one or more files `map/wide_NAME_1.json`, ... with a box reaching 15 km beyond the road: `[out:json];(way(S,W,N,E)[natural];relation(S,W,N,E)[natural];way(S,W,N,E)[landuse];relation(S,W,N,E)[landuse];);out geom;`
3. Run `python3 -I tools/roads.py map assets/roads NAME`. It fetches the heights itself and writes `assets/roads/NAME/land.road`, and `hills.road` if there are such files.
4. Describe the road in `assets/roads/NAME/road.json`; copy that of a similar road (open it first, see below) and change it (`Road` in `src/stage/roads.rs` explains the values). To use it in a rally, add it to a file in `assets/rallies` (open that folder first, too).
5. Run `cargo run --release --example homes -- NAME`. It chooses a building for each one on the map, in the style of the country, and writes `things.json`: the same buildings for both directions. The game only reads that file, so you can change it by hand; running the tool again overwrites it. For a country the tool does not know, add it to `examples/homes/farms.rs` or write the file by hand.
6. Look the map over: `cargo run --release --example check -- NAME NAME-rev`. It lists, with their metres, things in the air or inside each other and holes, steps and jumps in the ground. The game itself moves or leaves out what has no room, so what is left usually comes from `things.json`. `tests/check.rs` does the same for every stage.
7. Let the computer drive it for the times of the rivals, then check everything:

   ```sh
   FLICK_UNTIMED=1 FLICK_ROADS=NAME cargo test --release --test roads times -- --ignored --nocapture > times.txt
   python3 tools/times.py times.txt
   cargo run --release --example bundle -- pack
   cargo test --test roads
   ```

## Cars and roads are folders

All that belongs to a car or road lies in one folder. The game finds the folders by itself: no list names them, and adding one changes no other file.

| `assets/cars/NAME` | |
| --- | --- |
| `car.json` | Name, weight, engine power, gears, springs; `order` is its place in the garage |
| `look.json` | Paint, start numbers, cockpit, lamps, wipers, colour of flying paint |
| `engine.json` | Its sound |
| `damage.json`, `skin.bin.br` | What can bend and break |
| `body.model` | The model |
| `times.json` | Only for a car made after the roads: the rivals' times with it. Where a time is missing, the game estimates it |

| `assets/roads/NAME` | |
| --- | --- |
| `road.json` | Name, country, weather to choose from, place and date for the sun, and how the road is built |
| `times.json` | The rivals' times |
| `land.road.br` | Line, heights, woods, lakes and the houses of the map |
| `hills.road.br` | The real hills, woods, lakes and towns up to 40 km beyond the edge, just to look at. The two invented roads have none, and there the game draws plain hills |
| `things.json` | What stands beside the road and where, the same in both directions: houses, barns, wells, walls, bales. Empty for Forest and Snow |

| `assets/buildings/NAME` | |
| --- | --- |
| `home.json` | `half`: half its length and width in metres; `high`: its height; `body`: what can be hit |
| `body.model` | Its shape in three levels of detail, `NAME_LOD0` to `NAME_LOD2` |

`body` is `"block"` (closed), `"round"`, `"open"` (nothing to hit), `{"walls": true}` (walls one can fall into; `true` with one in front) or `{"light": 90}` (gives way; kg).
A building lies along x, its front looks along z, and its floor is at 0. The model is a binary glTF file, plain or packed. Its materials bring their own pictures, or name one of those in `assets/surfaces` (`"extras": {"surface": "brick"}`). To use a new building, name it in the `things.json` of a road.
Those that are there come from `cargo run --release --example homes -- buildings`, which overwrites them.

If a file is missing or damaged, or a road names a building that is not there, that car or road is left out and the game says which file it was (in the terminal). Tables are read at the start; models and land only when they are needed. Any file may be plain or packed (`NAME.br`), but not both.

In the project the tables are packed, as `car.json.br` and so on. To change one, open its folder, edit the `.json` files, try them in the game as they are, and pack the folder again:

```sh
cargo run --release --example bundle -- open assets/cars/tarn
cargo run --release --example bundle -- pack assets/cars/tarn
```

Without a folder both do it for all cars, roads, buildings and rallies (`assets/rallies`). `low.model` is not read by the game, only by a test.

A whole folder can also be one packed file, which works in place of the folder:

```sh
cargo run --release --example bundle -- cars strale strale.bundle
```

Every bundle carries a checksum, and only the files named above can be in it. That of a road also holds its buildings and their surfaces. In multiplayer the host sends such bundles by itself.

## Controls

| Key | Action |
| --- | --- |
| Arrows or WASD | Drive |
| Space | Handbrake |
| Q / E | Gear down / up |
| C | Next camera |
| V / B / N | Look left / back / right, as long as it is held; two together look between them |
| L | Lamps |
| R (hold) | Back on the road, +10 s |
| H | Display |
| M | Sound |
| Tab | The computer drives |
| F | Photo mode |
| F11 | Full screen |
| P or Esc | Pause |

**From road to road:** Kintsli, Põlgaste and Las Ramblas turn off at real crossings, between gravel, narrow lanes, grey asphalt and black tarmac with painted lines. `turns` in `tools/roads.py` writes into the road file what each part is: width, surface, lines and bridges. Kintsli and Põlgaste each cross a bridge.

**Desert:** Tabernas and Las Ramblas lie in the dry south-east of Spain: sand and stones, dry bushes, agaves and dead trunks. In a stage's `road.json`, `dry` gives the ground and bushes this look, and `sparse`, `rocks` and `young` say how many trees and stones there are.

**Rock:** where a bank beside the road is steeper than about 45 degrees it is bare rock, on every stage. `src/render/cliffs.rs` lays a skin of triangles over the ground there; its ledges come from the height map of a scanned cliff, the fine cracks from its normal map, and grass or snow lies on whatever is flat enough. The boulders are thirteen scanned rocks of some ten thousand triangles, baked into models of 620, 170 and 44 with the lost detail in a normal map, from pebbles to 3.4 m. The scans are free (CC0) ones from [Poly Haven](https://polyhaven.com): `marble_cliff_03` by Amal Kumar, `rock_moss_set_01` and `rock_moss_set_02` by Kless Gyzen.

**Plants far away:** undergrowth is seen up to 230 m. Close by all of it is there; farther away ever fewer plants, a little larger, and each has its own distance at which it shrinks away, so no edge moves along with the car. Only what is in the picture, and not hidden by fog, is drawn. A blade of grass is never drawn thinner than a pixel, which would be a row of dots; instead it is see-through by as much, in whole steps for each blade (`blades` in `plants.rs`). Trees too change from one model to the next each at its own distance (`src/render/plants.rs`, `place` in `scene.wgsl`).

**Trees far away** are flat pictures. They are not stored: while a stage loads, `src/render/snap.rs` takes them of the trees' own light models from 16 sides, with colour, the way each spot faces, its shade, how near it is and whether it is leaf or bark. So the flat tree is lit by the same rules as the model and can take its place early. How early depends on how well a tree is seen (`Sight::away` in `world.rs`): the first row by the road and trees alone in a field keep the detailed model up to some 37 m and become flat at 75 to 90 m; those with two others between them and the road change at 13 m and are flat from 36 to 45 m. The light model is cut from the detailed one while loading (`thin.rs`): every leaf card and branch stays where it is, with about half the triangles. A tree that was knocked over always stays a model.

**Shadows far away.** Two shadow maps follow the car and reach some 170 m ahead. Beyond that the ground takes the shadows of trees and houses from one map of the whole stage, a point for every 1.25 m, which `src/render/shade.rs` draws once while loading: the sun stands still during a drive. A tree that is knocked over keeps its shadow on that map.

**What is hidden is not drawn.** For every picture `src/render/veil.rs` looks from the camera over the land in some 400 directions and leaves out trees, ground, road and rocks that stand behind a hill. Shaders that never leave out pixels are kept apart from those that do (`fs_car` and `fs_car_depth`, `fs_mesh_whole` and `fs_mesh`): only with the first can the graphics card skip the inside of the car or a trunk behind a house. Undergrowth more than 24 m away has light models, made like those of the trees.

**Mixed ground:** on the real roads every spot is a mixture of kinds: sand on dry rises, mud in hollows and beside lakes, clay in the fields, grass in the middle of the road, stones where cars cut corners or side roads join, bare patches in worn snow. The same mixture sets the look, the grip, the dust, the dirt on the car and the sound. The two made-up stages keep the ground of the original. `src/stage/soil.rs` lays it out, and `cargo run --release --example ground nouni` prints what a road is made of.

**Weather:** clear, cloudy, mist, rain and snowfall, chosen under **Conditions**. Each stage offers those that suit it (`road.json`). The weather and the start time are chosen separately, and neither changes the other.

**Asphalt:** these tyres grip best at a small angle, so with keys or a stick the steering stops close to it, and a corner taken with the key held down is not a slide. The handbrake still starts one, with either gearbox. Black marks stay only where a tyre really slides (over 4 m/s), so not from rolling, turning or braking with ABS. Ice on the passes is pale all over, exactly where it is slippery. `tests/asphalt.rs` holds all this, `cargo run --release --example asphalt` compares the hard and soft tyres with the earlier ones, and `cargo run --release --example grip FILE.replay 1` prints what the tyres did in a saved drive, second by second.

**Kinds of road:** the map of a stage tells how many percent of it are gravel, asphalt, tarmac with lines, snow or ice (`ground` in `src/map.rs`).

**Strale 2000 K:** a rear-wheel-drive car of the early 1980s with a supercharged engine behind the seats, 305 hp and 1000 kg. It puts its power down better than the Tarn and turns in when you lift off. The original game has no such car: `tools/strale.py` makes its body, paint, crash cloth and crash structure from the Tarn's in Blender (the commands are at the top of that file). `tests/strale.rs` checks that it stays whole on the road and that its engine suffers when the tail is hit, not the nose.

**Rain:** on gravel and asphalt. Asphalt loses about a quarter of its grip and gravel a tenth; soft tyres cope best, hard ones worst (`rain` in `data/tyres.json`, the ground in `TyreSet::on`). The computer drives to suit, and rivals have their own times for the wet. One stage each in Finland, Monte Carlo and Estonia is wet. Puddles lie in the ruts, at the edges and in hollows (`src/stage/pools.rs`). The car, the computer and the picture use the same depths: a wheel in a puddle is held back and pulls the car to that side, and at speed the tyres ride up on the water. After a change to grip or puddles, `FLICK_RAIN=1` before the command in `tools/times.py` measures those times again.

**Replays:** choose **Save replay** while you watch a drive, and open it later under **Replays** in the main menu. The files are in the folder `replays` beside the saved game (on a Mac `~/Library/Application Support/Scandinavian Flick/replays`, on Windows `%APPDATA%\Scandinavian Flick\replays`). A file holds what the driver did, about 100 kB a minute, and the game drives it again, so it shows everything from any camera. A changed game can make another drive of it; the game says so and from when. To look into a crash, `--tell FILE.replay` writes every hit and every broken part.

**Time of day:** each stage has its place on the map and its rally a date, so the sun stands where it really would at the start time. Change **Start time** in half hours beside the conditions; the page says how high the sun stands and when it rises and sets. It keeps its place during the stage. The sky is painted while the stage loads and costs nothing while driving. After sunset the lamps go on. Records and rivals' times count for the conditions, whatever the hour.

**The start:** in the countdown the car is yours. Hold the handbrake with full throttle and let it go at Go; after that you see your reaction time. If you cross the line before Go, it is a false start and costs 10 s. As long as you touch nothing, the car stands by itself.

In the menus: arrows and Enter, Esc to go back, or the mouse. In the garage Q / E change the car, and the mouse or the right stick turns the camera round it. H hides the page to show only the car.

Gamepads work when plugged in: left, down and right on the direction pad look that way at once, the right stick looks around freely, up is the lamps and X hides the display. Photo mode is in the pause menu. Steering wheels are set up in the game under Controls.

## Options

Without options the game opens with its menu. Options about the stage, car or camera go straight to the start:

```
cargo run --release -- --stage snow --car vesper --camera cockpit
```

| Option | Values |
| --- | --- |
| `--stage` | `forest`, `snow`, `ouninpohja`, `lankamaa`, `vargasen`, `ransby`, `turini`, `braus`, `prangli`, `nouni`, `postitee`, `kintsli`, `polgaste`, `tabernas`, `rambla` |
| `--car` | `halden`, `vesper`, `tarn`, `strale` |
| `--light` | Weather: `evening` (clear), `cloudy`, `mist`, `rain` on gravel; `clear`, `cloudy`, `night` (snowfall) on snow; `clear`, `cloudy`, `mist`, `rain` on asphalt |
| `--clock 21:30` | Time of day at the start; the sun stands where it really would |
| `--camera` | `chase`, `far`, `bonnet`, `cockpit`, `bumper` |
| `--reverse` | Drive the stage the other way |
| `--open FILE.replay` | Watch a saved drive |
| `--tell FILE.replay` | Write what happened to the car in a saved drive, and quit |
| `--ai` | The computer drives |
| `--mute` | No sound |
| `--bench 10` | Drive by itself for 10 seconds and print the frame rate |
| `--scale 70` | With `--bench`: the render scale, 50 to 200 |
| `--detail 1,0,1` | With `--bench`: shadow edges 0 to 1, edge smoothing 0 to 1, textures at a slant 0 to 3; may go on with shade in corners, sunbeams and scenery, each 0 or 1 |
| `--auto` | With `--bench`: use automatic resolution and print what it does |

`--help` lists the rest, such as saving pictures and sound without opening a window.

## If the game runs slowly

Lower **Settings → Graphics → Render scale**. Below 100 % the scene is drawn smaller and enlarged, which is faster and softer; above 100 % it is sharper and slower. **Automatic resolution** goes below that for a while by itself when the game runs under 60 pictures a second. Text and menus stay sharp. Pictures saved in photo mode are always drawn in full.

More settings on the same page trade looks for speed. Frames a second on an M2 Pro at 2560 x 1440, Ouninpohja:

| Setting | Changed from | To | Before | After |
| --- | --- | --- | --- | --- |
| Shadow edges | Soft | Sharp | 61 | 62 |
| Edge smoothing | 4× | 2× | 61 | 65 |
| Textures at a slant | 8× | Off | 61 | 65 |
| The last two | 4×; 8× | 2×; 4× | 61 | 68 |

Time for one picture on the same computer at 2560 x 1440, Kaarnajoki, 17.4 ms with everything on:

| Setting | Changed to | Milliseconds |
| --- | --- | --- |
| Shade in corners | Off | 16.6 |
| Sunbeams | Off | 16.4 |
| Scenery | Light | 14.6 |
| All three | | 12.4 |

On a Mac the game draws through Metal, on Windows through DirectX 12 or Vulkan.

## Where things are saved

| | macOS | Windows |
| --- | --- | --- |
| Settings, liveries, start number, best times, ghosts, the rally you are in | `~/Library/Application Support/Scandinavian Flick` | `%APPDATA%\Scandinavian Flick` |
| Photos | `~/Downloads` | `%USERPROFILE%\Downloads` |

`FLICK_SAVE` (a file) and `FLICK_PICTURES` (a folder) choose other places.

## Packed files

Models and tables in `assets` are packed with Brotli and unpacked when the game loads them. They come from the [original browser game](https://chippingaround.itch.io/scandinavian-flick). Its page is kept here as `scandinavian-flick.html` (build 2026-12-25T03:05). To make the packed files again:

```
cargo run --release --example pack
```

Positions in models are kept in 16 bits, and only what the game reads is kept. `tests/packed.rs` checks them against the original game. Files in `data` are packed by the normal build.

## Shader checks

`cargo build --release` leaves out the safety checks that the graphics library adds to shaders. `cargo run` and `cargo test` keep them, so try a changed shader with `cargo run` first: a mistake that is caught there could crash the release version or draw a wrong picture.

## Tests

```
cargo test
```

Two tests use the real Internet and so run only when asked:

```sh
cargo test --test net_live -- --ignored --nocapture
```

Several tests compare the driving, damage and sound with numbers recorded from the original game. Three things differ on purpose, on every stage: a guardrail is solid along its whole length, a post that falls no longer drags the bodywork from where an earlier one lay, and signs stand on steel posts in the ground, which take some speed from the car when it tears them out (`hold` in `data/props.json`, in kJ). The car, its damage and its handling follow the same rules on all stages; a stage only brings its road, ground and objects.
They have only been run on macOS. Tiny rounding differences on Windows could make some of them fail
without anything being wrong with the game.

## Folders

| Folder | Contents |
| --- | --- |
| `src` | The game; `src/render` draws, `src/vehicle` is the car, `src/audio` the sound |
| `assets` | Cars, roads, rallies, models, pictures and sounds; needed to play |
| `data` | Tyres, surfaces, drivers and other numbers shared by all cars and roads; packed and built into the program by `build.rs` |
| `tests` | Tests and the recorded numbers they compare with |
| `tools/strale.py`, `tools/shape.py`, `examples/car.rs` | Make the Strale's model with Blender |
| `tools/roads.py`, `tools/times.py` | Make the real roads and the rivals' times |
| `tools/rocks.py`, `examples/rocks.rs` | Make the boulders and the picture of the cliffs from scans with Blender |
| `examples/check.rs` | Looks for mistakes in maps; with `--feet` it writes `data/feet.json`, where models touch the ground (`src/stage/rest.rs`) |
| `examples/homes` | Chooses the buildings of a real road by country (`farms.rs`) and makes their shapes and surfaces (`shapes.rs`) |
| `examples/made.rs` | Makes the land of the two invented roads |
| The rest of `tools`, `reference`, `scandinavian-flick.html` | The original browser game and scripts that took data from it; needed for packing and its test, not to build or play |
