//! Built-in MCP (Model Context Protocol) server so AI agents can drive Zalinius.
//!
//! Transport: MCP "Streamable HTTP" (JSON responses) at `http://127.0.0.1:9876/mcp`.
//! A background thread accepts connections and forwards each JSON-RPC message to
//! the main loop, which runs it against the live scene and replies.

use crate::app::*;
use crate::mesh::{self, MeshData, ModSlot, Modifier};
use crate::scene::*;
use crate::anim::AnimView;
use crate::sculpt::{Mode, PaintBrush, SculptBrush};
use macroquad::prelude::*;
use serde_json::{json, Map, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

pub const DEFAULT_PORT: u16 = 9876;
const PROTOCOLS: [&str; 4] = ["2025-06-18", "2025-03-26", "2024-11-05", "2025-11-25"];

pub struct Request {
    pub msg: Value,
    pub reply: Sender<Value>,
}

pub struct McpServer {
    pub port: u16,
    pub lan: bool,
    pub token: String,
    pub error: Option<String>,
    pub rx: Option<Receiver<Request>>,
    stop: Arc<AtomicBool>,
}

impl Drop for McpServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn make_token() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
    let mut x = t ^ (std::process::id() as u64).rotate_left(32) ^ (&t as *const u64 as u64);
    let mut s = String::new();
    for _ in 0..16 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        s.push(b"abcdefghjkmnpqrstuvwxyz23456789"[(x % 31) as usize] as char);
    }
    s
}

/// This device's address on the local network (no packets are sent).
pub fn lan_ip() -> Option<String> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.168.255.255:9").or_else(|_| s.connect("10.255.255.255:9")).ok()?;
    let ip = s.local_addr().ok()?.ip();
    if ip.is_unspecified() {
        None
    } else {
        Some(ip.to_string())
    }
}

impl McpServer {
    pub fn start(lan: bool) -> McpServer {
        let port = std::env::var("NEXUS_MCP_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(DEFAULT_PORT);
        let stop = Arc::new(AtomicBool::new(false));
        let token = make_token();
        let addr = if lan { format!("0.0.0.0:{port}") } else { format!("127.0.0.1:{port}") };
        // A previous server may still be releasing the port: retry briefly.
        let mut tries = 0;
        let listener = loop {
            match TcpListener::bind(&addr) {
                Ok(l) => break l,
                Err(_) if tries < 20 => {
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(30));
                }
                Err(e) => return McpServer { port, lan, token, error: Some(format!("port {port}: {e}")), rx: None, stop },
            }
        };
        let _ = listener.set_nonblocking(true);
        let (tx, rx) = channel::<Request>();
        let st = stop.clone();
        let tok = if lan { Some(token.clone()) } else { None };
        std::thread::spawn(move || {
            while !st.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let tx = tx.clone();
                        let tok = tok.clone();
                        std::thread::spawn(move || {
                            let _ = handle_conn(stream, tx, tok);
                        });
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(25)),
                }
            }
        });
        McpServer { port, lan, token, error: None, rx: Some(rx), stop }
    }

    pub fn url(&self) -> String {
        let host = if self.lan { lan_ip().unwrap_or_else(|| "0.0.0.0".into()) } else { "127.0.0.1".into() };
        format!("http://{host}:{}/mcp", self.port)
    }
}

fn respond(s: &mut TcpStream, code: u16, reason: &str, ctype: &str, body: &[u8], extra: &str) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n",
        body.len()
    );
    s.write_all(head.as_bytes())?;
    s.write_all(body)?;
    s.flush()
}

fn rpc_error(id: Value, code: i64, msg: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": msg}})
}

fn handle_conn(stream: TcpStream, tx: Sender<Request>, token: Option<String>) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    let mut out = stream.try_clone()?;
    let mut rd = BufReader::new(stream);
    let mut line = String::new();
    rd.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("/").to_string();
    let mut len = 0usize;
    let mut origin = None;
    let mut auth = None;
    loop {
        let mut h = String::new();
        if rd.read_line(&mut h)? == 0 || h == "\r\n" || h == "\n" {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            let v = v.trim().to_string();
            match k.trim().to_ascii_lowercase().as_str() {
                "content-length" => len = v.parse().unwrap_or(0),
                "origin" => origin = Some(v),
                "authorization" => auth = Some(v),
                _ => {}
            }
        }
    }
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    // Browsers must not be able to drive the app from arbitrary web pages (DNS rebinding).
    if let Some(o) = &origin {
        let ok = ["http://localhost", "http://127.0.0.1", "https://localhost", "https://127.0.0.1"].iter().any(|p| o.starts_with(p));
        if !ok {
            return respond(&mut out, 403, "Forbidden", "text/plain", b"origin not allowed", "");
        }
    }
    if let Some(t) = &token {
        let q_ok = query.split('&').any(|kv| kv == format!("token={t}"));
        let h_ok = auth.as_deref() == Some(&format!("Bearer {t}"));
        if !q_ok && !h_ok {
            return respond(&mut out, 401, "Unauthorized", "text/plain", b"missing or wrong token", "");
        }
    }
    match (method.as_str(), path) {
        ("POST", "/mcp") | ("POST", "/") => {}
        ("GET", "/") => return respond(&mut out, 200, "OK", "text/plain", b"Zalinius MCP server - POST JSON-RPC to /mcp\n", ""),
        ("GET", "/mcp") | ("DELETE", "/mcp") => return respond(&mut out, 405, "Method Not Allowed", "text/plain", b"", "Allow: POST\r\n"),
        ("OPTIONS", _) => return respond(&mut out, 204, "No Content", "text/plain", b"", ""),
        _ => return respond(&mut out, 404, "Not Found", "text/plain", b"not found", ""),
    }
    if len > 64 * 1024 * 1024 {
        return respond(&mut out, 413, "Payload Too Large", "text/plain", b"", "");
    }
    let mut body = vec![0u8; len];
    rd.read_exact(&mut body)?;
    let msg: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            let b = rpc_error(Value::Null, -32700, &format!("parse error: {e}")).to_string();
            return respond(&mut out, 400, "Bad Request", "application/json", b.as_bytes(), "");
        }
    };
    match dispatch(&msg, &tx) {
        Err(()) => respond(&mut out, 503, "Service Unavailable", "text/plain", b"app closing", ""),
        Ok(None) => respond(&mut out, 202, "Accepted", "text/plain", b"", ""),
        Ok(Some(body)) => respond(&mut out, 200, "OK", "application/json", body.as_bytes(), ""),
    }
}

/// Hands one JSON-RPC message (or batch) to the app and waits for the answers.
/// `Ok(None)`: only notifications, nothing to send back (HTTP 202).
pub fn dispatch(msg: &Value, tx: &Sender<Request>) -> Result<Option<String>, ()> {
    let msgs: Vec<Value> = match msg {
        Value::Array(a) => a.clone(),
        _ => vec![msg.clone()],
    };
    let mut replies = Vec::new();
    for m in msgs {
        let has_id = m.get("id").map_or(false, |i| !i.is_null()) && m.get("method").is_some();
        let (rtx, rrx) = channel();
        if tx.send(Request { msg: m.clone(), reply: rtx }).is_err() {
            return Err(());
        }
        if has_id {
            match rrx.recv_timeout(Duration::from_secs(120)) {
                Ok(v) => replies.push(v),
                Err(_) => replies.push(rpc_error(m.get("id").cloned().unwrap_or(Value::Null), -32603, "timed out waiting for the app (is it in the background?)")),
            }
        }
    }
    if replies.is_empty() {
        return Ok(None);
    }
    Ok(Some(if matches!(msg, Value::Array(_)) { Value::Array(replies).to_string() } else { replies.remove(0).to_string() }))
}

// ---------------------------------------------------------------- tool definitions

fn tools_list() -> Value {
    json!([
        {
            "name": "scene_inspect",
            "description": "Describe the Zalinius scene: every object (name, type, transform, material, light/camera settings, vertex/face counts, modifiers, keyframes), plus timeline, world, render settings, Edit Mode state and the current file. Pass name to inspect one object; include_mesh=true also returns its vertices and faces (object space, Z up). Parts of builds (scene_command build: furnished houses, rooms, furniture, trees, cars...) are summed up under groups; pass group to list one build's parts or full=true for all.",
            "inputSchema": {"type": "object", "properties": {
                "name": {"type": "string", "description": "Only this object"},
                "group": {"type": "string", "description": "Only the parts of this build group, e.g. House"},
                "full": {"type": "boolean", "description": "List every part of every build"},
                "include_mesh": {"type": "boolean", "description": "Include vertices/faces (needs name)"},
                "evaluated": {"type": "boolean", "description": "With include_mesh: mesh after modifiers"}
            }}
        },
        {
            "name": "scene_command",
            "description": format!("{COMMAND_HELP}{}", crate::uicreator_ui::UI_HELP),
            "inputSchema": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ACTIONS},
            }, "required": ["action"], "additionalProperties": true}
        },
        {
            "name": "scene_batch",
            "description": "Run several scene_command objects in order as ONE undo step. Commands that work are kept even if others fail; the result lists the failed ones (send only those again, fixed). atomic: true makes it all-or-nothing. Example: {\"commands\":[{\"action\":\"create\",\"type\":\"cube\",\"name\":\"Base\"},{\"action\":\"modifier\",\"name\":\"Base\",\"op\":\"add\",\"type\":\"subsurf\",\"levels\":2}]}",
            "inputSchema": {"type": "object", "properties": {
                "commands": {"type": "array", "items": {"type": "object"}}
            }, "required": ["commands"]}
        },
        {
            "name": "scene_screenshot",
            "description": "PNG screenshot of the Zalinius window (viewport and UI) as it looks right now. Use after changes to check your work. render_image=true instead returns the latest path-traced render.",
            "inputSchema": {"type": "object", "properties": {
                "max_width": {"type": "integer", "description": "Downscale to at most this width (default 1280)"},
                "render_image": {"type": "boolean"}
            }}
        }
    ])
}

const ACTIONS: &[&str] = &[
    "bone", "pose", "parent", "unparent", "physics", "add_part", "simulate", "play_sound",
    "create", "set", "transform", "material", "delete", "duplicate", "select", "mesh", "get_mesh", "modifier", "edit", "keyframe", "keyframe_edit", "timeline", "world", "view", "render",
    "render_status", "save", "open", "list_files", "export_obj", "new_scene", "clear_scene", "demo", "undo", "redo", "rename", "look_at", "shade", "visibility",
    "mode", "sculpt", "sculpt_detail", "paint", "texture", "anim_editor", "theme",
    "behavior", "script", "game", "add_game_part", "new_game", "team", "discord", "account", "place", "window",
    "build", "group", "guide", "rig", "sound", "sfx", "export_roblox", "import_image", "generate_mesh", "roblox_mesh", "import_model", "export_glb", "roblox_check", "ui", "video", "animator",
];

const COMMAND_HELP: &str = "Run one command in Zalinius (a Blender-like 3D editor; Z is up, units are metres, rotations are Euler XYZ degrees, colours are [r,g,b] 0-1 or \"#rrggbb\"). Objects are addressed by \"name\" (default: the active object). Build with the modeling tools (build, generate_mesh, custom_shape, shaped parts, edit, boolean, bevel/subsurf modifiers, surface textures), not piles of plain cubes and cylinders: call guide for the build rules. Actions:\n\
- build: what, location [x,y,z] (default: a free spot), yaw (degrees), name (group name), plus the build's params. ONE command makes a whole detailed, furnished model out of named parts. Use it first whenever the prompt names one of these, then add your own details: house (interior true by default: living room with sofa/TV/rug/lamp, bedroom with bed/wardrobe, kitchen with counter/sink/hob/fridge and dining table + chairs, ceiling lights; floors 1-5 with stairs; width, depth, wall_height, roof gable|flat|none, wall_color, roof_color, trim_color, floor_color), room (type living_room|bedroom|kitchen|dining|office|bathroom, width, depth: open cutaway room), furniture (table, chair, sofa, armchair, bed, nightstand, wardrobe, bookshelf, desk, office_chair, tv, counter, fridge, lamp, ceiling_light, rug, plant, toilet, bathtub, sink), outdoor (tree, pine, bush, rock, fence length, street_lamp, bench, car, crate, chest, sword, well, tower, castle, bridge length, obby count, shop), blocks (stack count/size/rainbow/twist, block_pyramid levels, brick_wall length/height). Returns the group name and its parts.\n\
- group: name (a build's group, e.g. \"House\"), op move (offset [x,y,z] or location [x,y,z] for its bottom centre)|rotate (yaw degrees, around its centre)|delete|duplicate (offset)|hide|show|color (color, part: only parts whose name contains this)|list. Parts are named Group/Room/Item/Part (\"House/Kitchen/Fridge/Body\") and can also be edited one by one.\n\
- guide: the full list of builds, shapes and building tips.\n\
- rig: operation create (name, location, yaw: a Roblox R6 character facing -Y. Parts: Torso, Head, Right Arm, Left Arm, Right Leg, Left Leg. Joints are named '<rig>/<Part>') | pose (rig, bone + rotation [x,y,z] degrees + offset, or bones {part: {rotation, offset}}; frame keys it, ease) | key (as pose, keyed at frame) | preset (preset T-Pose|Idle|Walk|Run|Jump|Wave|Dance|Sit|Punch, frame = start) | reset.\n\
- video: a reference video for animating (the Animator shows it in step with the timeline). operation load (url: a DIRECT .mp4/.mov/.gif link, or file in the documents folder) | status (seconds, frames, which timeline frames it covers) | sheet (count 4-16: the NEXT scene_screenshot shows that many evenly spaced frames of the video in a numbered grid, with their times returned here: watch the motion) | show (time in seconds, or frame = timeline frame: moves the playhead there; scene_screenshot then shows the video frame in its top-left corner beside the character) | remove. To trace a video: sheet + screenshot to see the motion, then for each key moment: show time, rig pose with frame = the returned timeline frame (rotations in degrees), screenshot to compare, adjust.\n\
- animator: operation open (rig) | close. Opens the Animator (pose & animate panel) so the user sees the animation.\n\
- create: type (plane|cube|circle|uv_sphere|ico_sphere|cylinder|cone|torus|grid|capsule|empty|light|camera, or a building shape: pyramid|wedge|stairs|tube|rounded_cube|arch|dome|prism), name, location, rotation, scale (number or [x,y,z]) or dimensions [x,y,z] (exact size in metres), plus any 'set' field. Shape options: sides (pyramid/prism/tube/cylinder/cone/sphere), radius_top (cylinder/cone taper, 0-1), steps (stairs), inner (tube hole / arch opening, 0-1), roundness (rounded_cube, 0-1). Primitives are 2 m across (radius 1) at scale 1; a wedge rises toward -X, stairs climb toward +X, a dome's flat base is at its origin. Returns the final name.\n\
- place: name, on (another object's name, or \"ground\") - sets the object down exactly on top of the other one, centred on it (keep_xy=true keeps its x/y), plus gap and offset [x,y,z]. Use it to stack parts (a roof on walls, a lamp on a table) without working out heights. scene_inspect gives each mesh's world bounds [[min],[max]] and dimensions for lining things up.\n\
- set / transform / material / rename / shade / visibility: name, location, rotation, scale, dimensions [x,y,z] (metres), delta (true = add to current transform), color, metallic, roughness, emission (glow strength), power (light watts), radius (light size, soft shadows), lens (camera mm), smooth (bool), visible (bool), new_name.\n\
- look_at: name, target [x,y,z] - point a camera (or any object) at a location.\n\
- delete: name or names[]. duplicate: name, new_name, offset [x,y,z].\n\
- parent: name or names[], parent (object name; null or unparent action to clear). Children keep their place and then move, turn and scale with the parent, also when it is animated; their keyframes are relative to the parent. An armature parent binds meshes to its bones with automatic weights (object: true parents to the armature object instead). Any create/set also takes parent, and relative: true makes location/rotation/scale relative to the parent.\n\
- select: names[] (mode set|add|remove), all (bool), none (bool), active.\n\
- mesh: name, vertices [[x,y,z]...], faces [[i,j,k,...]...], edges [[i,j]...], location/rotation/scale, smooth. Creates a mesh object or replaces an existing object's mesh. get_mesh: name, evaluated.\n\
- modifier: name, op (add|set|remove|apply|clear|move_up), type (subsurf|mirror|array|solidify|smooth|twist|displace|taper|inflate|decimate) for add, index for set/remove/apply/move_up (default last), enabled, and parameters: levels (subsurf; capped so a mesh stays fast, phones get fewer faces); x,y,z (bool); count, offset [x,y,z]; thickness; factor, repeat (smooth); angle (twist, degrees); strength, scale, seed (displace: noise bumps); factor, axis 0|1|2 (taper, factor 0 = point at the top); amount (inflate); ratio 0-1 (decimate: fewer vertices).\n\
- edit: Blender-style mesh editing on one object. name, op (extrude|subdivide|delete|delete_faces|merge|fill|flip|transform| inset (amount=thickness; inset_individual) | bevel (amount=width; select the edges' vertices) | loop_cut (cuts; select one edge = 2 vertices) | bridge (two open edge loops) | spin (amount=angle degrees, steps, center [x,y,z] object space, axis; select a profile of edges: lathe vases, wheels, bottles) | poke | duplicate | separate (selected faces become a new object) | merge_by_distance (distance) | dissolve_faces | dissolve_verts | triangulate | tris_to_quads | recalc_normals | smooth (factor, repeat) | randomize (amount) | select_linked | select_loop | select_more | select_less), e.g. windows: select a wall's face, inset 0.1, extrude + move inward. Rounded boxes: bevel all edges 0.05. select (\"all\" | [vertex indices] | {\"faces\":[...]} | {\"normal\":[x,y,z],\"threshold\":0.9} | {\"verts\":[...]}), then optional move [x,y,z] / scale (number or [x,y,z]) / rotate [x,y,z] degrees applied to the resulting selection (object space). Extrude + move pulls faces out.\n\
- keyframe: name or names[] (armatures also key their whole pose), frame (default current), location/rotation/scale (keyed at that frame), interpolation (bezier|linear|constant|ease_in|ease_out|back|bounce|elastic: how it moves on to the next key), clear (bool). Repeat at other frames to animate.\n\
- keyframe_edit: name or names[], frames [..] (default all keys), op list|delete|interpolation (with interpolation)|move (with offset frames)|set (channel \"location.z\" etc. + value). Returns every key with its values.\n\
- anim_editor: editor timeline|dope_sheet|graph - switches the bottom editor (and to the Animation workspace if it is small).\n\
- mode: mode object|edit|sculpt|paint|pose (pose and edit bones for armatures), name - switch the UI's interaction mode for an object.\n\
- sculpt: name, brush draw|inflate|smooth|grab|flatten|pinch, points [[x,y,z],...] world space (a stroke; points are snapped onto the surface toward the mesh centre and resampled), radius (world, default 12% of object size), strength 0-1, invert (bool: dig/deflate/sharpen), symmetry (bool, mirror across local X), repeat (n passes), move [x,y,z] (grab only). Sculpting needs many vertices: run sculpt_detail first.\n\
- sculpt_detail: name, levels (1-3) - Catmull-Clark subdivide the mesh itself for more sculpt detail.\n\
- paint: name, points [[x,y,z],...] world space, color, radius (world), strength 0-1, brush draw|soften|erase|fill (fill paints the whole texture). Creates an image texture on first use; it shows in Solid/Material views, renders and saved files.\n\
- generate_mesh: one-piece model with colours baked in (a single Roblox MeshPart). type: rock|crystal|tree|pine|bush|mushroom|sword|axe|terrain|island|cloud|gem|vase|barrel|coin|heart|star, seed (new seed = new variation), detail 1-5, size (m = studs), color, color2, name, location, rotation, scale.\n\
- roblox_mesh: make Roblox-ready meshes from anything. op export (default: writes .obj + .mtl + .png texture to Documents/roblox_meshes, reduced to max_triangles, default 20000 = Roblox's limit) | join (replace the parts with one mesh object in the scene) | info (triangle count). Pick objects with names [..] (objects or groups), group, or the selection (default: selected, else every mesh). file = output name. Use it to turn a build (house, car, castle) into one MeshPart for Studio's 3D Importer.\n\
- import_model: bring in a model file. file (a path, or a name in the documents/Download folder) or url (a direct link). Reads Roblox .rbxm / .rbxmx (Parts, WedgeParts, CornerWedges, balls, cylinders, Models become name groups; MeshParts/Unions come in as blocks), glTF .glb / .gltf (meshes, colours, base-colour textures) and .obj. The import is selected and placed beside the scene.\n\
- export_glb: name, selected (true = only selected objects). Writes a .glb (Y up, textures embedded) for Blender, Roblox Studio's 3D Importer, Sketchfab and game engines.\n\
- roblox_check: lists what may go wrong in Roblox Studio (part count, tiny or huge parts, dense meshes, unanchored parts, names) with fixes.\n\
- boolean: target (name), cutters [names], op difference (default: cut holes: doors, windows, sockets) | union | intersect, keep_cutters (default false: hidden). The cutters must overlap the target; closed meshes work best.
- join_objects: target, objects [names]: one mesh object. set_origin: objects [names], to geometry|bottom|cursor|geometry_to_origin. apply_transform: objects [names], location/rotation/scale booleans (bakes them into the mesh). cursor: location [x,y,z] or to selected|selection_to_cursor|origin (the 3D cursor; spin turns around it in Edit Mode).
- modifiers also include bevel (width, angle), wireframe (thickness), weld (distance), triangulate.
- import_image: put a real picture in the scene. url (a DIRECT image link: search Google Images / the web yourself, then pass the image's own address ending in .jpg/.png/.webp, not the search page), or file (a picture in the documents folder), or data (data:image/png;base64,...). role plane (default: a standing picture/poster/sign/decal sized to the picture; size = longest side in m, location, rotation) | reference (a big board behind the model to build over: a blueprint, a car's side view, a character sheet) | texture (on: object name; projection front|box|wrap|top) | extrude (the picture's shape cut out as a thick coloured 3D mesh: logos, signs, emblems, pixel art; picture on a plain or transparent background; depth, detail 1-5) | heightmap (terrain/relief, brighter = higher; size, height, detail 1-5). Downloads in the background: take a screenshot a moment later. Use it for logos, signs, paintings, posters, game thumbnails, references to copy shapes from.\n\
- texture: name, op create|clear (blank in the object colour; optional color, size 128-4096)|remove|save (PNG in Documents/textures).\n\
- create type armature: preset (human = 1.8 m biped with hips/spine/chest/neck/head, shoulder/upper_arm/forearm/hand/thigh/shin/foot .L/.R) or bones [{name, head [x,y,z], tail [x,y,z], parent (name), connected (bool), roll}] in armature space (parents listed before children). Bones point from head to tail; their local Y axis runs along the bone.\n\
- bone: name (armature), op list|add|set|remove, bone (bone name), new_name, head, tail, roll, parent (name or null), connected, deform. add: bone name + head/tail (or extrude_from: parent bone name and tail).\n\
- pose: name (armature), bones {\"bone name\": {rotation [x,y,z] degrees (bone-local, X bends a Z-up bone forward/back), location, scale}} (or bone + rotation/location/scale), delta (bool, add to current), reset (true = rest pose; or list of bones), keyframe (frame number: also insert a keyframe there). Returns posed bone tips in world space.\n\
- parent: name or names[] (meshes), armature - binds meshes to the armature with automatic weights (do it in the rest pose); clear=true or action unparent removes the binding. Bound meshes then follow the pose; move the armature object to move the whole character.\n\
- add_part: part (part|ball|jelly_cube|squishy_ball|metal_crate|bomb|fireball|platform|ramp), name, location, rotation, scale, plus any physics field. Ready-made physics objects with nice effects (platform and ramp are anchored).\n\
- physics: name or names[], preset (part|ball|jelly|squishy_ball|metal|bomb|fireball|anchored), anchored (bool; unanchored parts fall), body (rigid|squishy), collision (auto|box|sphere), mass (kg), bounciness 0-1, friction 0-1.5, squishiness 0-1 (squishy bodies), gravity_scale, velocity [x,y,z] m/s and spin [x,y,z] deg/s at start, impact_fx (none|dust|sparks|confetti|stars|splash|explosion), trail_fx (none|fire|smoke|sparkles|bubbles|rainbow), sound (none|boing|thud|clink|pop|splat|squish|boom), explode (bool: blows up on a hard hit, pushing parts away), remove (bool). world {gravity, floor (ground plane at z=0), speed, sound, volume, vfx}. Meshes without physics are solid anchored colliders.\n\
- simulate: op play|stop|pause|resume|step|status, seconds (step: run the playtest that long instantly, then pause so a screenshot shows the result), keep_playing. Returns every moving body (location, velocity, resting), recent impacts, removed (exploded/fallen) objects. stop puts everything back where it started. The user can also press F5 / the green Play button and drag parts to throw them.\n\
- play_sound: sound (boing|thud|clink|pop|splat|squish|boom), volume. Plays once, now.\n\
- export_roblox: type scene (default: every visible object as Parts; other meshes as WedgePart triangles; R6 rigs as real characters with Humanoid, Motor6Ds and their animation) | rig | animation (KeyframeSequence) | lua (animation as a Studio command-bar script) | obj, format rbxm (default) | rbxmx | rbxl | rbxlx, name (file name), rig. Saves into the documents folder; open in Roblox Studio with Insert from File.\n\
- sfx: a sound on the timeline that plays when playback reaches frame. preset (Jump|Coin|Laser|Explosion|Hit|Punch|Powerup|Whoosh|Click|Footstep|Magic|Heal|Hurt|Death|Sword|Bell|Blip|Error|Win|Splash|Rumble|Wind|Engine|Thunder) or layers [{wave sine|square|saw|triangle|noise, f0, f1, dur, vol, t0, attack, decay, filter{type,freq,f1,q}, vibrato{rate,depth}, arp[semitones], arp_rate}], frame, volume, pitch, loop, name, location, parent. Same name again edits it.\n\
- window: name (multiplayer|ai|preferences|local_mcp|start|close) - shows that window to the person using the app.\n\
- theme: theme (Blender Dark|Blender Light|Midnight|Nexus|Forest|High Contrast, or index 0-5). Without theme it lists them.\n\
GAME MAKER:\n\
- behavior: name, op (add|set|remove|list), type (spawn|checkpoint|coin|kill|goal|jump_pad|speed_pad|teleport|spin|bob|mover|enemy|emitter|touch_sound|ghost|label|script) plus its fields (points, power, boost, seconds, target, speed [x,y,z] deg/s, height, period, offset [x,y,z], range, effect, size, rate, sound, text, code), index.\n\
- script: name, code (Rhai: fn start(), fn update(dt), fn touched(player), fn collected(player); this.pos/rot/scale/color/visible, find(name), spawn_part(what,pos), message(text), sound, vfx, explode, end_game) or template; check_only. No code = returns the scripts.\n\
- add_game_part: part (spawn point|coin|kill brick|jump pad|speed pad|checkpoint|goal|moving platform|spinner|enemy|teleporter|campfire|torch|fountain|portal|sign), name, location, rotation, scale.\n\
- game: op (play|stop|restart|step|status), seconds, move [right,forward] (-1..1), jump (bool), settings {title, camera (third|first|top|scene), walk_speed, jump_height, player_gravity, respawn_height, time_limit, score_to_win, start_message, win_message, show_names, max_players}. step plays the game headless and returns player positions, scores and the log.\n\
- new_game: loads the 'Lava Obby' starter game.\n\
- team: op (host|join|leave|chat|status), relay (host:port for internet play), code (invite), text, player_name. Team Create: everyone edits the same scene live.\n\
- discord: text (default: the session invite), webhook (a channel webhook URL).\n\
- account: op (status|login|logout|cancel), server (login server URL; blank = the relay on port 9882), require_login (bool: only players logged in with Discord can join this device's sessions). login returns login_url and opens the browser; the player approves on Discord.\n\
- timeline: frame, start, end, fps, play (bool).\n\
- world: color, strength.\n\
- view: preset (front|back|right|left|top|bottom|camera|perspective|orthographic|frame_all|frame_selected|align_camera), shading (wire|solid|material), workspace (layout|modeling|shading|animation), editor (timeline|dope_sheet|graph), theme, edit_mode (bool), name (for edit_mode).\n\
- render: engine (path|raster), samples, bounces, percent, resolution [w,h], show (bool, default true). Path renders run in the background and auto-save a PNG; poll render_status (include_image=true returns it).\n\
- save: name. open: name. list_files. export_obj: name. new_scene. clear_scene. demo. undo. redo.";

// ---------------------------------------------------------------- value helpers

pub(crate) fn num(v: &Value) -> Option<f32> {
    v.as_f64().map(|f| f as f32)
}

fn vec3_of(v: &Value) -> Result<Vec3, String> {
    if let Some(f) = num(v) {
        return Ok(Vec3::splat(f));
    }
    let a = v.as_array().ok_or("expected [x,y,z]")?;
    if a.len() != 3 {
        return Err("expected 3 numbers".into());
    }
    let g = |i: usize| num(&a[i]).ok_or_else(|| "expected numbers".to_string());
    Ok(vec3(g(0)?, g(1)?, g(2)?))
}

pub(crate) fn color_of(v: &Value) -> Result<Color, String> {
    if let Some(s) = v.as_str() {
        let h = s.trim_start_matches('#');
        let n = u32::from_str_radix(h, 16).map_err(|_| format!("bad colour {s}"))?;
        return match h.len() {
            6 => Ok(crate::gfx::hex(n)),
            3 => {
                let (r, g, b) = ((n >> 8) & 15, (n >> 4) & 15, n & 15);
                Ok(Color::new(r as f32 / 15.0, g as f32 / 15.0, b as f32 / 15.0, 1.0))
            }
            _ => Err(format!("bad colour {s}")),
        };
    }
    let a = v.as_array().ok_or("colour must be [r,g,b] or \"#rrggbb\"")?;
    if a.len() < 3 {
        return Err("colour needs 3 components".into());
    }
    let mut c = [1.0f32; 4];
    for (i, x) in a.iter().take(4).enumerate() {
        c[i] = num(x).ok_or("colour components must be numbers")?;
    }
    // Accept 0-255 values too.
    if c[..3].iter().any(|x| *x > 1.0) {
        for x in &mut c[..3] {
            *x /= 255.0;
        }
    }
    Ok(Color::new(c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0), 1.0))
}

fn hex_of(c: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", (c.r * 255.0).round() as u8, (c.g * 255.0).round() as u8, (c.b * 255.0).round() as u8)
}

fn v3j(v: Vec3) -> Value {
    let r = |x: f32| (x as f64 * 10000.0).round() / 10000.0;
    json!([r(v.x), r(v.y), r(v.z)])
}

pub(crate) fn str_arg<'a>(c: &'a Value, k: &str) -> Option<&'a str> {
    c.get(k).and_then(|v| v.as_str())
}

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Plane => "plane",
        Kind::Cube => "cube",
        Kind::Circle => "circle",
        Kind::UvSphere => "uv_sphere",
        Kind::IcoSphere => "ico_sphere",
        Kind::Cylinder => "cylinder",
        Kind::Cone => "cone",
        Kind::Torus => "torus",
        Kind::Grid => "grid",
        Kind::Capsule => "capsule",
        Kind::Mesh => "mesh",
        Kind::Empty => "empty",
        Kind::Light => "light",
        Kind::Camera => "camera",
        Kind::Armature => "armature",
    }
}

fn parse_kind(s: &str) -> Option<Kind> {
    let n = s.to_ascii_lowercase().replace(['_', '-'], " ");
    Kind::from_name(&n).or_else(|| match n.as_str() {
        "uv sphere" | "sphere" | "uvsphere" => Some(Kind::UvSphere),
        "ico sphere" | "icosphere" => Some(Kind::IcoSphere),
        "point light" | "lamp" => Some(Kind::Light),
        _ => Kind::PRIMITIVES.iter().copied().find(|k| kind_name(*k).replace('_', " ") == n || k.label().to_ascii_lowercase() == n),
    })
}

fn modifier_kind(s: &str) -> Option<Modifier> {
    let n = s.to_ascii_lowercase().replace(['_', '-'], " ");
    Modifier::default_of(&n)
}

/// Overlays user parameters on a modifier via its serde representation.
fn merge_modifier(m: &Modifier, c: &Value) -> Result<Modifier, String> {
    let mut v = serde_json::to_value(m).map_err(|e| e.to_string())?;
    let obj = v.as_object_mut().unwrap();
    let keys: Vec<String> = obj.keys().filter(|k| *k != "type").cloned().collect();
    let params = c.get("params").unwrap_or(c);
    for k in keys {
        if let Some(nv) = params.get(&k) {
            obj.insert(k, nv.clone());
        }
    }
    serde_json::from_value(v).map_err(|e| format!("bad modifier parameters: {e}"))
}

pub fn look_rotation(from: Vec3, to: Vec3) -> Option<Vec3> {
    let fwd = (to - from).normalize_or_zero();
    if fwd == Vec3::ZERO {
        return None;
    }
    let world_up = if fwd.cross(Vec3::Z).length_squared() < 1e-6 { Vec3::Y } else { Vec3::Z };
    let right = fwd.cross(world_up).normalize();
    let up = right.cross(fwd);
    let q = Quat::from_mat3(&Mat3::from_cols(right, up, -fwd));
    let (z, y, x) = q.to_euler(EulerRot::ZYX);
    Some(vec3(x.to_degrees(), y.to_degrees(), z.to_degrees()))
}

// ---------------------------------------------------------------- app side

impl App {
    pub fn start_mcp(&mut self, lan: bool) {
        self.mcp = None;
        let s = McpServer::start(lan);
        if let Some(e) = &s.error {
            self.toast(format!("MCP server: {e}"));
        }
        self.mcp = Some(s);
    }

    pub fn stop_mcp(&mut self) {
        self.mcp = None;
    }

    pub fn mcp_url(&self) -> String {
        match &self.mcp {
            Some(m) => {
                let u = m.url();
                if m.lan {
                    format!("{u}?token={}", m.token)
                } else {
                    u
                }
            }
            None => format!("http://127.0.0.1:{DEFAULT_PORT}/mcp (off)"),
        }
    }

    /// Handles queued MCP requests (called once per frame, before drawing).
    pub fn mcp_poll(&mut self) {
        let mut reqs = Vec::new();
        let (new_s, dirty) = {
            let mut sh = self.hosted.shared.lock().unwrap();
            sh.last_frame = Some(std::time::Instant::now());
            (sh.new_session.take(), std::mem::take(&mut sh.snapshot_dirty))
        };
        if let Some(s) = new_s {
            self.hosted.session = s;
            self.save_prefs();
        }
        for rx in [self.mcp.as_ref().and_then(|m| m.rx.as_ref()), self.hosted.rx.as_ref()].into_iter().flatten() {
            while let Ok(r) = rx.try_recv() {
                reqs.push(r);
                if reqs.len() > 64 {
                    break;
                }
            }
        }
        for r in reqs {
            let id = r.msg.get("id").cloned().unwrap_or(Value::Null);
            let method = r.msg.get("method").and_then(|m| m.as_str()).unwrap_or("").to_string();
            let params = r.msg.get("params").cloned().unwrap_or(Value::Null);
            let result: Result<Value, (i64, String)> = match method.as_str() {
                "initialize" => {
                    let want = params.get("protocolVersion").and_then(|v| v.as_str()).unwrap_or(PROTOCOLS[0]);
                    let ver = if PROTOCOLS.contains(&want) { want } else { PROTOCOLS[0] };
                    Ok(json!({
                        "protocolVersion": ver,
                        "capabilities": {"tools": {"listChanged": false}},
                        "serverInfo": {"name": "nexusworks", "title": "Zalinius", "version": env!("CARGO_PKG_VERSION")},
                        "instructions": "Zalinius is a Blender-like 3D editor and game maker. Call scene_inspect first, change the scene with scene_command / scene_batch (many commands at once, one undo step; every tool call costs seconds, so put whole builds in one scene_batch), and check results with scene_screenshot. Z is up, metres, rotations in degrees. For houses (with interiors), rooms, furniture, trees, cars, castles and more use the build action first (one command = a whole detailed model, see guide), then move whole builds with group. Size parts with dimensions and stack them with place. ".to_string() + crate::buildtips::RULES
                    }))
                }
                "ping" => Ok(json!({})),
                "tools/list" => Ok(json!({"tools": tools_list()})),
                "tools/call" => {
                    let name = params.get("name").and_then(|n| n.as_str()).unwrap_or("").to_string();
                    let args = params.get("arguments").cloned().unwrap_or(json!({}));
                    if self.modal == Modal::Splash && name != "scene_screenshot" {
                        self.modal = Modal::None;
                    }
                    if name == "scene_screenshot" && !args.get("render_image").and_then(|v| v.as_bool()).unwrap_or(false) {
                        let mw = args.get("max_width").and_then(|v| v.as_u64()).unwrap_or(1280).clamp(64, 4096) as u32;
                        // Answered at the end of this frame, once everything is drawn.
                        self.pending_shots.push((id.clone(), mw, r.reply));
                        continue;
                    }
                    Ok(match self.mcp_tool(&name, &args) {
                        Ok(v) => v,
                        Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
                    })
                }
                m if m.starts_with("notifications/") => continue,
                "resources/list" => Ok(json!({"resources": []})),
                "prompts/list" => Ok(json!({"prompts": []})),
                _ => Err((-32601, format!("method not found: {method}"))),
            };
            let reply = match result {
                Ok(v) => json!({"jsonrpc": "2.0", "id": id, "result": v}),
                Err((c, m)) => rpc_error(id, c, &m),
            };
            let _ = r.reply.send(reply);
        }
        if dirty && self.hosted.on {
            // Kept for answering the AI while the phone has the app in the background.
            if let Ok(v) = self.mcp_inspect(&json!({})) {
                self.hosted.shared.lock().unwrap().snapshot = Some(crate::rublender::inspect_to_rb(&v));
            }
        }
    }

    /// Draws the 3D view into an off-screen image. Reading the window back
    /// (get_screen_data) gives black pictures on phones, whose screen is not
    /// GL framebuffer 0, so screenshots render the scene again on their own.
    fn render_viewport_image(&self, max_w: u32) -> Image {
        let vp = self.lay.viewport;
        let dpi = screen_dpi_scale();
        let (vw, vh) = ((vp.w * dpi).max(64.0), (vp.h * dpi).max(64.0));
        let k = (max_w.clamp(64, 2048) as f32 / vw).min(1.0);
        let (w, h) = ((vw * k).round() as u32, (vh * k).round() as u32);
        // Needs its own depth buffer; drawn at up to twice the size, then scaled
        // down (smooth edges without multisampling, which phones can't read back).
        let ss = (2048.0 / w.max(h) as f32).min(2.0).max(1.0);
        let (w, h) = ((w as f32 * ss) as u32, (h as f32 * ss) as u32);
        let rt = render_target_ex(w, h, RenderTargetParams { sample_count: 1, depth: true });
        rt.texture.set_filter(FilterMode::Linear);
        let mut rv = self.main_render_view();
        rv.cam.render_target = Some(rt.clone());
        rv.cam.viewport = None;
        set_camera(&rv.cam);
        clear_background(if self.shading == crate::app::Shading::Material { self.world_color } else { crate::gfx::Theme::viewport() });
        // No overlays: the editor grid is drawn for the window's pixel size.
        self.draw_scene(&rv, self.shading, false);
        set_default_camera();
        unsafe { get_internal_gl().flush() };
        rt.texture.get_texture_data()
    }

    /// Answers pending screenshot requests with a picture of the 3D view.
    pub fn mcp_capture(&mut self) {
        if self.pending_shots.is_empty() {
            return;
        }
        let shots = std::mem::take(&mut self.pending_shots);
        let img = if self.game.is_none() { self.render_viewport_image(shots.iter().map(|s| s.1).max().unwrap_or(1280)) } else { get_screen_data() };
        let (w, h) = (img.width as u32, img.height as u32);
        // GL reads bottom-up: flip rows.
        let mut bytes = vec![0u8; img.bytes.len()];
        let row = w as usize * 4;
        for y in 0..h as usize {
            bytes[y * row..(y + 1) * row].copy_from_slice(&img.bytes[(h as usize - 1 - y) * row..(h as usize - y) * row]);
        }
        for px in bytes.chunks_mut(4) {
            px[3] = 255;
        }
        // Animating from a video: show the AI the reference too.
        let (w, h, bytes) = match image::RgbaImage::from_raw(w, h, bytes) {
            Some(mut im) if self.game.is_none() => {
                self.video_into_shot(&mut im);
                (im.width(), im.height(), im.into_raw())
            }
            Some(im) => (w, h, im.into_raw()),
            None => (w, h, Vec::new()),
        };
        for (id, mw, reply) in shots {
            let res = image::RgbaImage::from_raw(w, h, bytes.clone()).ok_or_else(|| "capture failed".to_string()).and_then(|im| {
                let mut dynimg = image::DynamicImage::ImageRgba8(im);
                if w > mw {
                    let nh = (h as f32 * mw as f32 / w as f32).round().max(1.0) as u32;
                    dynimg = dynimg.resize_exact(mw, nh, image::imageops::FilterType::Triangle);
                }
                let mut out = Vec::new();
                dynimg.write_to(&mut std::io::Cursor::new(&mut out), image::ImageOutputFormat::Png).map_err(|e| e.to_string())?;
                Ok(out)
            });
            let v = match res {
                Ok(png) => json!({"jsonrpc": "2.0", "id": id, "result": {"content": [
                    {"type": "image", "data": base64(&png), "mimeType": "image/png"},
                    {"type": "text", "text": format!("Screenshot {}x{} of the Zalinius 3D view.", w.min(mw), if w > mw { (h as f32 * mw as f32 / w as f32).round() as u32 } else { h })}
                ]}}),
                Err(e) => json!({"jsonrpc": "2.0", "id": id, "result": {"content": [{"type": "text", "text": e}], "isError": true}}),
            };
            let _ = reply.send(v);
        }
    }

    fn mcp_tool(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        let r = self.mcp_tool_run(name, args);
        self.ai_log_tool(name, args, &r);
        r
    }

    fn mcp_tool_run(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        let text = |v: Value| json!({"content": [{"type": "text", "text": v.to_string()}]});
        match name {
            "scene_inspect" => {
                let mut v = self.mcp_inspect(args)?;
                // Whole-scene answers are kept short (full: true gives everything).
                if args.get("name").is_none() && args.get("full").and_then(|b| b.as_bool()) != Some(true) {
                    crate::rublender::compact_scene(&mut v);
                }
                Ok(text(v))
            }
            "scene_command" => {
                let r = self.mcp_cmd(args, true);
                self.validate_modes();
                Ok(text(r?))
            }
            "scene_batch" => {
                let cmds = args.get("commands").and_then(|c| c.as_array()).ok_or("commands must be an array")?.clone();
                // Default: keep every command that works and report the ones that failed, so one
                // mistake never makes the AI resend (and wait for) the whole build again.
                // atomic: true restores the old all-or-nothing behaviour.
                let atomic = args.get("atomic").and_then(|v| v.as_bool()).unwrap_or(false);
                let snapshot = atomic.then(|| self.scene.clone());
                self.push_undo();
                let mut results = Vec::new();
                let mut failed = Vec::new();
                for (i, c) in cmds.iter().enumerate() {
                    match self.mcp_cmd(c, false) {
                        Ok(v) => results.push(v),
                        Err(e) => {
                            let act = str_arg(c, "action").unwrap_or("?").to_string();
                            if let Some(snap) = snapshot {
                                self.scene = snap;
                                self.undo.pop();
                                self.edit = None;
                                self.validate_modes();
                                return Err(format!("command {i} ({act}) failed: {e}. The whole batch was rolled back."));
                            }
                            self.edit = None;
                            failed.push(json!({"command": i, "action": act, "error": e}));
                            results.push(json!({"ok": false, "error": e}));
                        }
                    }
                }
                if failed.len() == cmds.len() && !cmds.is_empty() {
                    self.undo.pop();
                }
                self.validate_modes();
                let done = cmds.len() - failed.len();
                let mut out = json!({"ok": failed.is_empty(), "done": done, "results": results});
                if let Some(t) = crate::buildtips::primitive_tip(&cmds) {
                    out["build_tip"] = json!(t);
                }
                if !failed.is_empty() {
                    out["failed"] = json!(failed);
                    out["note"] = json!(format!("{done} of {} commands were applied and kept. Send only the failed ones again, fixed.", cmds.len()));
                }
                Ok(text(out))
            }
            "scene_screenshot" => {
                // render_image=true
                let job = self.pt_job.as_ref().ok_or("No render yet - use scene_command {action:'render'}")?;
                let png = job.png_bytes()?;
                Ok(json!({"content": [
                    {"type": "image", "data": base64(&png), "mimeType": "image/png"},
                    {"type": "text", "text": format!("Render {}x{}, {}/{} samples{}", job.width, job.height, job.samples_done(), job.samples, if job.is_done() { "" } else { " (still rendering)" })}
                ]}))
            }
            _ => Err(format!("unknown tool {name}")),
        }
    }

    /// World-space box around an object's mesh (with its transform).
    pub fn world_bounds(&self, i: usize) -> Option<(Vec3, Vec3)> {
        let o = self.scene.objects.get(i)?;
        let me = o.mesh.as_ref().filter(|m| !m.verts.is_empty())?;
        let mx = o.matrix();
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for v in &me.verts {
            let p = mx.transform_point3(*v);
            lo = lo.min(p);
            hi = hi.max(p);
        }
        Some((lo, hi))
    }

    /// Sets an object down on top of another one (or the ground), centred on it.
    fn mcp_place(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        let i = self.target(c)?;
        let on = str_arg(c, "on").unwrap_or("ground");
        let (lo, hi) = self.world_bounds(i).unwrap_or((self.scene.objects[i].pos, self.scene.objects[i].pos));
        let gap = c.get("gap").and_then(num).unwrap_or(0.0);
        let keep_xy = c.get("keep_xy").and_then(|v| v.as_bool()).unwrap_or(false);
        let (top, centre) = if on.eq_ignore_ascii_case("ground") || on.eq_ignore_ascii_case("floor") {
            (0.0, None)
        } else {
            let j = self.scene.find(on).ok_or_else(|| format!("no object named \"{on}\""))?;
            if j == i {
                return Err("can't place an object on itself".into());
            }
            let (tl, th) = self.world_bounds(j).unwrap_or((self.scene.objects[j].pos, self.scene.objects[j].pos));
            (th.z, Some((tl + th) * 0.5))
        };
        self.undo_point(undo);
        let o = &mut self.scene.objects[i];
        o.pos.z += top + gap - lo.z;
        if let (Some(cn), false) = (centre, keep_xy) {
            let mid = (lo + hi) * 0.5;
            o.pos.x += cn.x - mid.x;
            o.pos.y += cn.y - mid.y;
        }
        if let Some(off) = c.get("offset") {
            let d = vec3_of(off)?;
            o.pos += d;
        }
        o.touch();
        Ok(json!({"object": o.name, "location": v3j(o.pos), "on": on}))
    }

    fn obj_json(&self, i: usize) -> Value {
        let o = &self.scene.objects[i];
        let mut m = Map::new();
        m.insert("name".into(), json!(o.name));
        m.insert("type".into(), json!(kind_name(o.kind)));
        m.insert("location".into(), v3j(o.pos));
        m.insert("rotation".into(), v3j(o.rot));
        m.insert("scale".into(), v3j(o.scale));
        if let Some(p) = &o.parent {
            m.insert("parent".into(), json!(p));
            if let Some([lp, lr, ls]) = o.local {
                m.insert("local".into(), json!({"location": v3j(lp), "rotation": v3j(lr), "scale": v3j(ls)}));
            }
        }
        m.insert("visible".into(), json!(o.visible));
        m.insert("selected".into(), json!(o.selected));
        m.insert("active".into(), json!(self.scene.active == Some(i)));
        m.insert("color".into(), json!(hex_of(o.color)));
        if let Some(c) = &o.sfx {
            m.insert("sfx".into(), json!({"preset": c.preset, "frame": c.frame, "volume": c.volume, "pitch": c.pitch, "loop": c.looped, "duration": ((c.duration() as f64) * 100.0).round() / 100.0, "custom": c.layers.is_some()}));
        }
        match o.kind {
            Kind::Light => {
                m.insert("power".into(), json!(o.energy));
                m.insert("radius".into(), json!(o.radius));
            }
            Kind::Camera => {
                m.insert("lens".into(), json!(o.lens));
            }
            Kind::Empty => {}
            _ => {
                m.insert("metallic".into(), json!(o.metallic));
                m.insert("roughness".into(), json!(o.roughness));
                m.insert("emission".into(), json!(o.emission));
                m.insert("smooth".into(), json!(o.smooth));
                if let Some(me) = &o.mesh {
                    m.insert("vertices".into(), json!(me.verts.len()));
                    m.insert("faces".into(), json!(me.faces.len()));
                    let (lo, hi) = me.bounds();
                    m.insert("bounds_local".into(), json!([v3j(lo), v3j(hi)]));
                    if let Some((wl, wh)) = self.world_bounds(i) {
                        m.insert("bounds".into(), json!([v3j(wl), v3j(wh)]));
                        m.insert("dimensions".into(), v3j(wh - wl));
                    }
                }
                if !o.modifiers.is_empty() {
                    let mods: Vec<Value> = o.modifiers.iter().map(|s| {
                        let mut v = serde_json::to_value(&s.modifier).unwrap_or(Value::Null);
                        if let Some(ob) = v.as_object_mut() {
                            ob.insert("enabled".into(), json!(s.enabled));
                        }
                        v
                    }).collect();
                    m.insert("modifiers".into(), Value::Array(mods));
                }
            }
        }
        if !o.keys.is_empty() {
            m.insert("keyframes".into(), json!(o.keys.iter().map(|k| k.frame).collect::<Vec<_>>()));
            if o.keys.iter().any(|k| k.interp != Interp::Bezier) {
                m.insert("interpolation".into(), json!(o.keys.iter().map(|k| interp_name(k.interp)).collect::<Vec<_>>()));
            }
        }
        if let Some(a) = &o.armature {
            let joints = a.posed_joints();
            let bones: Vec<Value> = a.bones.iter().enumerate().map(|(k, b)| {
                let mut v = json!({"name": b.name, "head": v3j(b.head), "tail": v3j(b.tail), "parent": b.parent.map(|p| a.bones[p].name.clone()), "connected": b.connected});
                if b.roll != 0.0 {
                    v["roll"] = json!(b.roll);
                }
                if !b.deform {
                    v["deform"] = json!(false);
                }
                if let Some(p) = a.pose.get(k).filter(|p| !p.is_rest()) {
                    v["pose"] = json!({"location": v3j(p.loc), "rotation": v3j(p.rot), "scale": v3j(p.scale)});
                    v["posed_tail"] = v3j(joints[k].1);
                }
                v
            }).collect();
            m.insert("bones".into(), Value::Array(bones));
        }
        if let Some(sk) = &o.skin {
            m.insert("parent_armature".into(), json!(sk.armature));
        }
        if !o.behaviors.is_empty() {
            m.insert("behaviors".into(), json!(o.behaviors));
        }
        if let Some(p) = &o.physics {
            m.insert("physics".into(), crate::mcp_physics::physics_json(p));
        }
        if let Some(t) = &o.texture {
            let fits = o.mesh.as_ref().map_or(false, |me| mesh::topo_sig(me) == t.sig);
            m.insert("texture".into(), json!({"size": t.size, "matches_mesh": fits}));
        }
        Value::Object(m)
    }

    fn mcp_inspect(&self, args: &Value) -> Result<Value, String> {
        if let Some(n) = str_arg(args, "name") {
            if self.scene.find(n).is_none() && !self.group_parts(n).is_empty() {
                let parts: Vec<&str> = self.group_parts(n).iter().map(|&i| self.scene.objects[i].name.as_str()).collect();
                return Ok(json!({"group": n, "parts": parts}));
            }
            let i = self.scene.find(n).ok_or_else(|| format!("no object named \"{n}\""))?;
            let mut v = self.obj_json(i);
            if args.get("include_mesh").and_then(|b| b.as_bool()).unwrap_or(false) {
                v["mesh"] = self.mesh_json(i, args.get("evaluated").and_then(|b| b.as_bool()).unwrap_or(false))?;
            }
            return Ok(v);
        }
        // Parts of builds ("House/Kitchen/Fridge/Body") are summed up per group
        // unless asked for: big builds would flood the answer.
        let only = str_arg(args, "group").map(|g| format!("{}/", g.trim_end_matches('/')));
        let full = args.get("full").and_then(|b| b.as_bool()).unwrap_or(false);
        let objects: Vec<Value> = (0..self.scene.objects.len())
            .filter(|&i| {
                let n = &self.scene.objects[i].name;
                match &only {
                    Some(p) => n.starts_with(p.as_str()),
                    None => full || !n.contains('/'),
                }
            })
            .map(|i| self.obj_json(i))
            .collect();
        let out = json!({
            "objects": objects,
            "groups": self.groups_json(),
            "builds_available": "build: house (furnished interior), room, furniture, trees, cars, castles... see the guide action",
            "active": self.scene.active_obj().map(|o| o.name.clone()),
            "mode": mode_name(self.mode()),
            "mode_object": self.brush_obj().or(self.edit.as_ref().map(|e| e.obj)).or(self.rig.as_ref().map(|r| r.obj)).and_then(|i| self.scene.objects.get(i)).map(|o| o.name.clone()),
            "theme": crate::gfx::THEMES[crate::gfx::theme_index()].name,
            "anim_editor": anim_view_name(self.anim_view),
            "brushes": {"sculpt": self.brushes.sculpt.label(), "sculpt_radius_px": self.brushes.sculpt_radius, "sculpt_strength": self.brushes.sculpt_strength, "symmetry_x": self.brushes.symmetry_x, "paint": self.brushes.paint.label(), "paint_color": hex_of(self.brushes.color), "paint_radius_px": self.brushes.paint_radius},
            "edit_selection": self.edit_mesh().map(|(o, m, e)| json!({"object": o.name, "selected_vertices": e.sel.iter().filter(|s| **s).count(), "vertices": m.verts.len()})),
            "timeline": {"frame": self.frame, "start": self.frame_start, "end": self.frame_end, "fps": self.fps, "playing": self.playing},
            "world": {"color": hex_of(self.world_color), "strength": self.world_strength},
            "render": {"engine": if self.engine_pt { "path" } else { "raster" }, "samples": self.pt_samples, "bounces": self.pt_bounces, "resolution": [self.res.0, self.res.1], "percent": self.res_pct},
            "view": {"shading": format!("{:?}", self.shading).to_lowercase(), "camera_view": self.view.cam_view, "orthographic": self.view.ortho},
            "file": self.current_file,
            "documents": crate::files::docs_dir().display().to_string(),
            "app_version": env!("CARGO_PKG_VERSION"),
            "last_caught_error": self.last_crash,
            "image_imports": {"downloading": self.image_jobs.len(), "recent_errors": self.image_errors.iter().rev().take(3).collect::<Vec<_>>()},
            "physics": {"playtest": self.phys.is_some(), "paused": self.phys.as_ref().map(|s| s.paused), "time": self.phys.as_ref().map(|s| (s.time * 1000.0).round() / 1000.0), "world": self.phys_world_json()},
        });
        Ok(out)
    }

    fn mesh_json(&self, i: usize, evaluated: bool) -> Result<Value, String> {
        let o = &self.scene.objects[i];
        let m = o.mesh.as_ref().ok_or("object has no mesh")?;
        let m = if evaluated { mesh::apply_modifiers(m, &o.modifiers) } else { m.clone() };
        Ok(json!({
            "vertices": m.verts.iter().map(|v| v3j(*v)).collect::<Vec<_>>(),
            "faces": m.faces,
            "edges": m.edges,
        }))
    }

    pub(crate) fn target(&self, c: &Value) -> Result<usize, String> {
        match str_arg(c, "name").or_else(|| str_arg(c, "object")) {
            Some(n) => self.scene.find(n).ok_or_else(|| format!("no object named \"{n}\"")),
            None => self.scene.active.filter(|&a| a < self.scene.objects.len()).ok_or_else(|| "no name given and no active object".into()),
        }
    }

    pub(crate) fn undo_point(&mut self, undo: bool) {
        if undo {
            self.push_undo();
        }
    }

    /// Applies the 'set' fields of a command to object `i`.
    pub(crate) fn apply_props(&mut self, i: usize, c: &Value) -> Result<Vec<&'static str>, String> {
        let delta = c.get("delta").and_then(|v| v.as_bool()).unwrap_or(false);
        let mut changed = Vec::new();
        let mut new_name = None;
        if let Some(n) = str_arg(c, "new_name") {
            if n.trim().is_empty() {
                return Err("new_name is empty".into());
            }
            if self.scene.objects[i].name != n {
                new_name = Some(self.scene.unique_name(n.trim()));
            }
        }
        // Parent first, so "relative" transforms below are relative to it.
        if let Some(pv) = c.get("parent").filter(|_| c.get("action").and_then(|a| a.as_str()) != Some("parent")) {
            let p = match pv.as_str() {
                Some(n) if !n.is_empty() => Some(self.scene.find(n).ok_or_else(|| format!("no object named \"{n}\" to parent to"))?),
                _ => None,
            };
            self.scene.update_parents();
            self.scene.set_parent(i, p)?;
            changed.push("parent");
        }
        // relative: true (and a parent) = location/rotation/scale relative to the parent.
        let relative = c.get("relative").and_then(|v| v.as_bool()).unwrap_or(false) && self.scene.objects[i].parent.is_some();
        if relative {
            self.scene.update_parents();
            let o = &mut self.scene.objects[i];
            if let Some([p, r, s]) = o.local {
                // Edit the local values in place of the world ones, then swap back below.
                let w = o.trs();
                o.pos = p;
                o.rot = r;
                o.scale = s;
                o.synced = Some(w);
            }
        }
        let rename_from = new_name.as_ref().map(|_| self.scene.objects[i].name.clone());
        let o = &mut self.scene.objects[i];
        let mut geo = false;
        for (key, label) in [("location", "location"), ("rotation", "rotation"), ("scale", "scale")] {
            if let Some(v) = c.get(key) {
                let v = vec3_of(v).map_err(|e| format!("{key}: {e}"))?;
                let f = match key {
                    "location" => &mut o.pos,
                    "rotation" => &mut o.rot,
                    _ => &mut o.scale,
                };
                if delta {
                    if key == "scale" {
                        *f *= v;
                    } else {
                        *f += v;
                    }
                } else {
                    *f = v;
                }
                changed.push(label);
            }
        }
        if let Some(v) = c.get("dimensions").or_else(|| c.get("size_m")) {
            // Exact size in metres: scale from the mesh's own size.
            let d = vec3_of(v).map_err(|e| format!("dimensions: {e}"))?;
            let (lo, hi) = o.mesh.as_ref().map(|m| m.bounds()).unwrap_or((Vec3::splat(-1.0), Vec3::ONE));
            let size = hi - lo;
            let f = |d: f32, s: f32, cur: f32| if s > 1e-6 { d / s } else { cur };
            o.scale = vec3(f(d.x, size.x, o.scale.x), f(d.y, size.y, o.scale.y), f(d.z, size.z, o.scale.z));
            changed.push("dimensions");
        }
        if let Some(v) = c.get("color") {
            o.color = color_of(v)?;
            changed.push("color");
        }
        let mut setf = |k: &'static str, f: &mut f32, lo: f32, hi: f32| -> Result<(), String> {
            if let Some(v) = c.get(k) {
                *f = num(v).ok_or_else(|| format!("{k} must be a number"))?.clamp(lo, hi);
                changed.push(k);
            }
            Ok(())
        };
        setf("metallic", &mut o.metallic, 0.0, 1.0)?;
        setf("roughness", &mut o.roughness, 0.0, 1.0)?;
        setf("emission", &mut o.emission, 0.0, 1000.0)?;
        setf("power", &mut o.energy, 0.0, 1e7)?;
        setf("energy", &mut o.energy, 0.0, 1e7)?;
        setf("radius", &mut o.radius, 0.0, 100.0)?;
        setf("lens", &mut o.lens, 1.0, 1000.0)?;
        if let Some(v) = c.get("smooth").and_then(|v| v.as_bool()) {
            o.smooth = v;
            geo = true;
            changed.push("smooth");
        }
        if let Some(v) = c.get("visible").and_then(|v| v.as_bool()) {
            o.visible = v;
            if !v {
                o.selected = false;
            }
            changed.push("visible");
        }
        if let Some(n) = new_name {
            o.name = n;
            changed.push("name");
        }
        if let Some(t) = c.get("look_at").or_else(|| c.get("target")) {
            let t = vec3_of(t)?;
            if let Some(r) = look_rotation(o.pos, t) {
                o.rot = r;
                changed.push("rotation");
            }
        }
        if geo {
            o.touch();
        }
        if relative {
            if let Some(w) = o.synced {
                o.local = Some(o.trs());
                o.pos = w[0];
                o.rot = w[1];
                o.scale = w[2];
            }
        }
        if let Some(old) = rename_from {
            let new = self.scene.objects[i].name.clone();
            self.scene.renamed(&old, &new);
        }
        self.scene.update_parents();
        if self.autokey && changed.iter().any(|c| matches!(*c, "location" | "rotation" | "scale")) {
            let f = self.frame;
            self.scene.objects[i].insert_key(f);
        }
        Ok(changed)
    }

    pub(crate) fn select_only(&mut self, i: usize) {
        self.scene.deselect_all();
        self.scene.objects[i].selected = true;
        self.scene.active = Some(i);
    }

    pub fn mcp_cmd(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        let action = str_arg(c, "action").ok_or("missing \"action\"")?.to_ascii_lowercase();
        if self.in_background && crate::background::NEEDS_SCREEN.contains(&action.as_str()) {
            return Err(format!("\"{action}\" needs Zalinius on screen and the phone app is in the background right now. Everything else (create, edit, materials, builds, booleans, animation, UI, export...) keeps working; do this step when the app is opened."));
        }
        // Commands that restructure objects leave Edit Mode.
        if !matches!(action.as_str(), "view" | "render_status" | "list_files" | "get_mesh" | "timeline" | "world" | "select" | "mode" | "undo" | "redo" | "theme" | "anim_editor" | "render" | "save" | "export_obj" | "export_roblox" | "export" | "keyframe" | "insert_keyframe" | "keyframe_edit" | "sculpt" | "paint" | "texture" | "sculpt_detail" | "set" | "transform" | "material" | "rename" | "shade" | "visibility" | "light" | "camera" | "look_at" | "bone" | "bones" | "pose" | "parent" | "unparent" | "physics" | "simulate" | "play_sound" | "behavior" | "script" | "game" | "team" | "discord" | "account") {
            if action != "edit" {
                self.edit = None;
            }
            self.rig = None;
            // Object indices may shift: leave Sculpt / Texture Paint too.
            self.sculpt_obj = None;
            self.paint_obj = None;
            self.stroke = None;
        } else if matches!(action.as_str(), "sculpt" | "paint" | "texture" | "sculpt_detail") {
            self.edit = None;
        }
        // A group name where an object name is expected: act on the whole build.
        if matches!(action.as_str(), "set" | "transform" | "delete" | "remove" | "duplicate" | "visibility" | "material") {
            if let Some(n) = str_arg(c, "name") {
                if self.scene.find(n).is_none() && !self.group_parts(n).is_empty() {
                    let mut g = c.clone();
                    g["op"] = json!(match action.as_str() {
                        "delete" | "remove" => "delete",
                        "duplicate" => "duplicate",
                        "visibility" => if c.get("visible").and_then(|v| v.as_bool()) == Some(false) { "hide" } else { "show" },
                        "material" => "color",
                        _ => if c.get("color").is_some() && c.get("location").is_none() { "color" } else { "move" },
                    });
                    return self.mcp_group(&g, undo);
                }
            }
        }
        match action.as_str() {
            "physics" => return self.mcp_physics(c, undo),
            "behavior" | "behaviour" => return self.mcp_behavior(c, undo),
            "script" => return self.mcp_script(c, undo),
            "game" | "play_game" => return self.mcp_game(c),
            "add_game_part" | "game_part" => return self.mcp_add_game_part(c, undo),
            "new_game" => return self.mcp_new_game(undo),
            "team" | "multiplayer" => return self.mcp_team(c),
            "place" | "put_on" | "stack" => return self.mcp_place(c, undo),
            "build" | "blueprint" | "generate" | "prefab" => return self.mcp_build(c, undo),
            "rig" | "r6" | "r6_rig" => return self.mcp_r6(c, undo),
            "video" | "reference_video" => return self.mcp_video(c),
            "animator" => return self.mcp_animator(c),
            "group" => return self.mcp_group(c, undo),
            "guide" | "help" | "catalog" => return Ok(crate::blueprints::guide()),
            "window" => {
                // Shows a window to the person using the app.
                match c.get("name").and_then(|v| v.as_str()).unwrap_or("") {
                    "multiplayer" | "team" => self.modal = Modal::Team,
                    "ai" | "hosted_mcp" => self.act(Action::Ai),
                    "preferences" | "prefs" => {
                        self.pref_tab = crate::app::PrefTab::Display;
                        self.modal = Modal::Prefs;
                    }
                    "local_mcp" => {
                        self.pref_tab = crate::app::PrefTab::Local;
                        self.modal = Modal::Prefs;
                    }
                    "start" | "splash" => self.modal = Modal::Splash,
                    "none" | "close" => self.modal = Modal::None,
                    o => return Err(format!("unknown window \"{o}\" (multiplayer, ai, preferences, local_mcp, start, close)")),
                }
                self.modal_scroll = 0.0;
                return Ok(json!({"window": c.get("name")}));
            }
            "discord" => return self.mcp_discord(c),
            "account" | "login" => return self.mcp_account(c),
            "add_part" | "part" => return self.mcp_add_part(c, undo),
            "simulate" | "playtest" => return self.mcp_simulate(c),
            "sfx" | "timeline_sound" => return self.mcp_sfx(c, undo),
            "play_sound" | "sound" => {
                if c.get("preset").is_some() || c.get("layers").is_some() || c.get("frame").is_some() {
                    return self.mcp_sfx(c, undo);
                }
                return self.mcp_play_sound(c);
            }
            "create" | "add" => {
                let t = str_arg(c, "type").or_else(|| str_arg(c, "kind")).or_else(|| str_arg(c, "shape")).ok_or("create needs \"type\"")?;
                // Extra shapes (and primitives with sides/segments) are plain meshes.
                let shape = crate::shapes::make(t, c);
                let kind = if shape.is_some() { Kind::Mesh } else { parse_kind(t).ok_or_else(|| format!("unknown type \"{t}\" - primitives: plane, cube, circle, uv_sphere, ico_sphere, cylinder, cone, torus, grid, capsule; shapes: {}; also mesh, empty, light, camera, armature", crate::shapes::NAMES))? };
                self.undo_point(undo);
                let label = if shape.is_some() { t.replace(['_', '-'], " ").split(' ').map(|w| { let mut ch = w.chars(); ch.next().map(|f| f.to_uppercase().collect::<String>() + ch.as_str()).unwrap_or_default() }).collect::<Vec<_>>().join(" ") } else { kind.label().to_string() };
                let base = str_arg(c, "name").map(|s| s.to_string()).unwrap_or(label);
                let mut o = Object::new(self.scene.unique_name(&base), kind);
                if let Some((m, smooth)) = shape {
                    o.mesh = Some(m);
                    o.smooth = smooth;
                }
                if kind == Kind::Light {
                    o.color = Color::from_rgba(255, 244, 214, 255);
                }
                if kind == Kind::Camera {
                    o.pos = vec3(7.36, -6.93, 4.96);
                    o.rot = vec3(63.6, 0.0, 46.7);
                }
                if let Some(sz) = c.get("size").and_then(num) {
                    o.scale = Vec3::splat(sz / 2.0);
                }
                if kind == Kind::Armature {
                    if let Some(p) = str_arg(c, "preset") {
                        match p.to_ascii_lowercase().as_str() {
                            "human" | "humanoid" | "biped" | "person" => o.armature = Some(crate::rig::Armature::human()),
                            "single" | "bone" => {}
                            _ => return Err(format!("unknown preset \"{p}\" (human|single)")),
                        }
                    }
                    if let Some(bs) = c.get("bones") {
                        o.armature = Some(armature_from_json(bs)?);
                    }
                }
                self.scene.objects.push(o);
                let i = self.scene.objects.len() - 1;
                let mut c2 = c.clone();
                if let Some(m) = c2.as_object_mut() {
                    m.remove("name");
                }
                if let Err(e) = self.apply_props(i, &c2) {
                    self.scene.objects.pop();
                    return Err(e);
                }
                if let Some(pj) = c.get("physics") {
                    let mut p = self.scene.objects[i].physics.clone().unwrap_or_default();
                    let r = match pj {
                        Value::String(s) => crate::physics::Physics::preset(s).map(|v| p = v).ok_or_else(|| format!("unknown physics preset \"{s}\"")),
                        Value::Bool(true) => Ok(()),
                        _ => crate::mcp_physics::apply_physics_json(&mut p, pj),
                    };
                    if let Err(e) = r {
                        self.scene.objects.pop();
                        return Err(e);
                    }
                    if pj != &Value::Bool(false) {
                        self.scene.objects[i].physics = Some(p);
                    }
                }
                if c.get("select").and_then(|v| v.as_bool()).unwrap_or(true) {
                    self.select_only(i);
                }
                Ok(json!({"created": self.scene.objects[i].name, "type": kind_name(kind)}))
            }
            "set" | "transform" | "material" | "rename" | "shade" | "visibility" | "light" | "camera" | "look_at" => {
                let i = self.target(c)?;
                self.undo_point(undo);
                let mut c2 = c.clone();
                if action == "rename" {
                    if let (Some(m), None) = (c2.as_object_mut(), c.get("new_name")) {
                        let v = c.get("to").cloned().ok_or("rename needs new_name")?;
                        m.insert("new_name".into(), v);
                    }
                }
                let changed = self.apply_props(i, &c2)?;
                if changed.is_empty() {
                    return Err("nothing to change - pass fields like location, rotation, scale, color, metallic, roughness, emission, power, lens, smooth, visible, new_name, target".into());
                }
                Ok(json!({"object": self.scene.objects[i].name, "changed": changed}))
            }
            "delete" | "remove" => {
                let mut names: Vec<String> = c.get("names").and_then(|n| n.as_array()).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
                if names.is_empty() {
                    names.push(self.scene.objects[self.target(c)?].name.clone());
                }
                for n in &names {
                    if self.scene.find(n).is_none() {
                        return Err(format!("no object named \"{n}\""));
                    }
                }
                self.undo_point(undo);
                let active_name = self.scene.active_obj().map(|o| o.name.clone());
                self.scene.objects.retain(|o| !names.contains(&o.name));
                self.scene.active = active_name.and_then(|n| self.scene.find(&n));
                Ok(json!({"deleted": names}))
            }
            "duplicate" => {
                let i = self.target(c)?;
                self.undo_point(undo);
                let mut o = self.scene.objects[i].clone();
                let base = str_arg(c, "new_name").map(String::from).unwrap_or_else(|| o.name.clone());
                o.name = self.scene.unique_name(&base);
                o.uid = next_id();
                o.touch();
                if let Some(off) = c.get("offset") {
                    o.pos += vec3_of(off)?;
                }
                self.scene.objects.push(o);
                let j = self.scene.objects.len() - 1;
                self.select_only(j);
                Ok(json!({"created": self.scene.objects[j].name}))
            }
            "select" => {
                if c.get("all").and_then(|v| v.as_bool()).unwrap_or(false) {
                    for o in &mut self.scene.objects {
                        o.selected = o.visible;
                    }
                } else if c.get("none").and_then(|v| v.as_bool()).unwrap_or(false) {
                    self.scene.deselect_all();
                    self.scene.active = None;
                } else {
                    let mut names: Vec<String> = c.get("names").and_then(|n| n.as_array()).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
                    if let Some(n) = str_arg(c, "name") {
                        names.push(n.into());
                    }
                    let mode = str_arg(c, "mode").unwrap_or("set");
                    if mode == "set" {
                        self.scene.deselect_all();
                    }
                    for n in &names {
                        let i = self.scene.find(n).ok_or_else(|| format!("no object named \"{n}\""))?;
                        self.scene.objects[i].selected = mode != "remove";
                        if mode != "remove" {
                            self.scene.active = Some(i);
                        }
                    }
                }
                if let Some(a) = str_arg(c, "active") {
                    let i = self.scene.find(a).ok_or_else(|| format!("no object named \"{a}\""))?;
                    self.scene.objects[i].selected = true;
                    self.scene.active = Some(i);
                }
                let sel: Vec<String> = self.scene.objects.iter().filter(|o| o.selected).map(|o| o.name.clone()).collect();
                Ok(json!({"selected": sel, "active": self.scene.active_obj().map(|o| o.name.clone())}))
            }
            "mesh" => {
                let verts: Vec<Vec3> = c.get("vertices").and_then(|v| v.as_array()).ok_or("mesh needs \"vertices\"")?.iter().map(vec3_of).collect::<Result<_, _>>()?;
                let n = verts.len() as u32;
                let idx_list = |k: &str, min: usize| -> Result<Vec<Vec<u32>>, String> {
                    let Some(a) = c.get(k).and_then(|v| v.as_array()) else { return Ok(Vec::new()) };
                    a.iter()
                        .map(|f| {
                            let f: Vec<u32> = f.as_array().ok_or(format!("{k} must be arrays of indices"))?.iter().map(|x| x.as_u64().map(|x| x as u32).ok_or(format!("{k}: indices must be integers"))).collect::<Result<_, _>>()?;
                            if f.len() < min || f.iter().any(|&x| x >= n) {
                                return Err(format!("{k}: each needs at least {min} valid vertex indices (0..{})", n.saturating_sub(1)));
                            }
                            Ok(f)
                        })
                        .collect()
                };
                let faces = idx_list("faces", 3)?;
                let edges: Vec<[u32; 2]> = idx_list("edges", 2)?.into_iter().map(|e| [e[0], e[1]]).collect();
                let md = MeshData { verts, faces, edges };
                self.undo_point(undo);
                let name = str_arg(c, "name");
                let i = match name.and_then(|n| self.scene.find(n)) {
                    Some(i) => {
                        let o = &mut self.scene.objects[i];
                        if o.mesh.is_none() {
                            return Err(format!("\"{}\" is not a mesh object", o.name));
                        }
                        o.mesh = Some(md);
                        o.kind = Kind::Mesh;
                        o.touch();
                        i
                    }
                    None => {
                        let mut o = Object::new(self.scene.unique_name(name.unwrap_or("Mesh")), Kind::Mesh);
                        o.mesh = Some(md);
                        self.scene.objects.push(o);
                        self.scene.objects.len() - 1
                    }
                };
                let mut c2 = c.clone();
                if let Some(m) = c2.as_object_mut() {
                    m.remove("name");
                }
                self.apply_props(i, &c2)?;
                self.select_only(i);
                let o = &self.scene.objects[i];
                Ok(json!({"object": o.name, "vertices": o.mesh.as_ref().unwrap().verts.len(), "faces": o.mesh.as_ref().unwrap().faces.len()}))
            }
            "get_mesh" => {
                let i = self.target(c)?;
                let mut v = self.mesh_json(i, c.get("evaluated").and_then(|b| b.as_bool()).unwrap_or(false))?;
                v["object"] = json!(self.scene.objects[i].name);
                Ok(v)
            }
            "modifier" => {
                let i = self.target(c)?;
                if self.scene.objects[i].mesh.is_none() {
                    return Err("modifiers need a mesh object".into());
                }
                let op = str_arg(c, "op").unwrap_or(if c.get("type").is_some() { "add" } else { "set" }).to_ascii_lowercase();
                let n = self.scene.objects[i].modifiers.len();
                let index = match c.get("index").and_then(|v| v.as_i64()) {
                    Some(x) if x < 0 => (n as i64 + x).max(0) as usize,
                    Some(x) => x as usize,
                    None => n.saturating_sub(1),
                };
                let need = |n: usize| if index < n { Ok(()) } else { Err(format!("modifier index {index} out of range ({n} modifiers)")) };
                self.undo_point(undo);
                let o = &mut self.scene.objects[i];
                let msg = match op.as_str() {
                    "add" => {
                        let t = str_arg(c, "type").ok_or("add needs \"type\"")?;
                        let base = modifier_kind(t).ok_or_else(|| format!("unknown modifier \"{t}\" (subsurf, mirror, array, solidify, smooth, twist, displace, taper, inflate, decimate)"))?;
                        let m = merge_modifier(&base, c)?;
                        if matches!(m, Modifier::Subsurf { .. }) && c.get("smooth").is_none() {
                            o.smooth = true;
                        }
                        let label = m.label();
                        o.modifiers.push(ModSlot { modifier: m, enabled: c.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true) });
                        format!("added {label} at index {}", o.modifiers.len() - 1)
                    }
                    "set" => {
                        need(n)?;
                        let m = merge_modifier(&o.modifiers[index].modifier, c)?;
                        o.modifiers[index].modifier = m;
                        if let Some(e) = c.get("enabled").and_then(|v| v.as_bool()) {
                            o.modifiers[index].enabled = e;
                        }
                        format!("updated modifier {index}")
                    }
                    "remove" => {
                        need(n)?;
                        let m = o.modifiers.remove(index);
                        format!("removed {}", m.modifier.label())
                    }
                    "apply" => {
                        need(n)?;
                        let upto: Vec<_> = o.modifiers.drain(..=index).collect();
                        let m = mesh::apply_modifiers(o.mesh.as_ref().unwrap(), &upto);
                        o.mesh = Some(m);
                        o.kind = Kind::Mesh;
                        format!("applied {} modifier(s)", upto.len())
                    }
                    "apply_all" => {
                        let m = mesh::apply_modifiers(o.mesh.as_ref().unwrap(), &o.modifiers);
                        o.mesh = Some(m);
                        o.modifiers.clear();
                        o.kind = Kind::Mesh;
                        "applied all modifiers".into()
                    }
                    "clear" => {
                        o.modifiers.clear();
                        "cleared modifiers".into()
                    }
                    "move_up" => {
                        need(n)?;
                        if index > 0 {
                            o.modifiers.swap(index, index - 1);
                        }
                        format!("moved modifier {index} up")
                    }
                    _ => return Err(format!("unknown modifier op \"{op}\"")),
                };
                o.touch();
                let name = o.name.clone();
                let mut out = json!({"object": name, "result": msg, "modifiers": self.obj_json(i).get("modifiers").cloned().unwrap_or(json!([]))});
                let o = &self.scene.objects[i];
                if let Some(base) = &o.mesh {
                    let ev = mesh::apply_modifiers(base, &o.modifiers);
                    out["vertices"] = json!(ev.verts.len());
                    out["faces"] = json!(ev.faces.len());
                    let asked: u32 = o.modifiers.iter().filter_map(|s| if let Modifier::Subsurf { levels } = s.modifier { Some(levels) } else { None }).max().unwrap_or(0);
                    if asked > 0 && ev.faces.len() * 4 > mesh::SUBSURF_MAX_FACES {
                        out["note"] = json!(format!("Subdivision stops at about {} faces to stay fast (phones draw every face each frame). For smooth shading without more faces use smooth: true; for fewer faces add a decimate modifier.", mesh::SUBSURF_MAX_FACES));
                    }
                }
                Ok(out)
            }
            "edit" => self.mcp_edit(c, undo),
            "keyframe" | "insert_keyframe" => {
                let mut idx = Vec::new();
                if let Some(a) = c.get("names").and_then(|n| n.as_array()) {
                    for n in a.iter().filter_map(|v| v.as_str()) {
                        idx.push(self.scene.find(n).ok_or_else(|| format!("no object named \"{n}\""))?);
                    }
                } else {
                    idx.push(self.target(c)?);
                }
                let frame = c.get("frame").and_then(|v| v.as_i64()).map(|f| f as i32).unwrap_or(self.frame);
                let clear = c.get("clear").and_then(|v| v.as_bool()).unwrap_or(false);
                let interp = match str_arg(c, "interpolation").or_else(|| str_arg(c, "interp")) {
                    Some(n) => Some(Interp::from_name(n).ok_or_else(|| format!("unknown interpolation \"{n}\" ({})", interp_names()))?),
                    None => None,
                };
                self.undo_point(undo);
                if !clear && frame != self.frame {
                    // Key the values given in this command at that frame without disturbing the others.
                    self.frame = frame;
                    self.frame_f = frame as f32;
                }
                for &i in &idx {
                    if clear {
                        self.scene.objects[i].keys.clear();
                    } else {
                        if c.get("location").is_some() || c.get("rotation").is_some() || c.get("scale").is_some() {
                            self.apply_props(i, c)?;
                        }
                        self.scene.objects[i].insert_key(frame);
                        if let Some(ip) = interp {
                            if let Some(k) = self.scene.objects[i].keys.iter_mut().find(|k| k.frame == frame) {
                                k.interp = ip;
                            }
                        }
                    }
                }
                if self.frame_end < frame {
                    self.frame_end = frame;
                }
                let names: Vec<String> = idx.iter().map(|&i| self.scene.objects[i].name.clone()).collect();
                Ok(json!({"objects": names, "frame": frame, "cleared": clear}))
            }
            "timeline" => {
                if let Some(v) = c.get("start").and_then(|v| v.as_i64()) {
                    self.frame_start = v as i32;
                }
                if let Some(v) = c.get("end").and_then(|v| v.as_i64()) {
                    self.frame_end = (v as i32).max(self.frame_start + 1);
                }
                if let Some(v) = c.get("fps").and_then(num) {
                    self.fps = v.clamp(1.0, 240.0);
                }
                if let Some(v) = c.get("frame").and_then(|v| v.as_i64()) {
                    self.set_frame(v as i32);
                }
                if let Some(v) = c.get("play").and_then(|v| v.as_bool()) {
                    self.playing = v;
                }
                Ok(json!({"frame": self.frame, "start": self.frame_start, "end": self.frame_end, "fps": self.fps, "playing": self.playing}))
            }
            "world" => {
                if let Some(v) = c.get("color") {
                    self.world_color = color_of(v)?;
                }
                if let Some(v) = c.get("strength").and_then(num) {
                    self.world_strength = v.clamp(0.0, 100.0);
                }
                Ok(json!({"color": hex_of(self.world_color), "strength": self.world_strength}))
            }
            "view" => {
                if let Some(p) = str_arg(c, "preset") {
                    let a = match p.to_ascii_lowercase().as_str() {
                        "front" => Action::ViewAxis(vec3(0.0, -1.0, 0.0)),
                        "back" => Action::ViewAxis(vec3(0.0, 1.0, 0.0)),
                        "right" => Action::ViewAxis(vec3(1.0, 0.0, 0.0)),
                        "left" => Action::ViewAxis(vec3(-1.0, 0.0, 0.0)),
                        "top" => Action::ViewAxis(vec3(0.0, 0.0, 1.0)),
                        "bottom" => Action::ViewAxis(vec3(0.0, 0.0, -1.0)),
                        "camera" => {
                            if self.view.cam_view {
                                Action::Splash
                            } else {
                                Action::ViewCamera
                            }
                        }
                        "perspective" | "persp" => {
                            self.view.cam_view = false;
                            self.view.ortho = false;
                            Action::Splash
                        }
                        "orthographic" | "ortho" => {
                            self.view.cam_view = false;
                            self.view.ortho = true;
                            Action::Splash
                        }
                        "frame_all" | "all" => Action::FrameAll,
                        "frame_selected" | "selected" => Action::FrameSel,
                        "align_camera" => Action::AlignCamera,
                        _ => return Err(format!("unknown view preset \"{p}\"")),
                    };
                    if a != Action::Splash {
                        self.act(a);
                    }
                }
                if let Some(sh) = str_arg(c, "shading") {
                    self.shading = match sh.to_ascii_lowercase().as_str() {
                        "wire" | "wireframe" => Shading::Wire,
                        "solid" => Shading::Solid,
                        "material" | "rendered" | "material_preview" => Shading::Material,
                        _ => return Err(format!("unknown shading \"{sh}\"")),
                    };
                }
                if let Some(w) = str_arg(c, "workspace") {
                    let ws = match w.to_ascii_lowercase().as_str() {
                        "layout" => Workspace::Layout,
                        "modeling" | "modelling" => Workspace::Modeling,
                        "shading" => Workspace::Shading,
                        "animation" => Workspace::Animation,
                        _ => return Err(format!("unknown workspace \"{w}\"")),
                    };
                    self.act(Action::Ws(ws));
                }
                if let Some(e) = c.get("edit_mode").and_then(|v| v.as_bool()) {
                    if e != self.in_edit() {
                        if e {
                            let i = self.target(c)?;
                            self.select_only(i);
                            self.set_mode(Mode::Edit)?;
                        } else {
                            self.set_mode(Mode::Object)?;
                        }
                    }
                }
                if let Some(e) = str_arg(c, "editor") {
                    self.anim_view = anim_view_of(e)?;
                }
                if let Some(t) = c.get("theme") {
                    self.set_theme_value(t)?;
                }
                self.menu = None;
                if self.modal != Modal::Render {
                    self.modal = Modal::None;
                }
                Ok(json!({"shading": format!("{:?}", self.shading).to_lowercase(), "camera_view": self.view.cam_view, "mode": mode_name(self.mode()), "editor": anim_view_name(self.anim_view), "theme": crate::gfx::THEMES[crate::gfx::theme_index()].name}))
            }
            "render" => {
                if let Some(e) = str_arg(c, "engine") {
                    self.engine_pt = !matches!(e.to_ascii_lowercase().as_str(), "raster" | "eevee" | "workbench");
                }
                if let Some(v) = c.get("samples").and_then(|v| v.as_u64()) {
                    self.pt_samples = (v as u32).clamp(1, 4096);
                }
                if let Some(v) = c.get("bounces").and_then(|v| v.as_u64()) {
                    self.pt_bounces = (v as u32).clamp(1, 16);
                }
                if let Some(v) = c.get("percent").and_then(num) {
                    self.res_pct = v.clamp(5.0, 100.0);
                }
                if let Some(r) = c.get("resolution").and_then(|v| v.as_array()) {
                    if r.len() == 2 {
                        self.res = (num(&r[0]).unwrap_or(1920.0).clamp(16.0, 8192.0), num(&r[1]).unwrap_or(1080.0).clamp(16.0, 8192.0));
                    }
                }
                let show = c.get("show").and_then(|v| v.as_bool()).unwrap_or(true);
                if !self.engine_pt {
                    if self.scene_camera().is_none() {
                        return Err("No camera in scene".into());
                    }
                    if show {
                        self.modal = Modal::Render;
                    }
                    return Ok(json!({"engine": "raster", "status": "shown - take a scene_screenshot to see it"}));
                }
                let (w, h) = self.start_path_render()?;
                let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                let base = self.current_file.clone().unwrap_or_else(|| "render".into());
                let path = crate::files::docs_dir().join("renders").join(format!("{base}-{stamp}.png"));
                if let Some(j) = &mut self.pt_job {
                    j.autosave = Some(path.clone());
                }
                if show {
                    self.modal = Modal::Render;
                }
                Ok(json!({"engine": "path", "status": "rendering", "width": w, "height": h, "samples": self.pt_samples, "bounces": self.pt_bounces, "will_save_to": path.display().to_string(), "hint": "poll render_status"}))
            }
            "render_status" => {
                let Some(j) = &self.pt_job else {
                    return Ok(json!({"state": "idle"}));
                };
                let mut v = json!({
                    "state": if j.is_done() { "done" } else { "rendering" },
                    "progress": (j.progress() * 1000.0).round() / 10.0,
                    "samples_done": j.samples_done(),
                    "samples": j.samples,
                    "width": j.width, "height": j.height,
                    "elapsed_seconds": (j.elapsed() * 10.0).round() / 10.0,
                    "saved": j.saved.as_ref().map(|p| p.display().to_string()),
                });
                if c.get("include_image").and_then(|v| v.as_bool()).unwrap_or(false) {
                    v["png_base64"] = json!(base64(&j.png_bytes()?));
                }
                Ok(v)
            }
            "save" => {
                let n = str_arg(c, "name").map(String::from).or_else(|| self.current_file.clone()).unwrap_or_else(|| "untitled".into());
                let p = self.save_named(&n)?;
                Ok(json!({"saved": p.display().to_string()}))
            }
            "open" | "load" => {
                let n = str_arg(c, "name").ok_or("open needs \"name\" (see list_files)")?;
                let p = self.open_named(n)?;
                Ok(json!({"opened": p.display().to_string(), "objects": self.scene.objects.len()}))
            }
            "list_files" => {
                let files: Vec<Value> = crate::files::list_files().iter().map(|f| json!({"name": f.name, "bytes": f.size, "modified_unix": f.modified})).collect();
                Ok(json!({"directory": crate::files::docs_dir().display().to_string(), "files": files}))
            }
            "export_roblox" | "export" => {
                use crate::rbx_export::What;
                let ty = str_arg(c, "type").or_else(|| str_arg(c, "what")).unwrap_or("scene").to_ascii_lowercase();
                let mut format = str_arg(c, "format").unwrap_or("rbxm").to_ascii_lowercase().trim_start_matches('.').to_string();
                let n = str_arg(c, "name").or_else(|| str_arg(c, "file")).map(String::from).or_else(|| self.current_file.clone()).unwrap_or_else(|| "Zalinius".into());
                if ty == "mesh" || ty == "meshpart" {
                    return self.mcp_roblox_mesh(c, undo);
                }
                if format == "glb" || ty == "glb" {
                    let p = self.export_glb_named(&n, false)?;
                    return Ok(json!({"exported": p.display().to_string(), "format": "glb", "how": "Roblox Studio: Avatar/Home tab > Import 3D, pick the .glb."}));
                }
                if ty == "obj" || format == "obj" {
                    let p = self.export_obj_named(&n)?;
                    return Ok(json!({"exported": p.display().to_string(), "format": "obj"}));
                }
                let what = match ty.as_str() {
                    "scene" | "model" | "place" => What::Scene,
                    "rig" | "character" => What::Rig,
                    "animation" | "anim" | "keyframes" => What::Animation,
                    "lua" | "script" => {
                        format = "lua".into();
                        What::Animation
                    }
                    t => return Err(format!("type: scene | rig | animation | lua | obj (got \"{t}\")")),
                };
                if ty == "place" && !format.starts_with("rbxl") {
                    format = "rbxl".into();
                }
                if !matches!(format.as_str(), "rbxm" | "rbxmx" | "rbxl" | "rbxlx" | "lua") {
                    return Err("format: rbxm | rbxmx | rbxl | rbxlx | lua | obj".into());
                }
                let (p, e) = self.export_roblox_named(&n, what, str_arg(c, "rig"), &format)?;
                let mut r = json!({"exported": p.display().to_string(), "format": e.ext, "parts": e.parts, "how": if e.ext == "lua" { "Paste into the Roblox Studio command bar." } else { "Roblox Studio: right-click Workspace > Insert from File (models), or File > Open (places)." }});
                if !e.notes.is_empty() {
                    r["notes"] = json!(e.notes);
                }
                Ok(r)
            }
            "export_obj" => {
                let n = str_arg(c, "name").map(String::from).or_else(|| self.current_file.clone()).unwrap_or_else(|| "export".into());
                let p = self.export_obj_named(&n)?;
                Ok(json!({"exported": p.display().to_string()}))
            }
            "new_scene" | "reset" => {
                self.game_stop(true);
                self.game_settings = crate::game::GameSettings::default();
                self.phys_stop();
                self.undo_point(undo);
                self.scene = Scene::default_scene();
                self.current_file = None;
                Ok(json!({"objects": self.scene.objects.iter().map(|o| o.name.clone()).collect::<Vec<_>>()}))
            }
            "clear_scene" | "clear" => {
                self.phys_stop();
                self.undo_point(undo);
                let keep_cam = c.get("keep_camera").and_then(|v| v.as_bool()).unwrap_or(false);
                let keep_light = c.get("keep_lights").and_then(|v| v.as_bool()).unwrap_or(false);
                self.scene.objects.retain(|o| (keep_cam && o.kind == Kind::Camera) || (keep_light && o.kind == Kind::Light));
                self.scene.active = None;
                Ok(json!({"objects": self.scene.objects.iter().map(|o| o.name.clone()).collect::<Vec<_>>()}))
            }
            "demo" => {
                self.act(Action::Demo);
                Ok(json!({"objects": self.scene.objects.iter().map(|o| o.name.clone()).collect::<Vec<_>>()}))
            }
            "undo" => {
                let n = self.undo.len();
                self.act(Action::Undo);
                Ok(json!({"undone": n != self.undo.len()}))
            }
            "redo" => {
                let n = self.redo.len();
                self.act(Action::Redo);
                Ok(json!({"redone": n != self.redo.len()}))
            }
            "mode" => {
                let m = str_arg(c, "mode").ok_or("mode: object|edit|sculpt|paint")?;
                let m = Mode::from_name(m).ok_or_else(|| format!("unknown mode \"{m}\" (object|edit|sculpt|paint)"))?;
                if m != Mode::Object {
                    let i = self.target(c)?;
                    if self.brush_obj() != Some(i) && self.edit.as_ref().map(|e| e.obj) != Some(i) {
                        self.set_mode(Mode::Object)?;
                    }
                    self.select_only(i);
                }
                self.set_mode(m)?;
                Ok(json!({"mode": mode_name(self.mode()), "object": self.scene.active_obj().map(|o| o.name.clone())}))
            }
            "sculpt" => self.mcp_sculpt(c, undo),
            "bone" | "bones" => self.mcp_bone(c, undo),
            "pose" => self.mcp_pose(c, undo),
            "parent" | "unparent" => {
                let mut idx = Vec::new();
                if let Some(a) = c.get("names").and_then(|n| n.as_array()) {
                    for n in a.iter().filter_map(|v| v.as_str()) {
                        idx.push(self.scene.find(n).ok_or_else(|| format!("no object named \"{n}\""))?);
                    }
                } else {
                    idx.push(self.target(c)?);
                }
                let target = str_arg(c, "armature").or_else(|| str_arg(c, "parent"));
                if action == "unparent" || c.get("clear").and_then(|v| v.as_bool()).unwrap_or(false) || (target.is_none() && c.get("parent").map_or(false, |v| v.is_null())) {
                    self.undo_point(undo);
                    self.scene.update_parents();
                    for &i in &idx {
                        self.scene.objects[i].skin = None;
                        self.scene.objects[i].touch();
                        self.scene.set_parent(i, None)?;
                    }
                    return Ok(json!({"unparented": idx.iter().map(|&i| self.scene.objects[i].name.clone()).collect::<Vec<_>>()}));
                }
                let an = target.ok_or("parent needs parent (name of the parent object; an armature binds meshes to its bones)")?;
                let ai = self.scene.find(an).ok_or_else(|| format!("no object named \"{an}\""))?;
                let skin = self.scene.objects[ai].armature.is_some() && !c.get("object").and_then(|v| v.as_bool()).unwrap_or(false) && idx.iter().all(|&i| self.scene.objects[i].mesh.is_some());
                if !skin {
                    // Plain parenting: children keep their place and follow the parent.
                    self.undo_point(undo);
                    self.scene.update_parents();
                    for &i in &idx {
                        self.scene.set_parent(i, Some(ai))?;
                    }
                    return Ok(json!({"parented": idx.iter().map(|&i| self.scene.objects[i].name.clone()).collect::<Vec<_>>(), "parent": an, "note": "Children keep their place and move, turn and scale with the parent (also when it is animated). Their keyframes are relative to the parent."}));
                }
                if let Some(&bad) = idx.iter().find(|&&i| self.scene.objects[i].mesh.is_none()) {
                    return Err(format!("\"{}\" is not a mesh", self.scene.objects[bad].name));
                }
                self.undo_point(undo);
                let n = self.parent_to_armature(&idx, ai)?;
                let a = self.scene.objects[ai].armature.as_ref().unwrap();
                // How many vertices each bone mostly drives, to help check the binding.
                let mut counts = vec![0usize; a.bones.len()];
                for &i in &idx {
                    if let Some(sk) = &self.scene.objects[i].skin {
                        for ws in &sk.weights {
                            if let Some(w) = ws.first() {
                                counts[w.0 as usize] += 1;
                            }
                        }
                    }
                }
                let per_bone: Map<String, Value> = a.bones.iter().zip(&counts).filter(|(_, c)| **c > 0).map(|(b, c)| (b.name.clone(), json!(c))).collect();
                Ok(json!({"parented": n, "armature": an, "weights": "automatic", "vertices_per_bone": per_bone}))
            }
            "sculpt_detail" | "add_detail" => {
                let i = self.target(c)?;
                let levels = c.get("levels").and_then(|v| v.as_u64()).unwrap_or(1).clamp(1, 3);
                let prev = (self.sculpt_obj, self.paint_obj);
                self.sculpt_obj = Some(i);
                self.paint_obj = None;
                let mut n = 0;
                let mut res = Ok(());
                for _ in 0..levels {
                    match self.sculpt_add_detail() {
                        Ok(v) => n = v,
                        Err(e) => {
                            res = Err(e);
                            break;
                        }
                    }
                    if !undo {
                        // In a batch the whole batch is one undo step.
                        self.undo.pop();
                    }
                }
                (self.sculpt_obj, self.paint_obj) = prev;
                res?;
                self.validate_modes();
                Ok(json!({"object": self.scene.objects[i].name, "vertices": n}))
            }
            "paint" => self.mcp_paint(c, undo),
            "texture" => self.mcp_texture(c, undo),
            "import_image" | "image" => self.mcp_import_image(c, undo),
            "import_model" | "import" | "import_file" => {
                let src = str_arg(c, "file").or_else(|| str_arg(c, "url")).or_else(|| str_arg(c, "path")).ok_or("import_model needs file or url")?.to_string();
                let src = if src.starts_with("http") || std::path::Path::new(&src).is_absolute() || crate::files::docs_dir().join(&src).exists() {
                    src
                } else {
                    crate::model_import::list_models().into_iter().find(|p| p.ends_with(&src)).unwrap_or(src)
                };
                self.undo_point(undo);
                let r = self.import_model(&src)?;
                self.act(Action::FrameSel);
                let names: Vec<String> = self.scene.objects.iter().filter(|o| o.selected).take(30).map(|o| o.name.clone()).collect();
                Ok(json!({"imported": r, "from": src, "objects": names}))
            }
            "export_glb" | "glb" => {
                let n = str_arg(c, "name").map(String::from).or_else(|| self.current_file.clone()).unwrap_or_else(|| "Zalinius".into());
                let sel = c.get("selected").and_then(|v| v.as_bool()).unwrap_or(false);
                let p = self.export_glb_named(&n, sel)?;
                Ok(json!({"exported": p.display().to_string(), "format": "glb"}))
            }
            "roblox_check" | "check" => Ok(json!({"issues": self.roblox_check()})),
            "ui" | "ui_creator" | "gui" | "screen_gui" => self.mcp_ui(c),
            "surface" | "texture_preset" | "pattern" => self.mcp_surface(c, undo),
            "custom_shape" | "sweep" | "lathe" | "extrude_shape" => {
                let mut c2 = c.clone();
                if c2.get("type").is_none() && action != "custom_shape" {
                    c2["type"] = json!(if action == "extrude_shape" { "extrude" } else { action.as_str() });
                }
                self.mcp_custom_shape(&c2, undo)
            }
            "animate" | "animation" | "anim_preset" => self.mcp_animate(c, undo),
            "boolean" | "bool" | "cut" | "csg" => {
                let t = str_arg(c, "target").or(str_arg(c, "object")).or(str_arg(c, "name")).ok_or("boolean needs target and cutters")?;
                let ti = self.scene.find(t).ok_or(format!("no object named \"{t}\""))?;
                let cut = self.mcp_names(c, &["cutters", "cutter", "with", "objects"])?;
                if cut.is_empty() {
                    return Err("boolean needs cutters: [names]".into());
                }
                let op = crate::csg::BoolOp::parse(str_arg(c, "op").or(str_arg(c, "operation")).unwrap_or("difference"));
                self.edit = None;
                self.scene.deselect_all();
                for &k in &cut {
                    self.scene.objects[k].selected = true;
                }
                self.scene.objects[ti].selected = true;
                self.scene.active = Some(ti);
                let msg = self.boolean_op(op)?;
                if c.get("keep_cutters").and_then(|v| v.as_bool()).unwrap_or(false) {
                    for &k in &cut {
                        self.scene.objects[k].visible = true;
                    }
                }
                let m = self.scene.objects[ti].mesh.as_ref().map(|m| (m.verts.len(), m.faces.len())).unwrap_or((0, 0));
                Ok(json!({"result": msg, "object": t, "vertices": m.0, "faces": m.1}))
            }
            "join_objects" | "join_into" | "merge_objects" => {
                let t = str_arg(c, "target").or(str_arg(c, "object")).ok_or("join_objects needs target and objects")?;
                let ti = self.scene.find(t).ok_or(format!("no object named \"{t}\""))?;
                let others = self.mcp_names(c, &["objects", "names", "with"])?;
                self.edit = None;
                self.scene.deselect_all();
                for &k in &others {
                    self.scene.objects[k].selected = true;
                }
                self.scene.objects[ti].selected = true;
                self.scene.active = Some(ti);
                Ok(json!({"result": self.join_objects()?, "object": t}))
            }
            "set_origin" | "origin" => {
                let ids = self.mcp_names(c, &["objects", "names", "object", "name"])?;
                if !ids.is_empty() {
                    self.scene.deselect_all();
                    for &k in &ids {
                        self.scene.objects[k].selected = true;
                    }
                }
                use crate::obj_tools::OriginTo::*;
                let to = match str_arg(c, "to").or(str_arg(c, "type")).unwrap_or("geometry").to_ascii_lowercase().as_str() {
                    "cursor" | "3d_cursor" => Cursor,
                    "bottom" | "floor" | "base" => Bottom,
                    "geometry_to_origin" | "center_mesh" => GeometryToOrigin,
                    _ => Geometry,
                };
                self.edit = None;
                Ok(json!({"result": self.set_origin(to)?}))
            }
            "apply_transform" | "apply_scale" | "apply" => {
                let ids = self.mcp_names(c, &["objects", "names", "object", "name"])?;
                if !ids.is_empty() {
                    self.scene.deselect_all();
                    for &k in &ids {
                        self.scene.objects[k].selected = true;
                    }
                }
                let b = |k: &str, d: bool| c.get(k).and_then(|v| v.as_bool()).unwrap_or(d);
                let only_scale = action == "apply_scale";
                self.edit = None;
                Ok(json!({"result": self.apply_xform(b("location", !only_scale), b("rotation", !only_scale), b("scale", true))?}))
            }
            "cursor" | "3d_cursor" | "snap" => {
                if let Some(p) = c.get("location").or(c.get("position")) {
                    self.cursor3d = vec3_of(p)?;
                } else if let Some(t) = str_arg(c, "to") {
                    use crate::obj_tools::SnapTo::*;
                    let w = match t.to_ascii_lowercase().as_str() {
                        "selected" | "selection" | "cursor_to_selected" => CursorToSelected,
                        "selection_to_cursor" | "move_selection" => SelectionToCursor,
                        "grid" | "selection_to_grid" => SelectionToGrid,
                        _ => CursorToOrigin,
                    };
                    self.snap(w)?;
                }
                let p = self.cursor3d;
                Ok(json!({"cursor": [p.x, p.y, p.z]}))
            }
            "generate_mesh" | "meshgen" | "mesh_generator" => self.mcp_generate_mesh(c, undo),
            "roblox_mesh" | "join" | "join_meshes" => self.mcp_roblox_mesh(c, undo),
            "keyframe_edit" | "keyframes" => self.mcp_keyframe_edit(c, undo),
            "anim_editor" | "editor" => {
                let v = str_arg(c, "editor").or_else(|| str_arg(c, "view")).ok_or("editor: timeline|dope_sheet|graph")?;
                self.anim_view = anim_view_of(v)?;
                if c.get("show").and_then(|v| v.as_bool()).unwrap_or(true) && self.ws != Workspace::Animation && self.lay.timeline.h < 120.0 {
                    self.act(Action::Ws(Workspace::Animation));
                    self.anim_view = anim_view_of(v)?;
                }
                Ok(json!({"editor": anim_view_name(self.anim_view), "label": self.anim_view.label()}))
            }
            "theme" => {
                let t = c.get("theme").or_else(|| c.get("name")).or_else(|| c.get("index"));
                if let Some(t) = t {
                    self.set_theme_value(t)?;
                }
                Ok(json!({"theme": crate::gfx::THEMES[crate::gfx::theme_index()].name, "dark": crate::gfx::Theme::dark(), "available": crate::gfx::THEMES.iter().map(|t| t.name).collect::<Vec<_>>()}))
            }
            _ => Err(format!("unknown action \"{action}\". Valid: {}", ACTIONS.join(", "))),
        }
    }

    fn mcp_edit(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        let i = self.target(c)?;
        let m = self.scene.objects[i].mesh.clone().ok_or("edit needs a mesh object")?;
        let nv = m.verts.len();
        // Selection
        let mut sel = vec![false; nv];
        match c.get("select") {
            None => {
                // Keep the UI's Edit Mode selection if it is on this object, else everything.
                match &self.edit {
                    Some(e) if e.obj == i && e.sel.len() == nv => sel = e.sel.clone(),
                    _ => sel.iter_mut().for_each(|s| *s = true),
                }
            }
            Some(Value::String(s)) if s == "all" => sel.iter_mut().for_each(|s| *s = true),
            Some(Value::String(s)) if s == "none" => {}
            Some(Value::Array(a)) => {
                for x in a {
                    let k = x.as_u64().ok_or("select: vertex indices must be integers")? as usize;
                    *sel.get_mut(k).ok_or_else(|| format!("vertex {k} out of range (0..{})", nv.saturating_sub(1)))? = true;
                }
            }
            Some(Value::Object(o)) => {
                if let Some(a) = o.get("verts").and_then(|v| v.as_array()) {
                    for x in a {
                        let k = x.as_u64().ok_or("verts must be integers")? as usize;
                        *sel.get_mut(k).ok_or_else(|| format!("vertex {k} out of range"))? = true;
                    }
                }
                if let Some(a) = o.get("faces").and_then(|v| v.as_array()) {
                    for x in a {
                        let k = x.as_u64().ok_or("faces must be integers")? as usize;
                        let f = m.faces.get(k).ok_or_else(|| format!("face {k} out of range (0..{})", m.faces.len().saturating_sub(1)))?;
                        for &v in f {
                            sel[v as usize] = true;
                        }
                    }
                }
                if let Some(n) = o.get("normal") {
                    let n = vec3_of(n)?.normalize_or_zero();
                    let th = o.get("threshold").and_then(num).unwrap_or(0.9);
                    for f in &m.faces {
                        if m.face_normal(f).dot(n) >= th {
                            for &v in f {
                                sel[v as usize] = true;
                            }
                        }
                    }
                }
            }
            _ => return Err("select must be \"all\", [vertex indices] or {faces|verts|normal}".into()),
        }
        if !sel.iter().any(|s| *s) {
            return Err("selection is empty".into());
        }
        let op = str_arg(c, "op").unwrap_or("transform").to_ascii_lowercase();
        self.undo_point(undo);
        let o = &mut self.scene.objects[i];
        let mesh = o.mesh.as_mut().unwrap();
        let new_sel = match op.as_str() {
            "extrude" => mesh::extrude(mesh, &sel),
            "subdivide" => mesh::subdivide(mesh, &sel),
            "delete" | "delete_verts" => {
                mesh::delete_verts(mesh, &sel);
                vec![false; mesh.verts.len()]
            }
            "delete_faces" => {
                mesh::delete_faces(mesh, &sel);
                vec![false; mesh.verts.len()]
            }
            "merge" => mesh::merge_center(mesh, &sel),
            "fill" => {
                if !mesh::fill(mesh, &sel) {
                    return Err("fill needs 2 or more selected vertices".into());
                }
                sel.clone()
            }
            "flip" => {
                mesh::flip_normals(mesh, &sel);
                sel.clone()
            }
            "transform" | "move" | "select" => sel.clone(),
            other => {
                let Some(eop) = crate::edit::EditOp::parse(other) else {
                    return Err(format!("unknown edit op \"{op}\". Ops: {}", crate::edit::EditOp::ALL.iter().map(|(_, k)| *k).collect::<Vec<_>>().join(", ")));
                };
                let num = |keys: &[&str]| keys.iter().find_map(|k| c.get(*k).and_then(|v| v.as_f64())).map(|v| v as f32);
                let (da, dn) = crate::edit::default_params(eop, mesh);
                let amount = num(&["amount", "width", "thickness", "distance", "angle", "factor", "offset"]).unwrap_or(da);
                let count = num(&["cuts", "steps", "count", "repeat", "segments", "seed"]).map(|v| v.max(0.0) as u32).unwrap_or(dn);
                let center = c.get("center").map(vec3_of).transpose()?.unwrap_or(Vec3::ZERO);
                if eop == crate::edit::EditOp::Separate {
                    let part = crate::modeling::separate(mesh, &sel).ok_or("separate needs selected faces")?;
                    o.touch();
                    let mut no = o.clone();
                    no.name = self.scene.unique_name(&format!("{}.001", self.scene.objects[i].name));
                    no.mesh = Some(part);
                    no.texture = None;
                    no.keys.clear();
                    no.selected = false;
                    no.touch();
                    let nn = no.name.clone();
                    self.scene.objects.push(no);
                    self.validate_edit();
                    return Ok(json!({"object": self.scene.objects[i].name, "op": op, "new_object": nn}));
                }
                if eop == crate::edit::EditOp::Spin {
                    let axis = c.get("axis").map(vec3_of).transpose()?.unwrap_or(Vec3::Z);
                    crate::modeling::spin(mesh, &sel, center, axis, amount, count.max(1))
                } else {
                    let (s2, msg) = crate::edit::run_op(mesh, eop, &sel, crate::edit::SelMode::Vert, amount, count, center);
                    if s2 == sel && matches!(eop, crate::edit::EditOp::Inset | crate::edit::EditOp::InsetIndividual | crate::edit::EditOp::Bevel | crate::edit::EditOp::LoopCut | crate::edit::EditOp::Bridge) && msg.starts_with("Select") {
                        return Err(msg);
                    }
                    s2
                }
            }
        };
        // Optional transform of the resulting selection (object space, about its centre).
        let picked: Vec<usize> = (0..mesh.verts.len()).filter(|&k| new_sel.get(k).copied().unwrap_or(false)).collect();
        if !picked.is_empty() {
            let center = picked.iter().map(|&k| mesh.verts[k]).sum::<Vec3>() / picked.len() as f32;
            let mv = c.get("move").map(vec3_of).transpose()?.unwrap_or(Vec3::ZERO);
            let sc = c.get("scale").map(vec3_of).transpose()?.unwrap_or(Vec3::ONE);
            let rt = c.get("rotate").map(vec3_of).transpose()?.unwrap_or(Vec3::ZERO);
            let q = Quat::from_euler(EulerRot::ZYX, rt.z.to_radians(), rt.y.to_radians(), rt.x.to_radians());
            if mv != Vec3::ZERO || sc != Vec3::ONE || rt != Vec3::ZERO {
                for &k in &picked {
                    let p = mesh.verts[k] - center;
                    mesh.verts[k] = center + q * (p * sc) + mv;
                }
            }
        }
        let (v, f) = (mesh.verts.len(), mesh.faces.len());
        o.touch();
        let name = o.name.clone();
        if let Some(e) = &mut self.edit {
            if e.obj == i {
                e.sel = new_sel.clone();
            }
        }
        Ok(json!({"object": name, "op": op, "selected_vertices": picked.len(), "selected": picked, "vertices": v, "faces": f}))
    }
}

pub fn unbase64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' | b' ' => continue,
            _ => return None,
        } as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}

pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for ch in data.chunks(3) {
        let b = [ch[0], *ch.get(1).unwrap_or(&0), *ch.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if ch.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if ch.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

// ---------------------------------------------------------------- sculpt / paint / animation helpers

fn mode_name(m: Mode) -> &'static str {
    match m {
        Mode::Object => "object",
        Mode::Edit => "edit",
        Mode::Sculpt => "sculpt",
        Mode::Paint => "paint",
        Mode::Pose => "pose",
    }
}

fn anim_view_of(n: &str) -> Result<AnimView, String> {
    match n.to_ascii_lowercase().replace(['-', ' '], "_").as_str() {
        "timeline" => Ok(AnimView::Timeline),
        "dope_sheet" | "dopesheet" | "dope" => Ok(AnimView::DopeSheet),
        "graph" | "graph_editor" | "curves" | "fcurves" => Ok(AnimView::Graph),
        _ => Err(format!("unknown editor \"{n}\" (timeline|dope_sheet|graph)")),
    }
}

fn anim_view_name(v: AnimView) -> &'static str {
    match v {
        AnimView::Timeline => "timeline",
        AnimView::DopeSheet => "dope_sheet",
        AnimView::Graph => "graph",
    }
}

fn interp_names() -> String {
    Interp::ALL.iter().map(|i| i.label().to_ascii_lowercase().replace(' ', "_")).collect::<Vec<_>>().join("|")
}

fn interp_name(i: Interp) -> String {
    i.label().to_ascii_lowercase().replace(' ', "_")
}

/// A list of [x,y,z] points (or a single point).
fn points_of(c: &Value) -> Result<Vec<Vec3>, String> {
    match c.get("points").or_else(|| c.get("point")).or_else(|| c.get("location")) {
        None => Err("points: [[x,y,z], ...] (world space) is required".into()),
        Some(Value::Array(a)) if !a.is_empty() && a[0].is_array() => a.iter().map(vec3_of).collect(),
        Some(v) => Ok(vec![vec3_of(v)?]),
    }
}

/// Resamples a polyline so consecutive points are at most `step` apart.
fn resample(pts: &[Vec3], step: f32, cap: usize) -> Vec<Vec3> {
    let mut out = vec![pts[0]];
    for w in pts.windows(2) {
        let d = (w[1] - w[0]).length();
        let n = ((d / step.max(1e-5)).ceil() as usize).max(1);
        for k in 1..=n {
            out.push(w[0].lerp(w[1], k as f32 / n as f32));
            if out.len() >= cap {
                return out;
            }
        }
    }
    out
}

impl App {
    fn set_theme_value(&mut self, t: &Value) -> Result<(), String> {
        let n = crate::gfx::THEMES.len();
        let i = match t {
            Value::Number(x) => x.as_u64().map(|v| v as usize).filter(|&v| v < n).ok_or_else(|| format!("theme index must be 0..{}", n - 1))?,
            Value::String(name) => crate::gfx::theme_by_name(name).ok_or_else(|| {
                format!("unknown theme \"{name}\" ({})", crate::gfx::THEMES.iter().map(|t| t.name).collect::<Vec<_>>().join(", "))
            })?,
            _ => return Err("theme: name or index".into()),
        };
        self.act(Action::Theme(i as u8));
        Ok(())
    }

    /// World-space size of object `i` (bounding box diagonal).
    fn world_size(&self, i: usize) -> f32 {
        let o = &self.scene.objects[i];
        o.mesh.as_ref().map(|m| {
            let (lo, hi) = m.bounds();
            ((hi - lo) * o.scale.abs()).length()
        }).unwrap_or(1.0).max(1e-3)
    }

    fn mcp_sculpt(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        let i = self.target(c)?;
        if self.scene.objects[i].mesh.is_none() {
            return Err("sculpt needs a mesh object".into());
        }
        let brush = match str_arg(c, "brush") {
            Some(b) => SculptBrush::from_name(b).ok_or_else(|| format!("unknown brush \"{b}\" (draw|inflate|smooth|grab|flatten|pinch)"))?,
            None => self.brushes.sculpt,
        };
        let pts = points_of(c)?;
        let radius_w = c.get("radius").and_then(num).unwrap_or(self.world_size(i) * 0.12).max(1e-4);
        let strength = c.get("strength").and_then(num).unwrap_or(self.brushes.sculpt_strength).clamp(0.0, 1.0);
        let invert = c.get("invert").and_then(|v| v.as_bool()).unwrap_or(false);
        let sym = c.get("symmetry").and_then(|v| v.as_bool()).unwrap_or(self.brushes.symmetry_x);
        let sc = self.scene.objects[i].scale.abs().max_element().max(1e-6);
        let r = radius_w / sc;
        self.undo_point(undo);
        let mut dabs = 0;
        let mut moved = 0;
        if brush == SculptBrush::Grab {
            let d = c.get("move").or_else(|| c.get("delta")).ok_or("grab needs move [x,y,z] (world space)")?;
            let d = vec3_of(d)?;
            let inv = self.scene.objects[i].matrix().inverse();
            let dl = inv.transform_vector3(d);
            for p in &pts {
                let lp = self.surface_point(i, *p);
                moved += self.grab_at(i, lp, r, dl, sym);
                dabs += 1;
            }
        } else {
            let pts = if pts.len() > 1 { resample(&pts, radius_w * 0.25, 4000) } else { pts };
            let nb = if brush == SculptBrush::Smooth { Some(crate::sculpt::mesh_neighbors(self.scene.objects[i].mesh.as_ref().unwrap())) } else { None };
            let repeat = c.get("repeat").and_then(|v| v.as_u64()).unwrap_or(1).clamp(1, 50);
            for _ in 0..repeat {
                for p in &pts {
                    let lp = self.surface_point(i, *p);
                    self.sculpt_dab(i, lp, r, brush, strength, invert, sym, nb.as_deref());
                    dabs += 1;
                }
            }
        }
        let o = &mut self.scene.objects[i];
        o.kind = Kind::Mesh;
        o.touch();
        let mut out = json!({"object": o.name, "brush": brush.label(), "dabs": dabs, "radius": radius_w, "vertices": o.mesh.as_ref().map_or(0, |m| m.verts.len())});
        if brush == SculptBrush::Grab {
            out["moved_vertices"] = json!(moved);
        }
        if o.mesh.as_ref().map_or(0, |m| m.verts.len()) < 1000 {
            out["hint"] = json!("Low vertex count: run sculpt_detail (or add a subsurf modifier and apply it) for smoother sculpting.");
        }
        Ok(out)
    }

    fn mcp_paint(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        let i = self.target(c)?;
        if self.scene.objects[i].mesh.is_none() {
            return Err("paint needs a mesh object".into());
        }
        let brush = match str_arg(c, "brush") {
            Some(b) => PaintBrush::from_name(b).ok_or_else(|| format!("unknown brush \"{b}\" (draw|soften|erase|fill)"))?,
            None if c.get("fill").and_then(|v| v.as_bool()).unwrap_or(false) => PaintBrush::Fill,
            None => PaintBrush::Draw,
        };
        let color = match c.get("color") {
            Some(v) => color_of(v)?,
            None => self.brushes.color,
        };
        let strength = c.get("strength").and_then(num).unwrap_or(1.0).clamp(0.0, 1.0);
        let radius_w = c.get("radius").and_then(num).unwrap_or(self.world_size(i) * 0.06).max(1e-4);
        let pts = if brush == PaintBrush::Fill {
            points_of(c).unwrap_or_else(|_| vec![self.scene.objects[i].pos])
        } else {
            points_of(c)?
        };
        self.undo_point(undo);
        let created = self.ensure_texture(i, false)?;
        let sc = self.scene.objects[i].scale.abs().max_element().max(1e-6);
        let r = radius_w / sc;
        let pts = if pts.len() > 1 && brush != PaintBrush::Fill { resample(&pts, radius_w * 0.25, 4000) } else { pts };
        let mut dabs = 0;
        for p in &pts {
            let lp = self.surface_point(i, *p);
            self.paint_dab(i, lp, r, brush, color, strength);
            dabs += 1;
            if brush == PaintBrush::Fill {
                break;
            }
        }
        if self.shading == Shading::Wire {
            self.shading = Shading::Solid;
        }
        let o = &self.scene.objects[i];
        Ok(json!({"object": o.name, "brush": brush.label(), "dabs": dabs, "radius": radius_w, "color": hex_of(color), "texture_created": created, "texture_size": o.texture.as_ref().map(|t| t.size)}))
    }

    pub(crate) fn mcp_generate_mesh_pub(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        self.mcp_generate_mesh(c, undo)
    }

    fn mcp_generate_mesh(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        use crate::meshgen::{names, Opts};
        let kind = ["type", "kind", "what", "generator", "shape", "preset"].iter().find_map(|k| str_arg(c, k)).ok_or_else(|| format!("generate_mesh needs type: {}", names()))?;
        let p = c.get("params").cloned().unwrap_or(json!({}));
        let get = |k: &str| c.get(k).or_else(|| p.get(k));
        let opts = Opts {
            seed: get("seed").and_then(|v| v.as_u64()).map(|v| v as u32).unwrap_or_else(|| (crate::scene::next_id() as u32).wrapping_mul(7919)),
            detail: get("detail").and_then(|v| v.as_u64()).unwrap_or(3).clamp(1, 5) as u32,
            size: get("size").or_else(|| get("height")).and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0) as f32,
            color: get("color").map(color_of).transpose()?,
            color2: get("color2").or_else(|| get("secondary_color")).map(color_of).transpose()?,
        };
        let at = c.get("location").or_else(|| c.get("position")).map(vec3_of).transpose()?;
        self.undo_point(undo);
        let i = self.generate_mesh(kind, &opts, str_arg(c, "name"), at)?;
        let mut c2 = c.clone();
        if let Some(m) = c2.as_object_mut() {
            for k in ["name", "color", "size", "type", "kind", "shape", "location", "position"] {
                m.remove(k);
            }
        }
        self.apply_props(i, &c2)?;
        self.select_only(i);
        let o = &self.scene.objects[i];
        let m = o.mesh.as_ref().unwrap();
        Ok(json!({"object": o.name, "seed": opts.seed, "triangles": crate::meshgen::tri_count(m), "note": "One mesh with its colours baked into a texture (a single Roblox MeshPart). Same seed = same shape; change seed for a new variation. Export with roblox_mesh op export."}))
    }

    /// Object indices from the first of `keys` that is given (a name or a list; group names expand).
    fn mcp_names(&self, c: &Value, keys: &[&str]) -> Result<Vec<usize>, String> {
        for k in keys {
            let Some(v) = c.get(*k) else { continue };
            let names: Vec<&str> = match v {
                Value::String(s) => vec![s.as_str()],
                Value::Array(a) => a.iter().filter_map(|x| x.as_str()).collect(),
                _ => continue,
            };
            let mut out = Vec::new();
            for n in names {
                let g = self.group_parts(n);
                if g.is_empty() {
                    out.push(self.scene.find(n).ok_or(format!("no object or group named \"{n}\""))?);
                } else {
                    out.extend(g);
                }
            }
            return Ok(out);
        }
        Ok(Vec::new())
    }

    fn mcp_roblox_mesh(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        let op = str_arg(c, "op").or(str_arg(c, "operation")).unwrap_or("export").to_ascii_lowercase();
        let max = c.get("max_triangles").and_then(|v| v.as_u64()).map(|v| v as usize).unwrap_or(crate::meshgen::ROBLOX_MAX_TRIS).clamp(100, crate::meshgen::ROBLOX_MAX_TRIS);
        let mut idx: Vec<usize> = Vec::new();
        if let Some(ns) = c.get("names").and_then(|v| v.as_array()) {
            for n in ns.iter().filter_map(|v| v.as_str()) {
                let g = self.group_parts(n);
                if g.is_empty() {
                    idx.push(self.scene.find(n).ok_or(format!("no object or group named \"{n}\""))?);
                } else {
                    idx.extend(g);
                }
            }
        } else if let Some(n) = str_arg(c, "group").or(str_arg(c, "object")).or(if op == "join" { None } else { str_arg(c, "name") }) {
            let g = self.group_parts(n);
            idx = if g.is_empty() { vec![self.scene.find(n).ok_or(format!("no object or group named \"{n}\""))?] } else { g };
        } else {
            idx = (0..self.scene.objects.len()).filter(|&i| self.scene.objects[i].selected).collect();
            if idx.is_empty() {
                idx = (0..self.scene.objects.len()).filter(|&i| self.scene.objects[i].mesh.is_some() && self.scene.objects[i].visible).collect();
            }
        }
        let file = str_arg(c, "file").or(str_arg(c, "new_name")).or(str_arg(c, "name")).map(|s| s.to_string()).unwrap_or_else(|| {
            idx.first().map(|&i| self.scene.objects[i].name.split('/').next().unwrap_or("Mesh").to_string()).unwrap_or_else(|| "Mesh".into())
        });
        match op.as_str() {
            "join" | "merge" | "combine" => {
                self.undo_point(undo);
                let (i, j) = self.join_into_one(&idx, &file, max)?;
                self.select_only(i);
                Ok(json!({"object": self.scene.objects[i].name, "joined": idx.len(), "triangles": j.tris, "reduced": j.reduced}))
            }
            "export" | "save" => {
                let j = self.join_meshes(&idx, max)?;
                let path = self.write_roblox_mesh(&j, &file)?;
                self.toast(format!("Roblox mesh saved: {} ({} triangles)", crate::files::nice_path(&path), j.tris));
                Ok(json!({"path": path.display().to_string(), "triangles": j.tris, "reduced_to_fit_roblox": j.reduced, "objects": idx.len(), "files": ["obj", "mtl", "png"], "note": "In Roblox Studio: Avatar/Home tab > Import 3D, pick the .obj (the .png texture next to it is applied). 1 m = 1 stud."}))
            }
            "info" | "check" => {
                let j = self.join_meshes(&idx, usize::MAX)?;
                Ok(json!({"objects": idx.len(), "triangles": j.tris, "roblox_limit": crate::meshgen::ROBLOX_MAX_TRIS, "fits": j.tris <= crate::meshgen::ROBLOX_MAX_TRIS}))
            }
            _ => Err("roblox_mesh op must be export, join or info".into()),
        }
    }

    fn mcp_import_image(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        use crate::image_import::{projection_of, role_of, Projection, Role, ROLES};
        let src = ["url", "source", "src", "image", "path", "file", "data"].iter().find_map(|k| str_arg(c, k)).ok_or("import_image needs \"url\" (a direct image link, e.g. from Google Images), \"file\" (a picture in the documents folder) or \"data\" (data:image/png;base64,...)")?;
        let on = ["on", "object", "target"].iter().find_map(|k| str_arg(c, k));
        let role = match str_arg(c, "role").or(str_arg(c, "as")) {
            Some(r) => role_of(r).ok_or(format!("role must be one of: {ROLES}"))?,
            None if on.is_some() => Role::Texture,
            None => Role::Plane,
        };
        let projection = match str_arg(c, "projection") {
            Some(p) => projection_of(p).ok_or("projection must be front, box or wrap")?,
            None => Projection::Front,
        };
        let size = c.get("size").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
        let target = match role {
            Role::Texture => {
                let n = on.or(str_arg(c, "name")).ok_or("role texture needs \"on\": the object to put the picture on")?;
                Some(self.scene.find(n).ok_or(format!("no object named \"{n}\""))?)
            }
            _ => None,
        };
        self.import_detail = c.get("detail").and_then(|v| v.as_u64()).unwrap_or(3).clamp(1, 5) as u32;
        self.import_depth = ["depth", "thickness", "height"].iter().find_map(|k| c.get(*k).and_then(|v| v.as_f64())).unwrap_or(0.0).max(0.0) as f32;
        self.undo_point(undo);
        let name = if role == Role::Texture { None } else { str_arg(c, "name") };
        let obj = self.import_image(src, role, projection, target, name, size)?;
        if role != Role::Texture {
            let i = self.scene.find(&obj).ok_or("import failed")?;
            let mut c2 = c.clone();
            if let Some(m) = c2.as_object_mut() {
                for k in ["name", "size", "color"] {
                    m.remove(k);
                }
            }
            self.apply_props(i, &c2)?;
        }
        Ok(json!({
            "object": obj,
            "role": format!("{role:?}").to_lowercase(),
            "downloading": true,
            "note": "The picture is downloading; it appears on the object in a moment (planes get the picture's shape). Take a screenshot after a second or two to check. If the link was a web page instead of an image, the import fails: use the image's own address."
        }))
    }

    fn mcp_texture(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        let i = self.target(c)?;
        if self.scene.objects[i].mesh.is_none() {
            return Err("textures need a mesh object".into());
        }
        let op = str_arg(c, "op").unwrap_or("create").to_ascii_lowercase();
        if let Some(sz) = c.get("size").and_then(|v| v.as_u64()) {
            if !(128..=4096).contains(&sz) {
                return Err("size must be 128..4096".into());
            }
            self.brushes.tex_size = sz as u32;
        }
        match op.as_str() {
            "create" | "new" | "clear" => {
                self.undo_point(undo);
                if let Some(v) = c.get("color") {
                    // The blank texture takes the object colour.
                    self.scene.objects[i].color = color_of(v)?;
                }
                self.ensure_texture(i, op != "create" || c.get("size").is_some() || c.get("color").is_some())?;
                let t = self.scene.objects[i].texture.as_ref().unwrap();
                Ok(json!({"object": self.scene.objects[i].name, "size": t.size}))
            }
            "remove" | "delete" => {
                self.undo_point(undo);
                let o = &mut self.scene.objects[i];
                let had = o.texture.take().is_some();
                o.tex_rev = next_id();
                if self.paint_obj == Some(i) {
                    self.paint_obj = None;
                }
                Ok(json!({"object": o.name, "removed": had}))
            }
            "save" | "save_png" | "export" => {
                let p = self.save_texture_png(i)?;
                Ok(json!({"path": p.display().to_string()}))
            }
            _ => Err(format!("unknown texture op \"{op}\" (create|clear|remove|save)")),
        }
    }

    fn mcp_keyframe_edit(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        let mut idx = Vec::new();
        if let Some(a) = c.get("names").and_then(|n| n.as_array()) {
            for n in a.iter().filter_map(|v| v.as_str()) {
                idx.push(self.scene.find(n).ok_or_else(|| format!("no object named \"{n}\""))?);
            }
        } else {
            idx.push(self.target(c)?);
        }
        let frames: Option<Vec<i32>> = match c.get("frames").or_else(|| c.get("frame")) {
            None => None,
            Some(Value::Array(a)) => Some(a.iter().map(|v| v.as_i64().map(|f| f as i32).ok_or("frames must be integers")).collect::<Result<_, _>>()?),
            Some(v) => Some(vec![v.as_i64().ok_or("frame must be an integer")? as i32]),
        };
        let pick = |f: i32| frames.as_ref().map_or(true, |fs| fs.contains(&f));
        let op = str_arg(c, "op").unwrap_or(if c.get("interpolation").is_some() { "interpolation" } else { "list" }).to_ascii_lowercase();
        let mut changed = 0;
        match op.as_str() {
            "list" | "get" => {}
            "delete" | "remove" => {
                self.undo_point(undo);
                for &i in &idx {
                    let o = &mut self.scene.objects[i];
                    let n = o.keys.len();
                    o.keys.retain(|k| !pick(k.frame));
                    changed += n - o.keys.len();
                }
            }
            "interpolation" | "interp" => {
                let n = str_arg(c, "interpolation").or_else(|| str_arg(c, "interp")).ok_or_else(|| format!("interpolation: {}", interp_names()))?;
                let ip = Interp::from_name(n).ok_or_else(|| format!("unknown interpolation \"{n}\" ({})", interp_names()))?;
                self.undo_point(undo);
                for &i in &idx {
                    for k in self.scene.objects[i].keys.iter_mut().filter(|k| pick(k.frame)) {
                        k.interp = ip;
                        changed += 1;
                    }
                }
            }
            "move" | "offset" => {
                let off = c.get("offset").and_then(|v| v.as_i64()).ok_or("move needs offset (frames)")? as i32;
                self.undo_point(undo);
                for &i in &idx {
                    let o = &mut self.scene.objects[i];
                    let (mut mv, keep): (Vec<Key>, Vec<Key>) = o.keys.drain(..).partition(|k| pick(k.frame));
                    changed += mv.len();
                    mv.iter_mut().for_each(|k| k.frame += off);
                    // Moved keys win over keys already at the target frames.
                    let mut keys: Vec<Key> = keep.into_iter().filter(|k| !mv.iter().any(|m| m.frame == k.frame)).collect();
                    keys.append(&mut mv);
                    o.keys = keys;
                    o.keys.sort_by_key(|k| k.frame);
                }
            }
            "set" | "value" => {
                // Set one channel value on the picked keys.
                let ch = str_arg(c, "channel").ok_or("set needs channel (location.x .. scale.z) and value")?;
                let chi = channel_index(ch)?;
                let v = c.get("value").and_then(num).ok_or("set needs value")?;
                self.undo_point(undo);
                for &i in &idx {
                    for k in self.scene.objects[i].keys.iter_mut().filter(|k| pick(k.frame)) {
                        k.set_channel(chi, v);
                        changed += 1;
                    }
                }
            }
            _ => return Err(format!("unknown op \"{op}\" (list|delete|interpolation|move|set)")),
        }
        let fr = self.frame;
        self.set_frame(fr);
        let objs: Vec<Value> = idx.iter().map(|&i| {
            let o = &self.scene.objects[i];
            json!({"name": o.name, "keyframes": o.keys.iter().map(key_json).collect::<Vec<_>>()})
        }).collect();
        Ok(json!({"op": op, "changed": changed, "objects": objs}))
    }
}

fn armature_from_json(v: &Value) -> Result<crate::rig::Armature, String> {
    use crate::rig::{Armature, Bone};
    let arr = v.as_array().ok_or("bones must be an array of {name, head, tail, parent}")?;
    if arr.is_empty() {
        return Err("bones is empty".into());
    }
    let mut a = Armature { bones: Vec::new(), pose: Vec::new(), in_front: true };
    for (k, b) in arr.iter().enumerate() {
        let name = str_arg(b, "name").map(|s| s.to_string()).unwrap_or_else(|| format!("Bone.{k:03}"));
        if a.find(&name).is_some() {
            return Err(format!("duplicate bone name \"{name}\""));
        }
        let parent = match str_arg(b, "parent") {
            Some(p) => Some(a.find(p).ok_or_else(|| format!("bone \"{name}\": parent \"{p}\" must be listed before it"))?),
            None => None,
        };
        let connected = b.get("connected").and_then(|v| v.as_bool()).unwrap_or(false) && parent.is_some();
        let head = match (b.get("head"), parent) {
            (Some(h), _) => vec3_of(h)?,
            (None, Some(p)) => a.bones[p].tail,
            (None, None) => return Err(format!("bone \"{name}\" needs head")),
        };
        let head = if connected { a.bones[parent.unwrap()].tail } else { head };
        let tail = vec3_of(b.get("tail").ok_or_else(|| format!("bone \"{name}\" needs tail"))?)?;
        if (tail - head).length() < 1e-4 {
            return Err(format!("bone \"{name}\" has zero length"));
        }
        let mut bone = Bone::new(&name, head, tail, parent, connected);
        bone.roll = b.get("roll").and_then(num).unwrap_or(0.0);
        bone.deform = b.get("deform").and_then(|v| v.as_bool()).unwrap_or(true);
        a.bones.push(bone);
    }
    a.sync_pose();
    Ok(a)
}

impl App {
    fn arm_target(&self, c: &Value) -> Result<usize, String> {
        let i = match str_arg(c, "name").or_else(|| str_arg(c, "armature")) {
            Some(n) => self.scene.find(n).ok_or_else(|| format!("no object named \"{n}\""))?,
            None => self
                .rig
                .as_ref()
                .map(|r| r.obj)
                .or(self.scene.active)
                .filter(|&i| self.scene.objects.get(i).map_or(false, |o| o.armature.is_some()))
                .or_else(|| self.scene.objects.iter().position(|o| o.armature.is_some()))
                .ok_or("no armature in the scene (create type armature)")?,
        };
        if self.scene.objects[i].armature.is_none() {
            return Err(format!("\"{}\" is not an armature", self.scene.objects[i].name));
        }
        Ok(i)
    }

    fn bones_json(&self, i: usize) -> Value {
        let o = &self.scene.objects[i];
        let a = o.armature.as_ref().unwrap();
        let m = o.matrix();
        let j = a.posed_joints();
        json!(a.bones.iter().enumerate().map(|(k, b)| json!({
            "name": b.name, "parent": b.parent.map(|p| a.bones[p].name.clone()), "connected": b.connected,
            "head": v3j(b.head), "tail": v3j(b.tail),
            "world_head": v3j(m.transform_point3(j[k].0)), "world_tail": v3j(m.transform_point3(j[k].1)),
            "pose_rotation": v3j(a.pose.get(k).map_or(Vec3::ZERO, |p| p.rot)),
        })).collect::<Vec<_>>())
    }

    fn mcp_bone(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        let i = self.arm_target(c)?;
        let op = str_arg(c, "op").unwrap_or("list").to_ascii_lowercase();
        let a = self.scene.objects[i].armature.clone().unwrap();
        let bone_name = str_arg(c, "bone").or_else(|| str_arg(c, "bone_name"));
        let find = |n: &str| a.find(n).ok_or_else(|| format!("no bone \"{n}\" (bones: {})", a.bones.iter().map(|b| b.name.as_str()).collect::<Vec<_>>().join(", ")));
        let mut a2 = a.clone();
        match op.as_str() {
            "list" | "get" => return Ok(json!({"armature": self.scene.objects[i].name, "bones": self.bones_json(i)})),
            "add" | "extrude" => {
                let name = a2.unique_bone_name(bone_name.unwrap_or("Bone"));
                let from = str_arg(c, "extrude_from").or_else(|| if op == "extrude" { str_arg(c, "from") } else { None });
                let parent = match from.or_else(|| str_arg(c, "parent")) {
                    Some(p) => Some(find(p)?),
                    None => None,
                };
                let connected = from.is_some() || c.get("connected").and_then(|v| v.as_bool()).unwrap_or(false) && parent.is_some();
                let head = match (connected, c.get("head")) {
                    (true, _) => a2.bones[parent.unwrap()].tail,
                    (false, Some(h)) => vec3_of(h)?,
                    (false, None) => parent.map(|p| a2.bones[p].tail).ok_or("add needs head (or a parent / extrude_from)")?,
                };
                let tail = vec3_of(c.get("tail").ok_or("add needs tail")?)?;
                if (tail - head).length() < 1e-4 {
                    return Err("bone has zero length".into());
                }
                let mut b = crate::rig::Bone::new(&name, head, tail, parent, connected);
                b.roll = c.get("roll").and_then(num).unwrap_or(0.0);
                a2.bones.push(b);
                a2.sync_pose();
            }
            "set" | "edit" => {
                let k = find(bone_name.ok_or("set needs bone")?)?;
                if let Some(n) = str_arg(c, "new_name") {
                    if a2.find(n).map_or(false, |x| x != k) {
                        return Err(format!("bone name \"{n}\" is taken"));
                    }
                    a2.bones[k].name = n.to_string();
                }
                if let Some(v) = c.get("head") {
                    a2.bones[k].head = vec3_of(v)?;
                    if a2.bones[k].connected {
                        if let Some(p) = a2.bones[k].parent {
                            a2.bones[p].tail = a2.bones[k].head;
                        }
                    }
                }
                if let Some(v) = c.get("tail") {
                    a2.bones[k].tail = vec3_of(v)?;
                }
                if let Some(v) = c.get("roll").and_then(num) {
                    a2.bones[k].roll = v;
                }
                if let Some(v) = c.get("deform").and_then(|v| v.as_bool()) {
                    a2.bones[k].deform = v;
                }
                match c.get("parent") {
                    Some(Value::Null) => {
                        a2.bones[k].parent = None;
                        a2.bones[k].connected = false;
                    }
                    Some(Value::String(p)) => {
                        let pi = find(p)?;
                        if pi >= k {
                            return Err("a parent must come before its child in the bone list (re-create the armature to reorder)".into());
                        }
                        a2.bones[k].parent = Some(pi);
                    }
                    _ => {}
                }
                if let Some(v) = c.get("connected").and_then(|v| v.as_bool()) {
                    a2.bones[k].connected = v && a2.bones[k].parent.is_some();
                }
                a2.fix_connected();
                if a2.bones[k].length() < 1e-4 {
                    return Err("bone would have zero length".into());
                }
            }
            "remove" | "delete" => {
                let k = find(bone_name.ok_or("remove needs bone")?)?;
                if a2.bones.len() == 1 {
                    return Err("an armature needs at least one bone".into());
                }
                let mut del = vec![false; a2.bones.len()];
                del[k] = true;
                self.undo_point(undo);
                let prev = self.rig.take();
                self.rig = Some(crate::rig::RigState { obj: i, edit: true, head: del.clone(), tail: del, active: None, from_pose: false });
                self.rig_delete_quiet();
                self.rig = prev;
                self.validate_rig();
                return Ok(json!({"removed": a.bones[k].name, "bones": self.bones_json(i)}));
            }
            _ => return Err(format!("unknown op \"{op}\" (list|add|set|remove)")),
        }
        self.undo_point(undo);
        let o = &mut self.scene.objects[i];
        o.armature = Some(a2);
        o.touch();
        self.validate_rig();
        Ok(json!({"armature": self.scene.objects[i].name, "bones": self.bones_json(i)}))
    }

    fn mcp_pose(&mut self, c: &Value, undo: bool) -> Result<Value, String> {
        let i = self.arm_target(c)?;
        let mut a = self.scene.objects[i].armature.clone().unwrap();
        a.sync_pose();
        let delta = c.get("delta").and_then(|v| v.as_bool()).unwrap_or(false);
        let find = |a: &crate::rig::Armature, n: &str| a.find(n).ok_or_else(|| format!("no bone \"{n}\" (bones: {})", a.bones.iter().map(|b| b.name.as_str()).collect::<Vec<_>>().join(", ")));
        match c.get("reset") {
            Some(Value::Bool(true)) => a.pose.iter_mut().for_each(|p| *p = crate::rig::BonePose::default()),
            Some(Value::Array(l)) => {
                for n in l.iter().filter_map(|v| v.as_str()) {
                    let k = find(&a, n)?;
                    a.pose[k] = crate::rig::BonePose::default();
                }
            }
            Some(Value::String(n)) => {
                let k = find(&a, n)?;
                a.pose[k] = crate::rig::BonePose::default();
            }
            _ => {}
        }
        let mut items: Vec<(String, Value)> = Vec::new();
        if let Some(Value::Object(m)) = c.get("bones") {
            items.extend(m.iter().map(|(k, v)| (k.clone(), v.clone())));
        }
        if let Some(b) = str_arg(c, "bone") {
            items.push((b.to_string(), c.clone()));
        }
        let mut changed = Vec::new();
        for (n, v) in &items {
            let k = find(&a, n)?;
            let p = &mut a.pose[k];
            for (key, f) in [("rotation", 0), ("location", 1), ("scale", 2)] {
                if let Some(x) = v.get(key) {
                    let x = vec3_of(x).map_err(|e| format!("{n}.{key}: {e}"))?;
                    let slot = match f {
                        0 => &mut p.rot,
                        1 => &mut p.loc,
                        _ => &mut p.scale,
                    };
                    *slot = match (delta, f) {
                        (true, 2) => *slot * x,
                        (true, _) => *slot + x,
                        _ => x,
                    };
                }
            }
            changed.push(n.clone());
        }
        self.undo_point(undo);
        let frame = c.get("keyframe").and_then(|v| v.as_i64()).map(|f| f as i32);
        let o = &mut self.scene.objects[i];
        o.armature = Some(a);
        o.touch();
        if let Some(f) = frame {
            o.insert_key(f);
            if let Some(ip) = str_arg(c, "interpolation").and_then(Interp::from_name) {
                if let Some(k) = o.keys.iter_mut().find(|k| k.frame == f) {
                    k.interp = ip;
                }
            }
            if self.frame_end < f {
                self.frame_end = f;
            }
        } else if self.autokey {
            let f = self.frame;
            o.insert_key(f);
        }
        let o = &self.scene.objects[i];
        let m = o.matrix();
        let a = o.armature.as_ref().unwrap();
        let j = a.posed_joints();
        let tips: Map<String, Value> = a.bones.iter().zip(&j).filter(|(b, _)| changed.contains(&b.name) || changed.is_empty()).map(|(b, (_, t))| (b.name.clone(), v3j(m.transform_point3(*t)))).collect();
        Ok(json!({"armature": o.name, "posed": changed, "keyframe": frame, "world_tails": tips}))
    }
}

fn channel_index(n: &str) -> Result<usize, String> {
    let n = n.to_ascii_lowercase().replace(['_', ' '], ".");
    let (a, b) = n.split_once('.').ok_or("channel like \"location.z\"")?;
    let base = match a {
        "location" | "loc" | "pos" | "position" => 0,
        "rotation" | "rot" => 3,
        "scale" => 6,
        _ => return Err(format!("unknown channel \"{n}\"")),
    };
    let ax = match b {
        "x" => 0,
        "y" => 1,
        "z" => 2,
        _ => return Err(format!("unknown axis in \"{n}\"")),
    };
    Ok(base + ax)
}

fn key_json(k: &Key) -> Value {
    json!({"frame": k.frame, "location": v3j(k.pos), "rotation": v3j(k.rot), "scale": v3j(k.scale), "interpolation": interp_name(k.interp)})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b64() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        for t in [&b"Man"[..], b"Ma", b"M", b"hello world!!"] {
            assert_eq!(unbase64(&base64(t)).unwrap(), t);
        }
    }

    #[test]
    fn look_at_points_down_minus_z() {
        let r = look_rotation(vec3(0.0, -10.0, 0.0), Vec3::ZERO).unwrap();
        let q = Quat::from_euler(EulerRot::ZYX, r.z.to_radians(), r.y.to_radians(), r.x.to_radians());
        let f = q * vec3(0.0, 0.0, -1.0);
        assert!((f - Vec3::Y).length() < 1e-4, "{f:?}");
        let up = q * Vec3::Y;
        assert!(up.z > 0.9);
    }

    #[test]
    fn modifier_merge() {
        let m = modifier_kind("subsurf").unwrap();
        let m2 = merge_modifier(&m, &json!({"levels": 3})).unwrap();
        assert_eq!(m2, Modifier::Subsurf { levels: 3 });
        let a = merge_modifier(&modifier_kind("array").unwrap(), &json!({"count": 5, "offset": [0, 2, 0]})).unwrap();
        assert_eq!(a, Modifier::Array { count: 5, offset: [0.0, 2.0, 0.0] });
    }

    #[test]
    fn channels_and_resample() {
        assert_eq!(channel_index("location.z").unwrap(), 2);
        assert_eq!(channel_index("rotation_x").unwrap(), 3);
        assert_eq!(channel_index("scale.y").unwrap(), 7);
        assert!(channel_index("color.r").is_err());
        let r = resample(&[Vec3::ZERO, vec3(1.0, 0.0, 0.0)], 0.25, 100);
        assert_eq!(r.len(), 5);
        assert!((r[4] - vec3(1.0, 0.0, 0.0)).length() < 1e-6);
        assert!(anim_view_of("Dope Sheet").is_ok() && anim_view_of("graph").is_ok() && anim_view_of("x").is_err());
    }

    #[test]
    fn interpolation_endpoints() {
        for ip in Interp::ALL {
            assert!(ip.apply(0.0).abs() < 1e-4, "{:?}", ip);
            if ip != Interp::Constant {
                assert!((ip.apply(1.0) - 1.0).abs() < 1e-3, "{:?}", ip);
            }
            assert!(Interp::from_name(&interp_name(ip)) == Some(ip));
        }
    }
}
