# NexusWorks

NexusWorks is a Blender-style 3D app for **Android, iPhone/iPad and desktop**. It's written in Rust with [macroquad](https://github.com/not-fl3/macroquad).

**Website and downloads: https://nexusrubi.github.io/NexusWrks/**

![logo](assets/logo.png)

## Features

* **Blender-style layout.** The top bar has the File, Edit, Render, Window and Help menus plus workspace tabs (Layout, Modeling, Shading, Animation). The 3D viewport has a header (View, Select, Add, Object), a tool shelf, a navigation gizmo, an Outliner, a Properties editor with Render, World, Object and Material/Data tabs, a Timeline and a status bar.
* **Phone layout:** on phones held sideways and on tablets, one icon bar on top (☰ menu, undo, redo, mode, workspace, snap, shading, view options), a side rail (Outliner, Properties, Add, Tools, AI, Play), and the Outliner / Properties as a panel floating over the 3D view only when opened.
* **Split screen:** Android split screen / pop-up view and iPad Split View / Slide Over keep the app running (the APK build patches cargo-quad-apk's `configChanges`, see `scripts/quad_apk_patch.sh`; the iOS build allows every iPad orientation without `UIRequiresFullScreen`).
* **Blender-style modeling (Edit Mode):** Inset (I / Shift I), Bevel (Ctrl B), Loop Cut (Ctrl R), Bridge Edge Loops (V), Spin around the 3D cursor, Poke, Duplicate (Shift D), Separate (P), Merge by Distance, Dissolve Faces / Vertices, Triangulate (Ctrl T), Tris to Quads (Alt J), Recalculate Normals (Shift N), Smooth and Randomize, with an **Adjust Last Operation** panel. Select Linked (Ctrl L), edge loops (Alt click), Select More / Less (Ctrl + / −). Code: `src/modeling.rs`.
* **Object tools:** Booleans (difference / union / intersect, BSP CSG in `src/csg.rs`), Join (Ctrl J), Set Origin, Apply Transform (Ctrl A), Snap (Shift S) and a movable 3D cursor. New modifiers: Bevel, Wireframe, Weld, Triangulate. MCP: `mesh_edit` takes every new op (`inset`, `bevel`, `loop_cut`, `spin`, …), plus `boolean`, `join_objects`, `set_origin`, `apply_transform` and `cursor`.
* **Exports you can find:** everything is written to the app folder first, then Android copies it into `Downloads/NexusWorks` through MediaStore (Android 10+; older phones ask for storage permission and get a media scan), and iPhone / iPad open the Save to Files sheet (`src/share.rs`). Desktop uses the Documents folder. Roblox exports keep part counts down: flat rectangles become single Parts and detailed meshes share a triangle budget.
* **Roblox characters:** R6 and R15 rigs (Add → Roblox R6 / R15 Character, or the AI's `rig` with `type: "r15"`), 9 animation presets on both, exported with Humanoid, Motor6Ds and KeyframeSequences.
* **Model import:** File → Import Model (or `import_model`): Roblox `.rbxm` (LZ4 / Zstandard chunks) and `.rbxmx`, glTF `.glb` / `.gltf` with colours and textures, and `.obj`. **Export `.glb`** (`export_glb`).
* **Roblox tools:** Wedge, Corner Wedge, Spawn Location, Seat and Truss parts that export as their real classes, Snap to Studs, and Roblox Check (`roblox_check`).
* **Image importing:** Add → Image (or the AI's `import_image`): a picture from a web link, the documents folder or a dropped file, used as a picture plane, a reference board, a texture (front / box / wrap projection), a 3D logo (extruded cut-out) or a heightmap terrain.
* **Mesh Generator:** Add → Mesh Generator (or `generate_mesh`): rocks, crystals, trees, swords, terrain, islands and more as single meshes with baked colours. `roblox_mesh` exports any selection or build as a Roblox-ready .obj + .mtl + .png under 20,000 triangles, or joins it into one mesh.
* **Tools window:** every tool by name, in sections, with search (Tools rail button, F3).
* **Crash safety:** a panic in a frame is caught and logged to `crash_log.txt`; Help → Copy Crash Report.
* **Fast viewport:** lighting runs in a GPU shader and each object's triangles are kept between frames (`NEXUS_CPU_SHADE=1` uses the old CPU shading; `NEXUS_PERF=1` prints frame timings).
* **Themes:** Blocky (the default: square bevelled widgets and a pixel font, `assets/Minecraft.ttf`), Blender Dark, Blender Light, Midnight, Nexus, Forest and High Contrast (Window menu or File → Preferences; the choice is remembered). Rounded panels, collapsible property panels, and number fields you drag to change.
* **3D viewport:**
  * Z-up world with a floor grid, coloured axes and a 3D cursor.
  * Wireframe, Solid and Material Preview shading.
  * Orange outline around selected objects.
  * Move, rotate and scale gizmos, with optional snapping.
  * Perspective and orthographic views. Tap an axis on the navigation gizmo to jump to Front, Right, Top or another axis view. You can also look through the scene camera.
* **Objects:** plane, cube, circle, UV sphere, icosphere, cylinder, cone, torus, empty, point light and camera. You can duplicate, delete, hide, unhide and rename them, and clear their location, rotation or scale. Undo and redo are supported.
* **Edit Mode (`Tab`):** real editable meshes with vertex, edge and face selection (`1 2 3`). Extrude (`E`), subdivide, delete vertices or faces (`X`), merge at centre (`M`), fill / make face (`F`) and flip normals (`Alt N`). Move, rotate and scale the selection with the gizmo. Shade Smooth / Flat.
* **Sculpt Mode** (Mode menu or `Ctrl Tab`): Draw, Inflate, Smooth, Grab, Flatten and Pinch brushes with X symmetry, add/subtract (hold `Ctrl` to invert), radius (`[` `]`) and strength. **Add Detail** (`Shift D`) subdivides the mesh for finer sculpting. Hotkeys `X I S G F P` pick brushes.
* **Texture Paint:** paint straight onto objects with Draw, Soften, Erase and Fill brushes, a colour picker and palette. The painted image texture shows in Solid and Material views and in path-traced renders, is saved inside `.nexus` files, and can be exported as a PNG (`textures/`).
* **Modifiers** (Properties → wrench tab), non-destructive and stackable: Subdivision Surface (Catmull-Clark, capped so phones stay fast), Mirror, Array, Solidify, Smooth, Twist, Displace (noise bumps), Taper, Inflate and Decimate (fewer vertices). Each one can be toggled, reordered, applied or removed.
* **Materials:** base colour (palette or RGB), metallic, roughness and emission. Lights have colour, power and radius (soft shadows). Cameras have a focal length.
* **Animation:** insert keyframes, auto-keying, and three editors (switch with the button at the left of the timeline header):
  * **Timeline** with scrubbing, playback and jumping to the previous or next keyframe.
  * **Dope Sheet**: select (click, `Shift` click, `A`), drag to move and delete (`X`) keyframes for every object.
  * **Graph Editor**: the animation curves of the active object per channel (location, rotation, scale X/Y/Z); drag key points to change values and timing.
  * **Interpolation** per keyframe (`T` or the Key menu): Bezier, Linear, Constant, Ease In, Ease Out, Back, Bounce and Elastic.
  * Keyed fields turn yellow or green, as in Blender.
* **Rigging (armatures and bones):**
  * Add → Armature → **Single Bone** or **Human Rig** (hips, spine, chest, neck, head, arms, hands, legs and feet).
  * Bones are drawn as Blender-style octahedrons, in front of meshes by default, with dashed lines to unconnected parents.
  * **Armature Edit Mode** (`Tab`): click joints or bones, **Extrude** (`E`) new bones from a tip, **Add Bone** (`Shift A`), delete (`X`) and move heads and tails with the gizmo. The Bone tab sets the name, parent, Connected, Deform, head, tail and roll.
  * **Pose Mode** (`Ctrl Tab`, or `Tab` back from Edit Mode): rotate, move and scale bones with the gizmo. Children follow their parents. Clear the pose (`Alt R`, `Alt G`, `Alt S`). The Bone tab has the pose fields, Clear Pose and Insert Keyframe.
  * **Skinning:** select meshes, then the armature, and use **Parent to Armature** (`Ctrl P`). Automatic weights bind each vertex to the nearest bones (up to 4), and the meshes deform live as you pose, in the viewport and in renders. **Clear Parent** (`Alt P`) unbinds.
  * **Pose animation:** keyframes on an armature store the whole pose and interpolate between keys with the usual interpolation types.
* **Parenting:** Object → **Parent to Active Object** (or the AI's `parent` action). Children keep their place, then follow their parent when it moves, turns, scales or is animated.
* **Roblox R6 rigs:** the AI's `rig` action makes a Roblox-sized R6 character (Torso, Head, arms, legs on Motor6D-style joints), poses it and adds animation presets: T-Pose, Idle, Walk, Run, Jump, Wave, Dance, Sit and Punch.
* **Timeline sounds:** the AI's `sfx` action puts a sound on the timeline (24 presets such as Jump, Coin, Laser, Explosion, Footstep, Engine, Thunder, or custom synth layers). It plays when playback reaches its frame and shows in the timeline's Sounds row.
* **Export to Roblox:** File → **Export to Roblox (.rbxm)** (or the AI's `export_roblox`). Cubes, spheres and cylinders become Parts, other meshes are rebuilt from WedgePart triangles, lights and sounds come along, and R6 rigs become real characters (Humanoid, Motor6Ds, their animation as a KeyframeSequence). Also `.rbxmx`, places (`.rbxl`), the animation alone, or a Studio command-bar script. In Roblox Studio: right-click Workspace → Insert from File.
* **Game maker** (like Unity or Roblox Studio). Press **Play** (`F5` or the green ▶ button) to play your scene as a game:
  * A blocky player character that you control with WASD/arrows, Space to jump and Shift to run, plus mouse drag to look. On phones there's a touch joystick, a jump button and drag-to-look. Cameras: third person, first person, top down or the scene camera.
  * **Behaviours** (Properties → Game, the green ▶ tab): Spawn Point, Checkpoint, Coin, Kill Brick, Goal, Jump Pad, Speed Pad, Teleporter, Spin, Float, Moving Platform, Enemy (chases players), Particle Emitter, Touch Sound, No Collision, Label and **Script**.
  * **Add → Game**: ready-made parts (coin, kill brick, jump pad, moving platform, spinner, enemy, teleporter, campfire, torch, fountain, magic portal, sign...).
  * **Scripts** in [Rhai](https://rhai.rs), a small Rust-like language, with a code editor (templates, API help, syntax colours, error checking). Events are `start()`, `update(dt)`, `touched(player)` and `collected(player)`. Scripts can move, rotate, hide, recolour and destroy objects, `spawn_part(...)`, show messages, play sounds and effects, and end the game.
  * **Game Settings**: title, camera, walk speed, jump height, gravity, respawn height, time limit, score to win and max players. HUD with score, timer, leaderboard, banners and a win screen.
  * **File → New Game (Lava Obby template)**: a ready-to-play obstacle course to start from.
* **Discord accounts:** **Log in with Discord** (Team window) opens your browser, you approve on Discord and come back logged in with your Discord name and avatar. The login is remembered for 30 days. In sessions everyone sees who's a verified Discord player, and hosts can tick **Only players logged in with Discord can join**. Guests can still play with a typed name when that's off. Needs a relay server with Discord login turned on ([see below](#discord-login-accounts)).
* **Multiplayer** (people button in the top bar, Multiplayer on the start screen, or File → Multiplayer):
  * **Host a game** gives a 6-letter game code; friends type it and tap **Join** from anywhere. Everyone edits the same scene live, sees each other's selections in their own colour, and can chat.
  * **Play together** and everyone plays the game. The host runs the game and the others join as players.
  * Games go through the NexusWorks relay, a Cloudflare Worker in `relay-worker/` (see [below](#internet-play-relay-server)). **More options** has same-Wi-Fi hosting (no internet), your own relay, and Discord.
  * **Discord:** paste a channel webhook URL (Discord: Server Settings → Integrations → Webhooks). Then **Post invite to Discord** posts the join code to the channel, and winners and new sessions can be announced automatically. **Copy invite for Discord** copies a message you can paste into any chat.
* **Physics playtest** (`F8`, Object → Play Physics Test or the Physics tab):
  * **Add → Physics:** Part, Bouncy Ball, Jelly Cube, Squishy Ball, Metal Crate, Bomb, Fireball, and anchored Platform and Ramp pieces. Any mesh can get physics in **Properties → Physics** (the green ball tab).
  * **Anchored or unanchored:** unanchored parts fall, tumble, roll and stack. Anchored parts, and meshes without physics, stay put and act as solid ground. There's also a floor at Z = 0.
  * **Rigid or squishy:** squishy bodies squash when they land, jiggle and spring back up. Squishiness, bounciness, friction, mass and gravity can be set per part. Start velocity and spin let you launch things.
  * **Drag parts while playing to grab and throw them** (mouse or finger).
  * **VFX:** GPU billboard particles with soft textured sprites, colour ramps, additive glow, flickering flames, rising smoke, sparks that bounce, shockwave rings, camera shake, scorch marks and dynamic lights that light up nearby objects. Impact bursts: Dust, Sparks, Confetti, Stars, Splash, Explosion, Magic, Electric, Hearts and Smoke Poof. Trails: Fire, Smoke, Sparkles, Bubbles, Rainbow, Magic, Electric and Snow. Emitters for games and scenes: Campfire, Torch, Smoke, Steam, Fountain, Sparkles, Magic Portal, Fireflies, Snow and Rain.
  * **SFX:** impact sounds (Boing, Thud, Clink, Pop, Splat, Squish, Boom), synthesised in the app; louder hits play louder. Tap a sound in the panel to hear it.
  * **Explode on impact:** blows the part up and knocks nearby parts away.
  * Stop (`F5`, `Esc` or the red button) puts everything back where it started. World settings: gravity, floor, speed, effects on/off and volume.
* **Rendering:** F12 renders through the scene camera with the **Nexus Path Tracer**: a progressive, multi-threaded CPU path tracer with a BVH, soft shadows, glossy metals, emission, world lighting and filmic tone mapping. Samples, bounces and resolution % are in Properties → Render. **Save PNG** writes the image to `renders/`. The fast **Raster** engine is still there.
* **Files:** File → Save / Save As / Open (`Ctrl S`, `Ctrl Shift S`, `Ctrl O`) with `.nexus` files (JSON), and File → Export OBJ (`Ctrl E`). Files go to `Documents/NexusWorks` on desktop, the Files app on iPhone/iPad (*On My iPhone → NexusWorks*), and the app's own storage on Android.
* **AI control (MCP):** a built-in [Model Context Protocol](https://modelcontextprotocol.io) server lets AI agents build, edit, animate and render scenes. See [below](#ai-control-mcp).
* **Mobile-friendly:**
  * Large touch targets.
  * Tap to select, drag to orbit, two fingers to pan and pinch to zoom.
  * Drag the gizmo handles, or drag a selected object, to move it.
  * In portrait mode, the Outliner and Properties move to a tabbed bottom panel.
  * The interface is sized in real points, so it's the same comfortable size on every phone, from an iPhone mini to a Pro Max. Landscape on a phone switches to a compact layout with a large 3D view (no status bar, timeline only in the Animation workspace).
  * Stays clear of the notch, Dynamic Island and home indicator (iOS safe area). Windows scroll with a finger drag.
  * Window → Larger/Smaller Interface changes the size of the interface.
* **Desktop shortcuts** (Blender-style): `Tab`, `Ctrl Tab`, `Ctrl P`/`Alt P`, `F5` (play game), `F8` (physics test), `G R S W`, `E`, `Shift A`, `Shift D`, `X`, `A`/`Alt A`, `H`/`Alt H`, `I`, `T`, `F2`, `Space`, numpad views, `Home`, `F12`, `Ctrl Z`, `Ctrl S`, `Ctrl O`, `[` `]`. Help → Shortcuts & Gestures lists them all.

## AI control (MCP)

To control NexusWorks from anywhere, tap **AI** in the top bar (or File → Preferences → Connect AI), turn it on and tap Copy link, then add that link to ChatGPT, Claude, Gemini, Grok or Claude Code as a custom MCP connector. It connects through the RuBlender AI relay on Cloudflare (`rublender-mcp.roblenderstudio.workers.dev`). Anyone with the link can edit your scene, so keep it private; New link replaces it.

Over the hosted link, shapes keep RuBlender's Blender sizes (a 2 m cube at scale 1, radius-1 spheres and cylinders) and its size params (`radius`, `depth`, `size`...), so models built for RuBlender come out the same. If the app goes to the background on a phone while an AI is building, its edits are queued (the AI gets `queued: true`, and inspect answers from the last known scene) and they appear when the app comes back. Android keeps the link going in the background for a while; iOS freezes apps a few seconds after you leave them, so on iPhone keep NexusWorks open while the AI builds.


### Builds: whole models in one command

AIs (and you, from **Add → Builds**) can make a complete, detailed model in one step instead of placing boxes one by one:

- **house**: furnished by default: living room (sofa, TV, rug, coffee table, lamp, armchair, plant), bedroom (bed, nightstand, wardrobe), kitchen (counter with sink and hob, fridge, wall cabinets) with a dining table and chairs, ceiling lights, doors and glass windows. Options: `floors` (1-5, with stairs), `width`, `depth`, `wall_height`, `roof` (`gable`, `flat`, `none`), `wall_color`, `roof_color`, `trim_color`, `floor_color`, `interior`.
- **room**: `type` `living_room`, `bedroom`, `kitchen`, `dining`, `office` or `bathroom`, as an open cutaway.
- **furniture and props**: table, chair, sofa, armchair, bed, nightstand, wardrobe, bookshelf, desk, office_chair, tv, counter, fridge, lamp, ceiling_light, rug, plant, toilet, bathtub, sink, tree, pine, bush, rock, fence, street_lamp, bench, car, sports_car (supercar), truck, bus, airplane, helicopter, boat, rocket, ufo, train, bike, person, robot, dog, cat, horse, bird, fish, skyscraper, apartment, road, traffic_light, mailbox, campfire, tent, mountain, volcano, flower, cactus, lighthouse, windmill, playground, fountain, crate, chest, sword, well, tower, castle, bridge, obby, shop.

Locally: `scene_command {"action":"build","what":"house","floors":2,"location":[0,0,0],"yaw":0}`. Over the hosted link (whose tool list is fixed): `{"action":"prefab","preset":"House","params":{"interior":true,"floors":2}}`. The parts are named `Group/Room/Item/Part` (for example `House/Kitchen/Fridge/Body`). Use the group name, or a prefix such as `House/Roof`, with `transform`, `delete`, `duplicate`, `visibility` or `material` to change the whole build at once, or use `group` (`move`, `rotate`, `delete`, `duplicate`, `hide`, `show`, `color`, `list`). `scene_inspect` sums builds up under `groups`, and the `guide` action lists everything an AI can build.

NexusWorks runs an MCP server inside the app, at **`http://127.0.0.1:9876/mcp`** (Streamable HTTP, JSON responses). On desktop it starts automatically. On a phone, turn it on in **File → Preferences → Local MCP**.

**File → Preferences → Local MCP** has **Copy** buttons for the endpoint and the token, plus **Copy Claude Code command** and **Copy JSON config** (for Cursor, Claude Desktop and other clients). Paste the result where your AI client asks for it.

Add it to Claude Code:

```sh
claude mcp add --transport http nexusworks http://127.0.0.1:9876/mcp
```

Other clients can use the same URL. If a client only supports stdio servers, build the small bridge in `tools/nexusworks-mcp` and point the client at it:

```sh
cargo build --release --manifest-path tools/nexusworks-mcp/Cargo.toml
# command: tools/nexusworks-mcp/target/release/nexusworks-mcp
# env:     NEXUS_MCP_URL=http://127.0.0.1:9876/mcp   (optional)
```

| Tool | What it does |
| --- | --- |
| `scene_inspect` | Lists every object (transform, material, armature bones and pose, skin bindings, light/camera settings, mesh size, modifiers, keyframes and their interpolation, texture), plus the mode, theme, brushes, animation editor, timeline, world, render settings and current file. Can also return a mesh's vertices and faces. |
| `scene_command` | One action: `build` (whole furnished houses, rooms, furniture and props), `group`, `guide`, `create`, `set`, `look_at`, `delete`, `duplicate`, `select`, `mesh` (build any mesh from vertices and faces), `get_mesh`, `modifier`, `edit` (extrude, subdivide, merge, fill, flip, delete, plus move/rotate/scale of the selection), `mode` (object/edit/sculpt/paint/pose), `bone` (list, add, extrude, set, remove bones), `pose` (rotate, move or scale bones, reset, and keyframe the pose), `parent` (bind meshes to an armature with automatic weights, or clear it), `add_part` (ready-made physics parts), `physics` (anchored, rigid/squishy, bounciness, friction, VFX, SFX, explode, world gravity), `simulate` (play, stop, or run the physics for N seconds and report where everything landed), `play_sound`, `behavior` (add, set, remove or list game behaviours), `script` (write, check or read Rhai scripts, or use a template), `add_game_part`, `game` (game settings; play, stop, or play the game for N seconds with a move/jump input and report positions, scores and the log), `new_game`, `team` (host, join, leave, chat, status), `discord` (post to a webhook), `account` (Discord login status, log in, log out, require login), `sculpt` (any brush along a stroke of 3D points), `sculpt_detail`, `paint` (brush strokes or fill in any colour), `texture` (create, clear, remove, save PNG), `keyframe` (with interpolation), `keyframe_edit` (list, delete, move, set values, change interpolation), `anim_editor` (timeline/dope sheet/graph), `theme`, `timeline`, `world`, `view`, `render`, `render_status`, `save`, `open`, `list_files`, `export_obj`, `new_scene`, `clear_scene`, `demo`, `undo`, `redo`. |
| `scene_batch` | Several commands as **one undo step**. If any command fails, the whole batch is rolled back. |
| `scene_screenshot` | PNG of the app window. With `render_image: true` it returns the latest path-traced render. |

Example batch:

```json
{"commands": [
  {"action": "create", "type": "cube", "name": "Body", "location": [0, 0, 1], "color": "#e8743b"},
  {"action": "edit", "name": "Body", "op": "extrude", "select": {"normal": [0, 0, 1]}, "move": [0, 0, 1], "scale": 0.6},
  {"action": "modifier", "name": "Body", "op": "add", "type": "subsurf", "levels": 2},
  {"action": "look_at", "name": "Camera", "target": [0, 0, 1]},
  {"action": "render", "samples": 64}
]}
```

Sculpting and painting from an AI (points are world-space and snap onto the surface):

```json
{"commands": [
  {"action": "create", "type": "uv_sphere", "name": "Head", "location": [0, 0, 1], "color": "#d9a37a"},
  {"action": "sculpt_detail", "name": "Head", "levels": 2},
  {"action": "sculpt", "name": "Head", "brush": "inflate", "points": [[0, -1, 0.9]], "radius": 0.2, "repeat": 3},
  {"action": "sculpt", "name": "Head", "brush": "grab", "points": [[0, 0, 2]], "radius": 0.4, "move": [0, 0, 0.4]},
  {"action": "paint", "name": "Head", "points": [[-0.35, -1, 0.7], [0, -1, 0.6], [0.35, -1, 0.7]], "color": "#c03030", "radius": 0.05},
  {"action": "keyframe", "name": "Head", "frame": 1},
  {"action": "keyframe", "name": "Head", "frame": 30, "location": [0, 0, 2], "interpolation": "bounce"},
  {"action": "anim_editor", "editor": "graph"},
  {"action": "theme", "theme": "Midnight"}
]}
```

Rigging from an AI: `create` with `"type": "armature"` takes `"preset": "human"` or a `bones` list (`name`, `head`, `tail`, `parent`, `connected`, `roll`). Bone rotations are Euler XYZ degrees in each bone's own space (Y runs along the bone):

```json
{"commands": [
  {"action": "create", "type": "armature", "name": "Rig", "preset": "human"},
  {"action": "create", "type": "cylinder", "name": "Arm", "location": [0.5, 0, 1.45], "rotation": [0, 90, 0], "scale": [0.07, 0.07, 0.4]},
  {"action": "sculpt_detail", "name": "Arm", "levels": 2},
  {"action": "parent", "names": ["Arm"], "armature": "Rig"},
  {"action": "pose", "name": "Rig", "reset": true, "keyframe": 1},
  {"action": "pose", "name": "Rig", "bones": {"upper_arm.L": {"rotation": [60, 0, 0]}, "forearm.L": {"rotation": [0, 0, 70]}}, "keyframe": 24, "interpolation": "ease_in_out"}
]}
```

Physics testing from an AI: build a scene, run it for a few seconds, read back the results, then take a screenshot:

```json
{"commands": [
  {"action": "add_part", "part": "platform", "location": [0, 0, 1]},
  {"action": "add_part", "part": "jelly_cube", "location": [0, 0, 3], "squishiness": 0.8, "trail_fx": "sparkles"},
  {"action": "create", "type": "uv_sphere", "name": "Rock", "location": [0.2, 0, 5], "scale": 0.3, "physics": {"bounciness": 0.7, "impact_fx": "sparks", "sound": "clink"}},
  {"action": "simulate", "op": "step", "seconds": 2.5}
]}
```

`simulate` returns each body's location, velocity and whether it is resting, plus recent impacts and anything that exploded. `{"action": "simulate", "op": "stop"}` resets the scene.

An agent can also make and test a whole game:

```json
{"action": "new_game"}
{"action": "add_game_part", "part": "coin", "location": [4, 0, 2]}
{"action": "behavior", "name": "Cube", "type": "mover", "offset": [0, 4, 0], "period": 3}
{"action": "script", "name": "Cube", "template": "Spinner"}
{"action": "game", "op": "step", "seconds": 2, "move": [0, 1], "jump": true}
{"action": "team", "op": "host"}
```

**Controlling a phone from your computer:** in Preferences, turn on *Allow other devices on Wi-Fi*. The server then listens on the phone's Wi-Fi address and requires the token shown on screen, either as `?token=…` in the URL or as an `Authorization: Bearer …` header. The Preferences screen shows the full endpoint to copy. Without that option the server only accepts connections from the device itself. Requests from web pages (any `Origin` other than localhost) are always refused.

Environment variables: `NEXUS_MCP_PORT` changes the port, `NEXUS_MCP=0` turns the server off at startup, `NEXUS_MCP=lan` starts it in Wi-Fi mode, and `NEXUS_DOCS` changes the documents folder.

## Internet play (relay server)

The app uses the Cloudflare Worker in `relay-worker/` (`nexusworks-relay`, one Durable Object per game room, free plan is fine). It's deployed by the **Deploy multiplayer relay** workflow once the repository has a `CLOUDFLARE_API_TOKEN` secret (Cloudflare → My Profile → API Tokens → Create Token → *Edit Cloudflare Workers*), or by hand with `npx wrangler deploy` in that folder. To use a different relay, put its address in Multiplayer → More options → Relay.

The older TCP relay below still works (put `your-server:9881` in that Relay field):

On the same Wi-Fi nothing extra is needed. To play over the internet, run the relay on any server with a public address (a small VPS is fine) and open TCP port 9881:

```sh
cd relay
cargo run --release            # or: docker build -t nexus-relay . && docker run -p 9881:9881 nexus-relay
```

Then in NexusWorks: **Team → Relay** = `your-server:9881`, **Host via Relay (Internet)**, and send the invite code (`ROOM@your-server:9881`) to your friends, for example with **Post invite to Discord**. The relay only forwards data between the players of a room; the scene lives on the host's device. Port-forwarding TCP 9880 on the host's router also works without a relay.

## Discord login (accounts)

The relay server also runs the "Log in with Discord" service. Discord only gives accounts to a server that holds your Discord app's secret, so this can't live inside the app.

1. Go to <https://discord.com/developers/applications> → **New Application** (name it e.g. *NexusWorks*).
2. **OAuth2** page: copy the **Client ID**, reset and copy the **Client Secret**, and under **Redirects** add `https://YOUR-SERVER/auth/callback`.
3. Run the relay with these settings:

```sh
cd relay
DISCORD_CLIENT_ID=123456789 DISCORD_CLIENT_SECRET=xxxx PUBLIC_URL=https://YOUR-SERVER cargo run --release
# or with Docker:
docker run -p 9881:9881 -p 9882:9882 -v nexus-data:/data \
  -e DISCORD_CLIENT_ID=123456789 -e DISCORD_CLIENT_SECRET=xxxx -e PUBLIC_URL=https://YOUR-SERVER nexus-relay
```

The login service listens on port 9882 (`HTTP_PORT`). Put HTTPS in front of it, for example with [Caddy](https://caddyserver.com): `caddy reverse-proxy --from YOUR-SERVER --to localhost:9882`. `PUBLIC_URL` is the address people reach it at, the same one you added as a Redirect. The relay signs logins with a key it keeps in `nexus-relay-key.pk8` (`NEXUS_KEY_FILE`); keep that file so logins survive restarts.

In the app: **Team → Login server** = `https://YOUR-SERVER` (left blank, it uses your relay's address on port 9882), then **Log in with Discord**. Logins are signed by the server, so a host checks who joined without asking the server, and a player can't pretend to be someone else's Discord account. Only your Discord ID, display name and avatar are used (the `identify` scope); the app never sees your Discord password or email.

## Downloads (Windows, APK & IPA)

Each push runs [`.github/workflows/build.yml`](.github/workflows/build.yml). It builds:

* `NexusWorks-Windows-x64.exe`: portable Windows x64 executable.
* `NexusWorks.apk`: Android 5.0+ (arm64-v8a, armeabi-v7a, x86_64), signed with a debug key so it can be sideloaded.
* `NexusWorks.ipa`: iOS/iPadOS 13+, **unsigned**. Sign it with your Apple ID (Sideloadly, AltStore) or your developer certificate before installing.

You can download all three files from the repository's **Releases** page (pre-release `latest-<branch>`) or from the workflow run's artifacts.

## App icon

Everything comes from **`assets/logo.png`**. To change the icon, replace that file and run:

```sh
python3 scripts/gen_icons.py   # needs Pillow
```

This regenerates:

* the Android launcher icons (`android/res`, adaptive icon included),
* the iOS asset catalog (`ios/Assets.xcassets`),
* the in-app logo and the desktop window icon.

CI runs this script automatically.

## Building yourself

```sh
cargo run --release                 # desktop (Linux / macOS / Windows)
NEXUS_MOBILE=1 cargo run --release  # desktop window with phone-sized UI
./scripts/build_android.sh          # -> dist/NexusWorks.apk (needs Docker)
./scripts/build_ios.sh              # -> dist/NexusWorks.ipa (needs macOS + Xcode)
```

On Linux, sound needs the ALSA headers (`sudo apt install libasound2-dev`). The app still runs on a machine with no sound card.

## Project layout

| Path | What |
| --- | --- |
| `src/main.rs` | Window setup and main loop |
| `src/app.rs` | App state, actions, camera/navigation, picking, gizmos, 3D drawing |
| `src/panels.rs` | Blender-style UI: menus, header, toolbar, outliner, properties (incl. modifiers), timeline, splash, render view |
| `src/scene.rs` | Objects, keyframes and interpolation, painted textures, serialisation |
| `src/mesh.rs` | Mesh data, primitives, edit operators, modifiers (Catmull-Clark etc.) |
| `src/edit.rs` | Edit Mode: selection, picking, operators, overlay drawing |
| `src/sculpt.rs` | Modes, Sculpt brushes, Texture Paint (image textures, UV atlas), Tool properties |
| `src/anim.rs` | Dope Sheet and Graph Editor |
| `src/rig.rs` | Armatures, bones, Edit/Pose Mode, automatic weights and skinning, Bone properties |
| `src/physics.rs` | Physics playtest: shape-matching rigid and squishy bodies, collisions, grab and throw, explosions |
| `src/physics_ui.rs` | Properties → Physics tab |
| `src/fx.rs`, `src/sfx.rs` | Particle VFX, and sound effects synthesised at startup |
| `src/game.rs`, `src/game_ui.rs` | Game maker: Play mode, player controller, behaviours, HUD, Game tab, script editor, obby template |
| `src/script.rs` | Rhai scripting API and templates |
| `src/net.rs`, `src/team_ui.rs` | Team Create and multiplayer (LAN and relay), chat, Discord webhooks, Team window |
| `src/account.rs` | Log in with Discord: login flow, token checks, avatars, opening the browser on each platform |
| `src/mcp_game.rs` | MCP `behavior`, `script`, `game`, `add_game_part`, `new_game`, `team` and `discord` actions |
| `relay/` | `nexus-relay`, the room relay server for internet play (with a Dockerfile) |
| `src/mcp_physics.rs` | MCP `physics`, `add_part`, `simulate` and `play_sound` actions |
| `src/clip.rs` | System clipboard (including iOS) |
| `src/pathtrace.rs` | Nexus Path Tracer (BVH, progressive multi-threaded rendering) |
| `src/files.rs` | `.nexus` save/open, OBJ export, file browser, preferences screen |
| `src/mcp.rs` | Built-in MCP server and its tools |
| `tools/nexusworks-mcp/` | Optional stdio ⇄ HTTP bridge for stdio-only MCP clients |
| `src/gfx.rs` | Themes, text, rounded shapes and vector icons |
| `assets/` | Logo, UI font (DejaVu Sans, see its licence file) |
| `android/`, `ios/` | Platform icons and the iOS `Info.plist` |

## Download website

`site/` is a static downloads page (Android APK, iPhone/iPad IPA, Windows EXE) with
install steps; it highlights the visitor's own device. `.github/workflows/pages.yml`
publishes it to GitHub Pages after each build on `main`, copying the files from the
`latest-main` release into `site/downloads/` with an `info.json` (version, sizes, date).
Turn it on once in **Settings → Pages → Source: GitHub Actions**.
