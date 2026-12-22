//! Ready-made, detailed multi-part builds for people and AIs: houses with full
//! interiors, single rooms, furniture and outdoor props. Each build is a set of
//! named parts that share a group prefix ("House/Kitchen/Fridge/Door"), so the
//! whole thing can be moved, turned, recoloured or deleted with the `group`
//! command. Z is up, metres; a build stands on z = 0 at its location, and its
//! front faces -Y (toward the default camera) before `yaw` turns it.

use crate::mesh::{self, MeshData};
use crate::scene::{Kind, Object};
use macroquad::prelude::*;
use serde_json::Value;

/// One line per build, shown to AIs (help, inspect, errors).
pub const CATALOG: &str = "\
house (alias home, cabin, cottage; params: width 10, depth 8, floors 1-5, wall_height 3, roof gable|flat|none, interior true = furnished living room, bedroom, kitchen + dining, ceiling lights; stairs between floors; wall_color, roof_color, trim_color, floor_color), \
room (params type living_room|bedroom|kitchen|office|bathroom|dining, width, depth; open-front cutaway with walls, floor, furniture, light), \
furniture: table, chair, sofa, armchair, bed, nightstand, wardrobe, bookshelf, desk (with monitor), office_chair, tv, counter (kitchen counter with sink + stove), fridge, lamp (floor lamp), ceiling_light, rug, plant, toilet, bathtub, sink, \
outdoor: tree (oak), pine (pine tree), bush, rock, fence (length), street_lamp, bench, car, \
sports_car (alias supercar, lambo, race_car: low wedge body, glass canopy, big wheels with rims and brakes, lights, intakes, quad exhausts; color, wing true|false), crate, chest, sword, well, tower (castle tower), castle, bridge (length), obby (platform parkour course), shop (market stall), \
vehicles: truck (pickup), bus, airplane (alias plane, jet), helicopter, boat (speedboat), rocket (alias spaceship), ufo, train (locomotive + carriages, count), bike (motorbike), \
characters & animals: person (alias npc, character, human; shirt_color, pants_color, skin_color), robot, dog, cat, horse, bird, fish, \
city & nature: skyscraper (floors 12), apartment, road (length), traffic_light, mailbox, campfire, tent, mountain (size), flower, cactus, lighthouse, windmill, playground, fountain, \
blocks: stack (count 5, size 1, color or rainbow true, gap, twist degrees per block), block_pyramid (levels 4, size 1), brick_wall (length 6, height 2, brick size 0.5)";

/// The guide AIs get: what exists beyond the basic shapes and how to build well.
pub fn guide() -> Value {
    serde_json::json!({
        "build_rules": crate::buildtips::RULES,
        "builds": CATALOG,
        "how": "One command builds a whole detailed model: {action:'build', what:'house', location:[x,y,z], yaw:deg, params...}. Over the hosted link use {action:'prefab', preset:'House', position:[...], params:{interior:true, floors:2}} (any build name works as the preset).",
        "interiors": "Asked for a house/home/building with an inside, rooms or furniture? build house (interior is on by default) or build room type:... ; to show the inside, use group with op:'hide' on 'House/Roof' or build with roof:'none'.",
        "groups": "Every build's parts are named Group/Part. {action:'group', name:'House', op:'move'|'rotate'|'delete'|'duplicate'|'hide'|'show'|'color'|'list', offset|location|yaw|color}. Names in a group can be addressed one by one too.",
        "shapes": format!("create also makes: {}", crate::shapes::NAMES),
        "custom_shapes": format!("{{action:'custom_shape', type, name, color...}}: {}. sweep: points [[x,y,z],...] where the tube goes (smoothed through them), radius (one number, or a list from start to end). lathe: profile [[radius, height], ...] bottom to top, location. extrude: outline [[x, height], ...], depth. Use these instead of stacking many boxes for anything curved or round.", crate::aitools::SHAPES),
        "textures": format!("{{action:'surface', name (or names:[...]), pattern, color, color2, scale}}: a real texture on the part, sized in metres and lined up across faces, with fitting roughness/metal. Patterns: {}. Use it on every big surface (walls brick/concrete, floors planks/tiles, ground grass/dirt, metal parts metal/rust, roofs roof) so builds look finished, not plain.", crate::aitools::pattern_names()),
        "animation": format!("{{action:'animate', name (or names + stagger seconds), preset, start (frame), duration (frames) or seconds, repeat, amount, axis, pivot ('bottom'|'top'|'left'|'right'|'front'|'back' or [x,y,z]), ease}}. Presets: {}. Doors: preset door pivot 'left' amount 90. Wheels: spin axis 'x'. Vehicles: path with points (it faces where it goes). Chain several presets with later start frames. Characters: rig with preset Walk/Run/Jump/Wave/Dance... Then timeline play true.", crate::aitools::ANIMS),
        "tips": "Plan sizes in metres (door 2.1 m, ceiling 3 m, table 0.75 m, chair seat 0.45 m). Use place {name, on:'Table'} to set things on top of others, dimensions:[x,y,z] for exact sizes, group to move whole builds. Combine builds: a village = several houses + trees + fence + street_lamp. Screenshot to check."
    })
}

pub enum Sh {
    Box,
    Round(f32),
    Cyl(usize),
    Cone,
    Sphere,
    Ico,
    Wedge,
    Pyramid(usize),
    Tube(f32),
    /// A mesh in the frame's own coordinates (scale 1).
    Mesh(MeshData),
    /// A point light with this power (W).
    Light(f32),
}

pub struct Part {
    pub name: String,
    pub shape: Sh,
    pub pos: Vec3,
    pub rot: Vec3,
    pub size: Vec3,
    pub color: Color,
    pub rough: f32,
    pub metal: f32,
    pub emit: f32,
}

impl Part {
    fn rough(&mut self, v: f32) -> &mut Self {
        self.rough = v;
        self
    }
    fn metal(&mut self, v: f32) -> &mut Self {
        self.metal = v;
        self
    }
    fn emit(&mut self, v: f32) -> &mut Self {
        self.emit = v;
        self
    }
    /// Adds a local tilt (degrees), applied before the frame's yaw.
    fn tilt(&mut self, r: Vec3) -> &mut Self {
        self.rot += r;
        self
    }

    pub fn into_object(self, name: String) -> Object {
        let half = self.size / 2.0;
        let light = if let Sh::Light(e) = self.shape { Some(e) } else { None };
        let (kind, m, smooth, scale): (Kind, Option<MeshData>, bool, Vec3) = match self.shape {
            Sh::Box => (Kind::Cube, None, false, half),
            Sh::Round(r) => (Kind::Mesh, Some(crate::shapes::rounded_cube(r)), true, half),
            Sh::Cyl(n) => (Kind::Mesh, Some(mesh::cylinder(n, 1.0)), n > 12, half),
            Sh::Cone => (Kind::Mesh, Some(mesh::cylinder(32, 0.0)), true, half),
            Sh::Sphere => (Kind::Mesh, Some(mesh::uv_sphere(24, 12)), true, half),
            Sh::Ico => (Kind::Mesh, Some(mesh::ico_sphere(1)), false, half),
            Sh::Wedge => (Kind::Mesh, Some(crate::shapes::wedge()), false, half),
            Sh::Pyramid(n) => (Kind::Mesh, Some(crate::shapes::pyramid(n)), false, half),
            Sh::Tube(i) => (Kind::Mesh, Some(crate::shapes::tube(32, i)), true, half),
            Sh::Mesh(m) => (Kind::Mesh, Some(m), false, Vec3::ONE),
            Sh::Light(_) => (Kind::Light, None, false, Vec3::ONE),
        };
        let mut o = Object::new(name, kind);
        if let Some(m) = m {
            o.mesh = Some(m);
        }
        o.smooth = smooth;
        o.pos = self.pos;
        o.rot = self.rot;
        o.scale = scale;
        o.color = self.color;
        o.roughness = self.rough;
        o.metallic = self.metal;
        o.emission = self.emit;
        if let Some(e) = light {
            o.energy = e;
            o.radius = 0.2;
        }
        o
    }
}

pub struct B {
    pub parts: Vec<Part>,
    org: Vec3,
    yaw: f32,
    pre: String,
}

fn rotz(v: Vec3, deg: f32) -> Vec3 {
    let (s, c) = deg.to_radians().sin_cos();
    vec3(v.x * c - v.y * s, v.x * s + v.y * c, v.z)
}

impl B {
    pub fn new(org: Vec3, yaw: f32) -> B {
        B { parts: Vec::new(), org, yaw, pre: String::new() }
    }
    fn add(&mut self, name: &str, sh: Sh, c: Vec3, size: Vec3, col: Color) -> &mut Part {
        let pos = self.org + rotz(c, self.yaw);
        self.parts.push(Part { name: format!("{}{}", self.pre, name), shape: sh, pos, rot: vec3(0.0, 0.0, self.yaw), size, color: col, rough: 0.6, metal: 0.0, emit: 0.0 });
        self.parts.last_mut().unwrap()
    }
    /// An axis-aligned box from corner `lo` to corner `hi`.
    fn bx(&mut self, name: &str, lo: Vec3, hi: Vec3, col: Color) -> &mut Part {
        let (a, b) = (lo.min(hi), lo.max(hi));
        self.add(name, Sh::Box, (a + b) / 2.0, b - a, col)
    }
    /// A vertical cylinder standing on `base` (centre of its bottom).
    fn cyl(&mut self, name: &str, base: Vec3, r: f32, h: f32, col: Color) -> &mut Part {
        self.add(name, Sh::Cyl(20), base + vec3(0.0, 0.0, h / 2.0), vec3(2.0 * r, 2.0 * r, h), col)
    }
    fn light(&mut self, name: &str, at: Vec3, power: f32) {
        self.add(name, Sh::Light(power), at, Vec3::ONE, rgb(0xfff1d6));
    }
    /// Runs `f` in a sub-frame at `off` turned by `yaw`, naming parts "pre/...".
    fn sub(&mut self, pre: &str, off: Vec3, yaw: f32, f: impl FnOnce(&mut B)) {
        let (o, y, p) = (self.org, self.yaw, self.pre.clone());
        self.org = o + rotz(off, y);
        self.yaw = y + yaw;
        if !pre.is_empty() {
            self.pre = format!("{p}{pre}/");
        }
        f(self);
        self.org = o;
        self.yaw = y;
        self.pre = p;
    }
}

pub fn rgb(v: u32) -> Color {
    Color::from_rgba((v >> 16) as u8, (v >> 8) as u8, v as u8, 255)
}

const WOOD: u32 = 0x8b5a2b;
const DARKWOOD: u32 = 0x5a3820;
const LIGHTWOOD: u32 = 0xc9a26b;
const WHITE: u32 = 0xf1f1ee;
const GLASS: u32 = 0x9fd3f0;
const METAL: u32 = 0xb4b8bd;
const BLACK: u32 = 0x1c1c1e;
const STONE: u32 = 0x8e8c88;
const LEAF: u32 = 0x3f8f3a;
const GOLD: u32 = 0xe0b03a;

fn num(p: &Value, keys: &[&str], d: f32) -> f32 {
    keys.iter().find_map(|k| p.get(*k).and_then(|v| v.as_f64())).map(|v| v as f32).unwrap_or(d)
}
fn flag(p: &Value, k: &str, d: bool) -> bool {
    p.get(k).and_then(|v| v.as_bool()).unwrap_or(d)
}
fn text<'a>(p: &'a Value, k: &str, d: &'a str) -> &'a str {
    p.get(k).and_then(|v| v.as_str()).unwrap_or(d)
}
fn col(p: &Value, keys: &[&str], d: u32) -> Color {
    for k in keys {
        if let Some(c) = p.get(*k) {
            if let Some(s) = c.as_str() {
                if let Ok(v) = u32::from_str_radix(s.trim_start_matches('#'), 16) {
                    if s.trim_start_matches('#').len() == 6 {
                        return rgb(v);
                    }
                }
            }
            if let Some(a) = c.as_array() {
                let f = |i: usize| a.get(i).and_then(|v| v.as_f64()).unwrap_or(0.8) as f32;
                return Color::new(f(0), f(1), f(2), 1.0);
            }
        }
    }
    rgb(d)
}

/// Normalises a build name: "Pine Tree" -> "pine_tree".
fn key(s: &str) -> String {
    s.trim().to_ascii_lowercase().replace([' ', '-'], "_")
}

/// Display name used as the group prefix.
pub fn label(what: &str) -> String {
    let k = canonical(what).unwrap_or("Build");
    let mut out = String::new();
    for (i, w) in k.split('_').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let mut ch = w.chars();
        if let Some(f) = ch.next() {
            out.extend(f.to_uppercase());
            out.push_str(ch.as_str());
        }
    }
    out
}

fn canonical(what: &str) -> Option<&'static str> {
    Some(match key(what).as_str() {
        "house" | "home" | "cabin" | "cottage" | "building" | "mansion" | "villa" => "house",
        "room" | "interior" | "living_room" | "bedroom" | "kitchen" | "office" | "bathroom" | "dining_room" => "room",
        "table" | "dining_table" | "coffee_table" => "table",
        "chair" => "chair",
        "sofa" | "couch" => "sofa",
        "armchair" => "armchair",
        "bed" => "bed",
        "nightstand" | "night_stand" | "bedside_table" => "nightstand",
        "wardrobe" | "closet" | "cabinet" => "wardrobe",
        "bookshelf" | "bookcase" | "shelf" => "bookshelf",
        "desk" | "computer_desk" => "desk",
        "office_chair" => "office_chair",
        "tv" | "television" => "tv",
        "counter" | "kitchen_counter" | "stove" | "sink_counter" => "counter",
        "fridge" | "refrigerator" => "fridge",
        "lamp" | "floor_lamp" => "lamp",
        "ceiling_light" | "light_fixture" => "ceiling_light",
        "rug" | "carpet" => "rug",
        "plant" | "potted_plant" => "plant",
        "toilet" => "toilet",
        "bathtub" | "bath" | "tub" => "bathtub",
        "sink" | "basin" => "sink",
        "tree" | "oak" | "oak_tree" => "tree",
        "pine" | "pine_tree" | "fir" | "christmas_tree" => "pine",
        "bush" | "shrub" => "bush",
        "rock" | "boulder" | "stone" => "rock",
        "fence" => "fence",
        "street_lamp" | "streetlight" | "street_light" | "lamp_post" => "street_lamp",
        "bench" | "park_bench" => "bench",
        "car" | "vehicle" => "car",
        "truck" | "pickup" | "pickup_truck" | "lorry" => "truck",
        "bus" | "school_bus" => "bus",
        "airplane" | "plane" | "aeroplane" | "jet" | "airliner" | "aircraft" => "airplane",
        "helicopter" | "chopper" | "heli" => "helicopter",
        "boat" | "speedboat" | "speed_boat" | "yacht" | "ship" => "boat",
        "rocket" | "spaceship" | "space_ship" | "spacecraft" | "space_shuttle" => "rocket",
        "ufo" | "flying_saucer" | "saucer" => "ufo",
        "train" | "locomotive" | "steam_train" => "train",
        "bike" | "motorbike" | "motorcycle" | "dirt_bike" | "scooter" => "bike",
        "person" | "npc" | "character" | "human" | "man" | "woman" | "people" | "player" | "avatar" | "figure" => "person",
        "robot" | "android" | "mech" => "robot",
        "dog" | "puppy" => "dog",
        "cat" | "kitten" => "cat",
        "horse" | "pony" => "horse",
        "bird" | "duck" | "chicken" => "bird",
        "fish" => "fish",
        "skyscraper" | "office_building" | "tower_block" | "high_rise" => "skyscraper",
        "apartment" | "apartments" | "apartment_building" | "flats" => "apartment",
        "road" | "street" => "road",
        "traffic_light" | "traffic_lights" | "stoplight" => "traffic_light",
        "mailbox" | "postbox" => "mailbox",
        "campfire" | "bonfire" | "fire_pit" => "campfire",
        "tent" => "tent",
        "mountain" | "hill" | "volcano" => "mountain",
        "flower" | "flowers" => "flower",
        "cactus" => "cactus",
        "lighthouse" => "lighthouse",
        "windmill" => "windmill",
        "playground" | "swing" | "swings" | "slide" => "playground",
        "fountain" => "fountain",
        "sports_car" | "supercar" | "super_car" | "lambo" | "lamborghini" | "race_car" | "racecar" | "racing_car" | "ferrari" | "hypercar" | "exotic_car" => "sports_car",
        "crate" | "box" => "crate",
        "chest" | "treasure_chest" => "chest",
        "sword" => "sword",
        "well" => "well",
        "tower" | "castle_tower" => "tower",
        "castle" | "fort" | "fortress" => "castle",
        "bridge" => "bridge",
        "obby" | "parkour" | "obstacle_course" => "obby",
        "shop" | "stall" | "market_stall" | "store" => "shop",
        "stack" | "block_stack" | "stack_of_blocks" | "tower_of_blocks" | "block_tower" | "blocks" | "pile" => "stack",
        "block_pyramid" | "pyramid_of_blocks" | "step_pyramid" => "block_pyramid",
        "brick_wall" | "wall" | "block_wall" | "wall_of_blocks" => "brick_wall",
        _ => return None,
    })
}

pub fn exists(what: &str) -> bool {
    canonical(what).is_some()
}

/// Builds `what` at `org` turned by `yaw` degrees. Part names have no group prefix yet.
pub fn build(what: &str, p: &Value, org: Vec3, yaw: f32) -> Result<Vec<Part>, String> {
    let c = canonical(what).ok_or_else(|| format!("no build called \"{what}\". Builds: {CATALOG}"))?;
    let mut b = B::new(org, yaw);
    let k = key(what);
    match c {
        "house" => house(&mut b, p),
        "room" => {
            let t = if k == "room" || k == "interior" { text(p, "type", text(p, "room", "living_room")).to_string() } else { k.clone() };
            room(&mut b, p, &key(&t))?
        }
        "table" => {
            let coffee = k == "coffee_table";
            table(&mut b, num(p, &["width", "w"], if coffee { 1.1 } else { 1.4 }), num(p, &["depth", "d"], if coffee { 0.6 } else { 0.8 }), num(p, &["height", "h"], if coffee { 0.42 } else { 0.75 }), col(p, &["color"], WOOD))
        }
        "chair" => chair(&mut b, col(p, &["color"], WOOD)),
        "sofa" => sofa(&mut b, num(p, &["width", "w"], 2.1), col(p, &["color"], 0x4a6fa5)),
        "armchair" => sofa(&mut b, 0.95, col(p, &["color"], 0x8a4b3a)),
        "bed" => bed(&mut b, num(p, &["width", "w"], 1.6), col(p, &["color", "blanket_color"], 0x5b7db1)),
        "nightstand" => nightstand(&mut b),
        "wardrobe" => wardrobe(&mut b, col(p, &["color"], LIGHTWOOD)),
        "bookshelf" => bookshelf(&mut b, num(p, &["width", "w"], 1.0)),
        "desk" => desk(&mut b),
        "office_chair" => office_chair(&mut b),
        "tv" => tv(&mut b),
        "counter" => counter(&mut b, num(p, &["length", "width", "w"], 2.4)),
        "fridge" => fridge(&mut b),
        "lamp" => floor_lamp(&mut b),
        "ceiling_light" => ceiling_light(&mut b, vec3(0.0, 0.0, num(p, &["height", "h"], 2.9))),
        "rug" => rug(&mut b, num(p, &["width", "w"], 2.4), num(p, &["depth", "d"], 1.6), col(p, &["color"], 0xa8483c)),
        "plant" => plant(&mut b),
        "toilet" => toilet(&mut b),
        "bathtub" => bathtub(&mut b),
        "sink" => sink(&mut b),
        "tree" => tree(&mut b, num(p, &["height", "h"], 5.0), col(p, &["color", "leaf_color"], LEAF)),
        "pine" => pine(&mut b, num(p, &["height", "h"], 6.0), col(p, &["color", "leaf_color"], 0x2f6b3a)),
        "bush" => bush(&mut b, col(p, &["color"], 0x4d8f3f)),
        "rock" => rock(&mut b, num(p, &["size"], 1.4), col(p, &["color"], STONE)),
        "fence" => fence(&mut b, num(p, &["length", "width", "w"], 6.0), col(p, &["color"], WHITE)),
        "street_lamp" => street_lamp(&mut b),
        "bench" => bench(&mut b, col(p, &["color"], WOOD)),
        "car" => car(&mut b, col(p, &["color"], 0xc8312f)),
        "truck" => truck(&mut b, col(p, &["color"], 0x2f6fb5)),
        "bus" => bus(&mut b, col(p, &["color"], 0xf2b705)),
        "airplane" => airplane(&mut b, col(p, &["color"], WHITE), col(p, &["stripe_color", "accent_color"], 0x1f5fbf)),
        "helicopter" => helicopter(&mut b, col(p, &["color"], 0xc8312f)),
        "boat" => boat(&mut b, col(p, &["color"], WHITE), col(p, &["stripe_color", "accent_color"], 0x1f5fbf)),
        "rocket" => rocket(&mut b, col(p, &["color"], WHITE), col(p, &["accent_color", "fin_color"], 0xd23a2a)),
        "ufo" => ufo(&mut b, col(p, &["color"], METAL)),
        "train" => train(&mut b, num(p, &["count", "cars", "carriages"], 2.0) as usize, col(p, &["color"], 0x2f7d4a)),
        "bike" => bike(&mut b, col(p, &["color"], 0xd23a2a)),
        "person" => person(&mut b, p),
        "robot" => robot(&mut b, col(p, &["color"], METAL)),
        "dog" => quadruped(&mut b, 1.0, col(p, &["color"], 0xa86b32), "dog"),
        "cat" => quadruped(&mut b, 0.6, col(p, &["color"], 0x8a8a8a), "cat"),
        "horse" => quadruped(&mut b, 2.2, col(p, &["color"], 0x6b4226), "horse"),
        "bird" => bird(&mut b, col(p, &["color"], 0xf2d13a)),
        "fish" => fish(&mut b, col(p, &["color"], 0xf28a1a)),
        "skyscraper" => skyscraper(&mut b, num(p, &["floors", "height"], 12.0).clamp(2.0, 60.0) as usize, col(p, &["color", "wall_color"], 0x7d8fa3), 14.0),
        "apartment" => skyscraper(&mut b, num(p, &["floors"], 5.0).clamp(2.0, 20.0) as usize, col(p, &["color", "wall_color"], 0xc98a5e), 12.0),
        "road" => road(&mut b, num(p, &["length", "l"], 20.0).clamp(2.0, 500.0)),
        "traffic_light" => traffic_light(&mut b),
        "mailbox" => mailbox(&mut b),
        "campfire" => campfire(&mut b),
        "tent" => tent(&mut b, col(p, &["color"], 0x2f8f5a)),
        "mountain" => mountain(&mut b, num(p, &["size", "height"], 30.0).clamp(4.0, 500.0), k.contains("volcano")),
        "flower" => flower(&mut b, col(p, &["color"], 0xe8457a)),
        "cactus" => cactus(&mut b),
        "lighthouse" => lighthouse(&mut b),
        "windmill" => windmill(&mut b),
        "playground" => playground(&mut b),
        "fountain" => fountain(&mut b),
        "sports_car" => sports_car(&mut b, col(p, &["color", "body_color"], 0xf2b705), p.get("wing").and_then(|v| v.as_bool()).unwrap_or(true)),
        "crate" => crate_box(&mut b, num(p, &["size"], 1.0)),
        "chest" => chest(&mut b),
        "sword" => sword(&mut b),
        "well" => well(&mut b),
        "tower" => tower(&mut b, num(p, &["height", "h"], 9.0), col(p, &["color"], STONE)),
        "castle" => castle(&mut b, num(p, &["size", "width"], 20.0), col(p, &["color"], STONE)),
        "bridge" => bridge(&mut b, num(p, &["length", "l"], 12.0), col(p, &["color"], WOOD)),
        "obby" => obby(&mut b, num(p, &["count", "stages"], 10.0) as usize),
        "shop" => shop(&mut b, col(p, &["color", "awning_color"], 0xd94b4b)),
        "stack" => stack(&mut b, p),
        "block_pyramid" => block_pyramid(&mut b, p),
        "brick_wall" => brick_wall(&mut b, p),
        _ => unreachable!(),
    }
    Ok(b.parts)
}

// ───────────────────────────── walls ─────────────────────────────

#[derive(Clone, Copy)]
struct Op {
    c: f32,
    w: f32,
    lo: f32,
    hi: f32,
    door: bool,
}

fn window_at(c: f32, h: f32) -> Op {
    Op { c, w: 1.3, lo: 0.9, hi: (h - 0.5).clamp(1.6, 2.3), door: false }
}
fn door_at(c: f32, h: f32) -> Op {
    Op { c, w: 1.0, lo: 0.0, hi: (h - 0.6).clamp(1.9, 2.2), door: true }
}
fn doorway_at(c: f32, h: f32) -> Op {
    Op { c, w: 0.95, lo: 0.0, hi: (h - 0.6).clamp(1.9, 2.15), door: false }
}

struct WallStyle {
    wall: Color,
    trim: Color,
    /// Fill openings with glass / door panels (exterior walls) or leave them open.
    fill: bool,
}

/// A straight wall from u0 to u1 along X (`along_x`) or Y, occupying v0..v1 across it,
/// from z0 up `h`, with door/window openings.
#[allow(clippy::too_many_arguments)]
fn wall(b: &mut B, name: &str, along_x: bool, u0: f32, u1: f32, v0: f32, v1: f32, z0: f32, h: f32, ops: &[Op], s: &WallStyle) {
    let map = |u: f32, v: f32, z: f32| if along_x { vec3(u, v, z) } else { vec3(v, u, z) };
    let mut ops = ops.to_vec();
    ops.sort_by(|a, b| a.c.total_cmp(&b.c));
    let mut cur = u0;
    let mut n = 0;
    let mut piece = |b: &mut B, a: f32, c: f32, za: f32, zb: f32| {
        if c - a > 0.01 && zb - za > 0.01 {
            n += 1;
            b.bx(&format!("{name} {n}"), map(a, v0, za), map(c, v1, zb), s.wall);
        }
    };
    for o in &ops {
        let (a, c) = (o.c - o.w / 2.0, o.c + o.w / 2.0);
        piece(b, cur, a, z0, z0 + h);
        piece(b, a, c, z0, z0 + o.lo);
        piece(b, a, c, z0 + o.hi, z0 + h);
        cur = c;
    }
    piece(b, cur, u1, z0, z0 + h);
    // Frames, glass and doors.
    let (vm, th) = ((v0 + v1) / 2.0, (v1 - v0).abs() + 0.04);
    let (va, vb) = (vm - th / 2.0, vm + th / 2.0);
    for (k, o) in ops.iter().enumerate() {
        let (a, c) = (o.c - o.w / 2.0, o.c + o.w / 2.0);
        let (zl, zh) = (z0 + o.lo, z0 + o.hi);
        let f = 0.07;
        let what = if o.door { "Door" } else if s.fill { "Window" } else { "Doorway" };
        let nm = format!("{name} {what} {}", k + 1);
        if !o.door && s.fill {
            b.bx(&format!("{nm} Frame Bottom"), map(a - f, va - 0.06, zl - f), map(c + f, vb + 0.06, zl), s.trim);
        }
        if s.fill || o.door {
            b.bx(&format!("{nm} Frame Top"), map(a - f, va, zh), map(c + f, vb, zh + f), s.trim);
            b.bx(&format!("{nm} Frame L"), map(a - f, va, zl), map(a, vb, zh), s.trim);
            b.bx(&format!("{nm} Frame R"), map(c, va, zl), map(c + f, vb, zh), s.trim);
        }
        if o.door {
            b.bx(&format!("{nm} Panel"), map(a, vm - 0.025, zl), map(c, vm + 0.025, zh), rgb(DARKWOOD)).rough(0.5);
            for (i, dv) in [(-1.0f32, va - 0.03), (1.0, vb + 0.03)] {
                let p = map(c - 0.12, dv, zl + 1.0);
                b.add(&format!("{nm} Knob {}", if i < 0.0 { "Out" } else { "In" }), Sh::Sphere, p, Vec3::splat(0.07), rgb(GOLD)).metal(1.0).rough(0.25);
            }
        } else if s.fill {
            b.bx(&format!("{nm} Glass"), map(a, vm - 0.015, zl), map(c, vm + 0.015, zh), rgb(GLASS)).rough(0.05).metal(0.3);
            b.bx(&format!("{nm} Mullion"), map(o.c - 0.025, vm - 0.03, zl), map(o.c + 0.025, vm + 0.03, zh), s.trim);
        }
    }
}

// ───────────────────────────── house ─────────────────────────────

fn house(b: &mut B, p: &Value) {
    let floors = (num(p, &["floors", "stories", "levels"], 1.0).round() as usize).clamp(1, 5);
    let w = num(p, &["width", "w"], 10.0).clamp(7.0, 40.0);
    let d = num(p, &["depth", "d"], 8.0).clamp(if floors > 1 { 7.0 } else { 6.0 }, 40.0);
    let h = num(p, &["wall_height", "height_per_floor", "ceiling"], 3.0).clamp(2.5, 6.0);
    let interior = flag(p, "interior", flag(p, "furnished", true));
    let roof = text(p, "roof", "gable").to_ascii_lowercase();
    let wall_c = col(p, &["wall_color", "color"], 0xe8dcc6);
    let roof_c = col(p, &["roof_color"], 0x8a3b2e);
    let trim = col(p, &["trim_color"], WHITE);
    let floor_c = col(p, &["floor_color"], 0xb68654);
    let inner_c = col(p, &["interior_color", "inner_wall_color"], 0xf3efe6);
    let t = 0.2;
    let base = 0.3;
    let slab = 0.25;
    let fz = |f: usize| base + f as f32 * (h + slab);
    let ext = WallStyle { wall: wall_c, trim, fill: true };
    let inn = WallStyle { wall: inner_c, trim, fill: false };

    b.bx("Foundation", vec3(-w / 2.0 - 0.15, -d / 2.0 - 0.15, 0.0), vec3(w / 2.0 + 0.15, d / 2.0 + 0.15, base), rgb(STONE)).rough(0.9);
    b.bx("Steps 1", vec3(-0.9, -d / 2.0 - 0.85, 0.0), vec3(0.9, -d / 2.0 - 0.15, base / 2.0), rgb(STONE));
    b.bx("Steps 2", vec3(-0.9, -d / 2.0 - 0.5, base / 2.0), vec3(0.9, -d / 2.0 - 0.15, base), rgb(STONE));
    b.bx("Path", vec3(-0.6, -d / 2.0 - 4.0, 0.0), vec3(0.6, -d / 2.0 - 0.85, 0.03), rgb(0xb9b2a5)).rough(0.9);
    // Porch roof and light over the front door.
    b.bx("Porch Roof", vec3(-1.1, -d / 2.0 - 0.9, fz(0) + 2.55), vec3(1.1, -d / 2.0, fz(0) + 2.65), trim);
    b.add("Porch Light", Sh::Sphere, vec3(0.85, -d / 2.0 - 0.08, fz(0) + 2.0), Vec3::splat(0.14), rgb(0xffe6a8)).emit(6.0);

    let stairs = floors > 1;
    let (sx0, sx1) = (w / 2.0 - t - 1.0, w / 2.0 - t);
    let sy0 = -d / 2.0 + t + 0.2;
    let rise = h + slab;
    let steps = (rise / 0.2).round().max(4.0) as usize;
    let run = ((-0.25 - sy0) / steps as f32).clamp(0.17, 0.3);
    let sy1 = sy0 + run * steps as f32;

    for f in 0..floors {
        let z0 = fz(f);
        let n = format!("F{} ", f + 1);
        // Floor
        if f == 0 {
            b.bx(&format!("{n}Floor"), vec3(-w / 2.0 + t, -d / 2.0 + t, z0 - 0.02), vec3(w / 2.0 - t, d / 2.0 - t, z0 + 0.01), floor_c).rough(0.45);
        } else {
            let (x0, x1, y0, y1) = (-w / 2.0 + t, w / 2.0 - t, -d / 2.0 + t, d / 2.0 - t);
            b.bx(&format!("{n}Floor A"), vec3(x0, y0, z0 - slab), vec3(sx0, y1, z0), floor_c).rough(0.45);
            b.bx(&format!("{n}Floor B"), vec3(sx0, sy1, z0 - slab), vec3(x1, y1, z0), floor_c).rough(0.45);
            b.bx(&format!("{n}Floor C"), vec3(sx0, y0, z0 - slab), vec3(x1, sy0, z0), floor_c).rough(0.45);
            // Trim band hiding the floor slab from outside.
            let (o, i) = (w / 2.0 + 0.02, d / 2.0 + 0.02);
            for (k, (lo, hi)) in [
                (vec3(-o, -i, z0 - slab), vec3(o, -d / 2.0 + t, z0)),
                (vec3(-o, d / 2.0 - t, z0 - slab), vec3(o, i, z0)),
                (vec3(-o, -i, z0 - slab), vec3(-w / 2.0 + t, i, z0)),
                (vec3(w / 2.0 - t, -i, z0 - slab), vec3(o, i, z0)),
            ]
            .into_iter()
            .enumerate()
            {
                b.bx(&format!("{n}Floor Band {}", k + 1), lo, hi, trim);
            }
            // Railing around the stair opening.
            b.bx(&format!("{n}Stair Rail"), vec3(sx0 - 0.03, sy0, z0 + 0.95), vec3(sx0 + 0.03, sy1, z0 + 1.0), rgb(DARKWOOD));
            let posts = ((sy1 - sy0) / 0.5).ceil() as usize;
            for i in 0..=posts {
                let y = sy0 + (sy1 - sy0) * i as f32 / posts as f32;
                b.bx(&format!("{n}Stair Rail Post {}", i + 1), vec3(sx0 - 0.02, y - 0.02, z0), vec3(sx0 + 0.02, y + 0.02, z0 + 0.95), rgb(DARKWOOD));
            }
        }
        let q = w / 4.0;
        let front: Vec<Op> = if f == 0 { vec![door_at(0.0, h), window_at(-q, h), window_at(q, h)] } else { vec![window_at(-q, h), window_at(0.0, h), window_at(q, h)] };
        wall(b, &format!("{n}Front Wall"), true, -w / 2.0, w / 2.0, -d / 2.0, -d / 2.0 + t, z0, h, &front, &ext);
        wall(b, &format!("{n}Back Wall"), true, -w / 2.0, w / 2.0, d / 2.0 - t, d / 2.0, z0, h, &[window_at(-q, h), window_at(q, h)], &ext);
        let side = [window_at(-d / 4.0, h), window_at(d / 4.0, h)];
        let right_side: Vec<Op> = if stairs && f + 1 < floors { vec![window_at(d / 4.0, h)] } else { side.to_vec() };
        wall(b, &format!("{n}Left Wall"), false, -d / 2.0 + t, d / 2.0 - t, -w / 2.0, -w / 2.0 + t, z0, h, &side, &ext);
        wall(b, &format!("{n}Right Wall"), false, -d / 2.0 + t, d / 2.0 - t, w / 2.0 - t, w / 2.0, z0, h, &right_side, &ext);

        if stairs && f + 1 < floors {
            for i in 0..steps {
                let y = sy0 + run * i as f32;
                b.bx(&format!("{n}Stairs Step {}", i + 1), vec3(sx0, y, z0), vec3(sx1, y + run, z0 + rise * (i + 1) as f32 / steps as f32), rgb(DARKWOOD)).rough(0.5);
            }
            let len = (sy1 - sy0).hypot(rise);
            let ang = rise.atan2(sy1 - sy0).to_degrees();
            b.add(&format!("{n}Stairs Handrail"), Sh::Box, vec3(sx0 + 0.03, (sy0 + sy1) / 2.0, z0 + rise / 2.0 + 0.9), vec3(0.05, len, 0.05), rgb(DARKWOOD)).tilt(vec3(ang, 0.0, 0.0));
        }

        if interior {
            let hh = h;
            if f == 0 {
                // Partitions: across the middle (y = 0) and between bedroom and kitchen (x = 0).
                wall(b, &format!("{n}Hall Wall"), true, -w / 2.0 + t, w / 2.0 - t, -t / 4.0, t / 4.0, z0, hh, &[doorway_at(-0.95, hh), doorway_at(0.95, hh)], &inn);
                wall(b, &format!("{n}Kitchen Wall"), false, t / 4.0, d / 2.0 - t, -t / 4.0, t / 4.0, z0, hh, &[], &inn);
                let tvx = (-q - 0.3).min(-1.9);
                b.sub("Living Room", vec3(0.0, 0.0, z0), 0.0, |b| {
                    b.sub("Rug", vec3(tvx, -d / 4.0, 0.0), 0.0, |b| rug(b, 2.6, 1.8, rgb(0xa8483c)));
                    b.sub("Sofa", vec3(tvx, -d / 2.0 + t + 0.5, 0.0), 180.0, |b| sofa(b, 2.1, rgb(0x4a6fa5)));
                    b.sub("Coffee Table", vec3(tvx, -d / 4.0 + 0.1, 0.0), 0.0, |b| table(b, 1.1, 0.6, 0.42, rgb(WOOD)));
                    b.sub("TV", vec3(tvx, -t / 4.0 - 0.25, 0.0), 0.0, |b| tv(b));
                    b.sub("Lamp", vec3(-w / 2.0 + t + 0.35, -d / 2.0 + t + 0.35, 0.0), 0.0, floor_lamp);
                    b.sub("Plant", vec3(-w / 2.0 + t + 0.4, -t / 4.0 - 0.4, 0.0), 0.0, plant);
                    if !stairs {
                        b.sub("Bookshelf", vec3(w / 2.0 - t - 0.2, -d / 4.0, 0.0), -90.0, |b| bookshelf(b, 1.0));
                        b.sub("Armchair", vec3(w / 2.0 - t - 1.3, -d / 4.0 - 0.9, 0.0), -120.0, |b| sofa(b, 0.95, rgb(0x8a4b3a)));
                    } else {
                        b.sub("Armchair", vec3(sx0 - 0.9, -d / 4.0, 0.0), -90.0, |b| sofa(b, 0.95, rgb(0x8a4b3a)));
                    }
                    b.sub("Ceiling Light", vec3(tvx, -d / 4.0, hh), 0.0, |b| ceiling_light(b, Vec3::ZERO));
                });
                b.sub("Bedroom", vec3(0.0, 0.0, z0), 0.0, |b| {
                    let bx = -w / 4.0 - 0.2;
                    b.sub("Bed", vec3(bx, d / 2.0 - t - 1.05, 0.0), 0.0, |b| bed(b, 1.6, rgb(0x5b7db1)));
                    b.sub("Nightstand", vec3(bx - 1.15, d / 2.0 - t - 0.25, 0.0), 0.0, nightstand);
                    b.sub("Rug", vec3(bx, d / 2.0 - t - 2.6, 0.0), 0.0, |b| rug(b, 1.8, 0.9, rgb(0xd9c7a3)));
                    b.sub("Wardrobe", vec3(-w / 2.0 + t + 0.32, t + 0.8, 0.0), 90.0, |b| wardrobe(b, rgb(LIGHTWOOD)));
                    b.sub("Ceiling Light", vec3(bx, d / 4.0, hh), 0.0, |b| ceiling_light(b, Vec3::ZERO));
                });
                b.sub("Kitchen", vec3(0.0, 0.0, z0), 0.0, |b| {
                    let len = (w / 2.0 - t - 1.25).max(1.2);
                    b.sub("Counter", vec3(t / 4.0 + 0.1 + len / 2.0, d / 2.0 - t - 0.31, 0.0), 0.0, |b| counter(b, len));
                    b.sub("Fridge", vec3(w / 2.0 - t - 0.45, d / 2.0 - t - 0.4, 0.0), 0.0, fridge);
                    let (tx, ty) = (w / 4.0, (d / 4.0 - 0.3).max(1.2));
                    b.sub("Dining Table", vec3(tx, ty, 0.0), 0.0, |b| table(b, 1.3, 0.8, 0.75, rgb(WOOD)));
                    for (i, (dx, dy, yw)) in [(-0.33, -0.62, 180.0), (0.33, -0.62, 180.0), (-0.33, 0.62, 0.0), (0.33, 0.62, 0.0)].into_iter().enumerate() {
                        b.sub(&format!("Chair {}", i + 1), vec3(tx + dx, ty + dy, 0.0), yw, |b| chair(b, rgb(WOOD)));
                    }
                    b.sub("Ceiling Light", vec3(tx, ty, hh), 0.0, |b| ceiling_light(b, Vec3::ZERO));
                });
            } else {
                let fl = format!("Floor {} Bedroom", f + 1);
                b.sub(&fl, vec3(0.0, 0.0, z0), 0.0, |b| {
                    let bx = -w / 4.0;
                    b.sub("Bed", vec3(bx, d / 2.0 - t - 1.05, 0.0), 0.0, |b| bed(b, 1.6, rgb([0x7a5ba8, 0x4f9a7a, 0xb85a5a, 0x5b7db1][f % 4])));
                    b.sub("Nightstand", vec3(bx + 1.15, d / 2.0 - t - 0.25, 0.0), 0.0, nightstand);
                    b.sub("Rug", vec3(bx, 0.0, 0.0), 0.0, |b| rug(b, 2.4, 1.6, rgb(0x6b8fb3)));
                    b.sub("Wardrobe", vec3(-w / 2.0 + t + 0.32, -d / 4.0, 0.0), 90.0, |b| wardrobe(b, rgb(LIGHTWOOD)));
                    b.sub("Desk", vec3(sx0 - 0.9, d / 2.0 - t - 0.35, 0.0), 0.0, desk);
                    b.sub("Office Chair", vec3(sx0 - 0.9, d / 2.0 - t - 1.0, 0.0), 180.0, office_chair);
                    b.sub("Bookshelf", vec3(w / 2.0 - t - 0.2, d / 4.0, 0.0), -90.0, |b| bookshelf(b, 1.0));
                    b.sub("Plant", vec3(-w / 2.0 + t + 0.4, d / 2.0 - t - 0.4, 0.0), 0.0, plant);
                    b.sub("Ceiling Light", vec3(0.0, 0.0, h), 0.0, |b| ceiling_light(b, Vec3::ZERO));
                });
            }
        }
    }

    let zt = fz(floors - 1) + h;
    // Named "Roof ..." so hiding the roof parts opens the whole house up.
    let open_top = matches!(roof.as_str(), "none" | "open" | "no");
    if !open_top {
        b.bx("Roof Ceiling", vec3(-w / 2.0 + t, -d / 2.0 + t, zt - 0.02), vec3(w / 2.0 - t, d / 2.0 - t, zt + 0.12), rgb(0xf7f4ee));
    }
    match roof.as_str() {
        "flat" => {
            b.bx("Roof", vec3(-w / 2.0 - 0.25, -d / 2.0 - 0.25, zt + 0.12), vec3(w / 2.0 + 0.25, d / 2.0 + 0.25, zt + 0.35), roof_c).rough(0.8);
            for (i, (lo, hi)) in [
                (vec3(-w / 2.0 - 0.25, -d / 2.0 - 0.25, zt + 0.35), vec3(w / 2.0 + 0.25, -d / 2.0 - 0.05, zt + 0.75)),
                (vec3(-w / 2.0 - 0.25, d / 2.0 + 0.05, zt + 0.35), vec3(w / 2.0 + 0.25, d / 2.0 + 0.25, zt + 0.75)),
                (vec3(-w / 2.0 - 0.25, -d / 2.0 - 0.05, zt + 0.35), vec3(-w / 2.0 - 0.05, d / 2.0 + 0.05, zt + 0.75)),
                (vec3(w / 2.0 + 0.05, -d / 2.0 - 0.05, zt + 0.35), vec3(w / 2.0 + 0.25, d / 2.0 + 0.05, zt + 0.75)),
            ]
            .into_iter()
            .enumerate()
            {
                b.bx(&format!("Roof Parapet {}", i + 1), lo, hi, wall_c);
            }
        }
        "none" | "open" | "no" => {}
        _ => {
            let a = d / 2.0 + 0.45;
            let r = (d / 2.0) * 0.6;
            let ang = (r / (d / 2.0)).atan();
            let len = a / ang.cos();
            let lift = 0.12;
            for (s, nm) in [(1.0f32, "Back"), (-1.0, "Front")] {
                let yc = s * a / 2.0;
                let zc = zt + lift + r - (a / 2.0) * ang.tan() + 0.08;
                b.add(&format!("Roof {nm}"), Sh::Box, vec3(0.0, yc, zc), vec3(w + 0.7, len, 0.16), roof_c).tilt(vec3(-s * ang.to_degrees(), 0.0, 0.0)).rough(0.85);
            }
            b.add("Roof Ridge", Sh::Cyl(12), vec3(0.0, 0.0, zt + lift + r + 0.1), vec3(0.16, 0.16, w + 0.75), roof_c).tilt(vec3(0.0, 90.0, 0.0));
            for (i, x) in [(-1.0f32), 1.0].into_iter().enumerate() {
                let x0 = x * w / 2.0;
                let x1 = x0 - x * t;
                let m = prism_x(x0.min(x1), x0.max(x1), -d / 2.0, d / 2.0, zt + lift, zt + lift + r);
                b.add(&format!("Roof Gable {}", i + 1), Sh::Mesh(m), Vec3::ZERO, Vec3::ONE, wall_c);
            }
            b.bx("Roof Chimney", vec3(w / 4.0 - 0.35, d / 4.0 - 0.35, zt), vec3(w / 4.0 + 0.35, d / 4.0 + 0.35, zt + lift + r + 0.9), rgb(0x9c5a45)).rough(0.9);
            b.bx("Roof Chimney Cap", vec3(w / 4.0 - 0.42, d / 4.0 - 0.42, zt + lift + r + 0.9), vec3(w / 4.0 + 0.42, d / 4.0 + 0.42, zt + lift + r + 1.0), rgb(STONE));
        }
    }
    // Garden.
    b.sub("Garden", Vec3::ZERO, 0.0, |b| {
        b.sub("Bush 1", vec3(-1.8, -d / 2.0 - 0.7, 0.0), 0.0, |b| bush(b, rgb(0x4d8f3f)));
        b.sub("Bush 2", vec3(1.8, -d / 2.0 - 0.7, 0.0), 0.0, |b| bush(b, rgb(0x4d8f3f)));
    });
}

/// A triangular prism (gable end): base y0..y1 at z0, apex at mid-y, z1; x0..x1 thick.
fn prism_x(x0: f32, x1: f32, y0: f32, y1: f32, z0: f32, z1: f32) -> MeshData {
    let ym = (y0 + y1) / 2.0;
    let mut m = MeshData {
        verts: vec![vec3(x0, y0, z0), vec3(x0, y1, z0), vec3(x0, ym, z1), vec3(x1, y0, z0), vec3(x1, y1, z0), vec3(x1, ym, z1)],
        faces: vec![vec![0, 2, 1], vec![3, 4, 5], vec![0, 1, 4, 3], vec![1, 2, 5, 4], vec![2, 0, 3, 5]],
        edges: vec![],
    };
    orient(&mut m);
    m
}

/// Makes every face of a convex mesh wind counter-clockwise seen from outside.
fn orient(m: &mut MeshData) {
    let c = m.verts.iter().copied().sum::<Vec3>() / m.verts.len().max(1) as f32;
    for i in 0..m.faces.len() {
        let f = m.faces[i].clone();
        let n = m.face_normal(&f);
        if n.dot(m.face_center(&f) - c) < 0.0 {
            m.faces[i].reverse();
        }
    }
}

// ───────────────────────────── rooms ─────────────────────────────

fn room(b: &mut B, p: &Value, t: &str) -> Result<(), String> {
    let w = num(p, &["width", "w"], 5.0).clamp(3.0, 20.0);
    let d = num(p, &["depth", "d"], 4.5).clamp(3.0, 20.0);
    let h = num(p, &["wall_height", "height", "h"], 2.8).clamp(2.2, 6.0);
    let wall_c = col(p, &["wall_color", "color"], 0xe9e2d4);
    let floor_c = col(p, &["floor_color"], if t == "bathroom" || t == "kitchen" { 0xd8d8d2 } else { 0xb68654 });
    let s = WallStyle { wall: wall_c, trim: rgb(WHITE), fill: true };
    let tt = 0.15;
    b.bx("Floor", vec3(-w / 2.0, -d / 2.0, 0.0), vec3(w / 2.0, d / 2.0, 0.08), floor_c).rough(0.45);
    // Back and left walls only (open cutaway so the inside is visible).
    wall(b, "Back Wall", true, -w / 2.0 - tt, w / 2.0, d / 2.0, d / 2.0 + tt, 0.08, h, &[window_at(w / 4.0, h)], &s);
    wall(b, "Left Wall", false, -d / 2.0, d / 2.0 + tt, -w / 2.0 - tt, -w / 2.0, 0.08, h, &[], &s);
    b.bx("Baseboard", vec3(-w / 2.0, d / 2.0 - 0.02, 0.08), vec3(w / 2.0, d / 2.0, 0.18), rgb(WHITE));
    let z = 0.08;
    let (bx, by) = (w / 2.0, d / 2.0);
    match t {
        "living_room" | "living" | "lounge" => {
            b.sub("Rug", vec3(0.0, 0.0, z), 0.0, |b| rug(b, 2.6, 1.8, rgb(0xa8483c)));
            b.sub("Sofa", vec3(0.0, by - 0.5, z), 0.0, |b| sofa(b, 2.1, rgb(0x4a6fa5)));
            b.sub("Coffee Table", vec3(0.0, 0.1, z), 0.0, |b| table(b, 1.1, 0.6, 0.42, rgb(WOOD)));
            b.sub("TV", vec3(0.0, -by + 0.3, z), 180.0, tv);
            b.sub("Armchair", vec3(-bx + 0.6, 0.0, z), 90.0, |b| sofa(b, 0.95, rgb(0x8a4b3a)));
            b.sub("Lamp", vec3(-bx + 0.35, by - 0.35, z), 0.0, floor_lamp);
            b.sub("Bookshelf", vec3(bx - 0.2, by - 1.2, z), -90.0, |b| bookshelf(b, 1.0));
            b.sub("Plant", vec3(bx - 0.4, -by + 0.4, z), 0.0, plant);
        }
        "bedroom" => {
            b.sub("Bed", vec3(0.0, by - 1.05, z), 0.0, |b| bed(b, 1.6, rgb(0x5b7db1)));
            b.sub("Nightstand L", vec3(-1.15, by - 0.25, z), 0.0, nightstand);
            b.sub("Nightstand R", vec3(1.15, by - 0.25, z), 0.0, nightstand);
            b.sub("Wardrobe", vec3(-bx + 0.32, -0.6, z), 90.0, |b| wardrobe(b, rgb(LIGHTWOOD)));
            b.sub("Rug", vec3(0.0, by - 2.4, z), 0.0, |b| rug(b, 2.0, 1.0, rgb(0xd9c7a3)));
            b.sub("Desk", vec3(bx - 0.4, -0.6, z), -90.0, desk);
            b.sub("Plant", vec3(-bx + 0.4, by - 0.4, z), 0.0, plant);
        }
        "kitchen" => {
            b.sub("Counter", vec3(-0.4, by - 0.31, z), 0.0, |b| counter(b, (w - 1.8).max(1.2)));
            b.sub("Fridge", vec3(bx - 0.45, by - 0.4, z), 0.0, fridge);
            b.sub("Side Counter", vec3(-bx + 0.31, 0.0, z), 90.0, |b| counter(b, (d - 1.6).max(1.0)));
            b.sub("Island", vec3(0.4, -0.4, z), 0.0, |b| table(b, 1.6, 0.8, 0.92, rgb(0xe7e3dc)));
            for (i, x) in [-0.2f32, 0.4, 1.0].into_iter().enumerate() {
                b.sub(&format!("Stool {}", i + 1), vec3(x, -1.1, z), 0.0, stool);
            }
        }
        "dining" | "dining_room" => {
            b.sub("Table", Vec3::new(0.0, 0.0, z), 0.0, |b| table(b, 1.8, 0.9, 0.75, rgb(WOOD)));
            for (i, (dx, dy, yw)) in [(-0.5, -0.7, 180.0), (0.5, -0.7, 180.0), (-0.5, 0.7, 0.0), (0.5, 0.7, 0.0), (-1.2, 0.0, 90.0), (1.2, 0.0, -90.0)].into_iter().enumerate() {
                b.sub(&format!("Chair {}", i + 1), vec3(dx, dy, z), yw, |b| chair(b, rgb(WOOD)));
            }
            b.sub("Rug", vec3(0.0, 0.0, z), 0.0, |b| rug(b, 3.0, 2.2, rgb(0x7d5a8c)));
            b.sub("Cabinet", vec3(0.0, by - 0.3, z), 0.0, |b| wardrobe_low(b));
            b.sub("Plant", vec3(-bx + 0.4, by - 0.4, z), 0.0, plant);
        }
        "office" | "study" => {
            b.sub("Desk", vec3(0.0, by - 0.4, z), 0.0, desk);
            b.sub("Office Chair", vec3(0.0, by - 1.05, z), 180.0, office_chair);
            b.sub("Bookshelf 1", vec3(-bx + 0.2, 0.6, z), 90.0, |b| bookshelf(b, 1.0));
            b.sub("Bookshelf 2", vec3(-bx + 0.2, -0.6, z), 90.0, |b| bookshelf(b, 1.0));
            b.sub("Armchair", vec3(bx - 0.8, -by + 0.9, z), -135.0, |b| sofa(b, 0.95, rgb(0x2f5d50)));
            b.sub("Lamp", vec3(bx - 0.35, by - 0.35, z), 0.0, floor_lamp);
            b.sub("Rug", vec3(0.0, 0.0, z), 0.0, |b| rug(b, 2.2, 1.6, rgb(0x46566e)));
            b.sub("Plant", vec3(-bx + 0.4, by - 0.4, z), 0.0, plant);
        }
        "bathroom" => {
            b.sub("Bathtub", vec3(bx - 0.95, by - 0.42, z), 0.0, bathtub);
            b.sub("Toilet", vec3(-bx + 0.45, by - 0.35, z), 0.0, toilet);
            b.sub("Sink", vec3(-bx + 0.3, -0.2, z), 90.0, sink);
            b.sub("Mat", vec3(0.4, 0.0, z), 0.0, |b| rug(b, 1.0, 0.6, rgb(0x6fb3c9)));
        }
        o => return Err(format!("unknown room type \"{o}\" (living_room, bedroom, kitchen, dining, office, bathroom)")),
    }
    b.sub("Ceiling Light", vec3(0.0, 0.0, h + 0.08), 0.0, |b| ceiling_light(b, Vec3::ZERO));
    Ok(())
}

// ─────────────────────────── furniture ───────────────────────────
// Each piece stands on z = 0 centred at the origin; its front faces -Y.

fn table(b: &mut B, w: f32, d: f32, h: f32, c: Color) {
    b.bx("Top", vec3(-w / 2.0, -d / 2.0, h - 0.05), vec3(w / 2.0, d / 2.0, h), c).rough(0.4);
    let (ix, iy) = (w / 2.0 - 0.08, d / 2.0 - 0.08);
    for (i, (x, y)) in [(-ix, -iy), (ix, -iy), (ix, iy), (-ix, iy)].into_iter().enumerate() {
        b.bx(&format!("Leg {}", i + 1), vec3(x - 0.03, y - 0.03, 0.0), vec3(x + 0.03, y + 0.03, h - 0.05), c);
    }
    b.bx("Apron", vec3(-ix, -iy, h - 0.14), vec3(ix, iy, h - 0.05), c);
}

fn chair(b: &mut B, c: Color) {
    b.bx("Seat", vec3(-0.22, -0.22, 0.42), vec3(0.22, 0.22, 0.46), c).rough(0.5);
    for (i, (x, y)) in [(-0.19, -0.19), (0.19, -0.19), (0.19, 0.19), (-0.19, 0.19)].into_iter().enumerate() {
        let top = if y > 0.0 { 0.95 } else { 0.42 };
        b.bx(&format!("Leg {}", i + 1), vec3(x - 0.02, y - 0.02, 0.0), vec3(x + 0.02, y + 0.02, top), c);
    }
    b.bx("Back Rail", vec3(-0.21, 0.17, 0.78), vec3(0.21, 0.21, 0.93), c);
    b.bx("Back Slat", vec3(-0.05, 0.18, 0.46), vec3(0.05, 0.2, 0.78), c);
}

fn stool(b: &mut B) {
    b.cyl("Seat", vec3(0.0, 0.0, 0.7), 0.18, 0.05, rgb(0x333338));
    b.cyl("Post", Vec3::ZERO, 0.025, 0.7, rgb(METAL)).metal(1.0).rough(0.3);
    b.cyl("Foot", Vec3::ZERO, 0.16, 0.03, rgb(METAL)).metal(1.0).rough(0.3);
    b.add("Footrest", Sh::Tube(0.85), vec3(0.0, 0.0, 0.3), vec3(0.3, 0.3, 0.02), rgb(METAL)).metal(1.0);
}

fn sofa(b: &mut B, w: f32, c: Color) {
    let d = 0.9;
    b.bx("Base", vec3(-w / 2.0, -d / 2.0, 0.1), vec3(w / 2.0, d / 2.0, 0.4), c).rough(0.9);
    let arm = 0.18;
    let n = if w > 1.5 { 3 } else { 1 };
    let cw = (w - 2.0 * arm) / n as f32;
    for i in 0..n {
        let x = -w / 2.0 + arm + cw * (i as f32 + 0.5);
        b.add(&format!("Cushion {}", i + 1), Sh::Round(0.35), vec3(x, -0.06, 0.48), vec3(cw - 0.02, d - 0.26, 0.17), c).rough(0.95);
        b.add(&format!("Back Cushion {}", i + 1), Sh::Round(0.4), vec3(x, d / 2.0 - 0.17, 0.72), vec3(cw - 0.03, 0.2, 0.42), c).rough(0.95).tilt(vec3(-8.0, 0.0, 0.0));
    }
    b.bx("Back", vec3(-w / 2.0, d / 2.0 - 0.1, 0.1), vec3(w / 2.0, d / 2.0, 0.92), c).rough(0.9);
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        b.add(&format!("Arm {}", i + 1), Sh::Round(0.3), vec3(s * (w / 2.0 - arm / 2.0), 0.0, 0.42), vec3(arm, d, 0.64), c).rough(0.9);
    }
    for (i, (x, y)) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].into_iter().enumerate() {
        b.cyl(&format!("Foot {}", i + 1), vec3(x * (w / 2.0 - 0.08), y * (d / 2.0 - 0.08), 0.0), 0.03, 0.1, rgb(DARKWOOD));
    }
    if w > 1.5 {
        b.add("Pillow", Sh::Round(0.6), vec3(-w / 2.0 + 0.4, d / 2.0 - 0.3, 0.68), vec3(0.4, 0.12, 0.36), rgb(0xe8c547)).rough(0.95).tilt(vec3(-15.0, 0.0, 20.0));
    }
}

fn bed(b: &mut B, w: f32, blanket: Color) {
    let l = 2.1;
    b.bx("Frame", vec3(-w / 2.0 - 0.05, -l / 2.0, 0.12), vec3(w / 2.0 + 0.05, l / 2.0, 0.38), rgb(WOOD)).rough(0.5);
    for (i, (x, y)) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].into_iter().enumerate() {
        b.bx(&format!("Leg {}", i + 1), vec3(x * (w / 2.0) - 0.04, y * (l / 2.0 - 0.05) - 0.04, 0.0), vec3(x * (w / 2.0) + 0.04, y * (l / 2.0 - 0.05) + 0.04, 0.12), rgb(DARKWOOD));
    }
    b.add("Mattress", Sh::Round(0.15), vec3(0.0, 0.0, 0.5), vec3(w, l - 0.06, 0.24), rgb(0xf5f3ee)).rough(0.95);
    b.add("Blanket", Sh::Round(0.12), vec3(0.0, -0.28, 0.56), vec3(w + 0.06, l - 0.6, 0.16), blanket).rough(0.95);
    b.add("Blanket Fold", Sh::Round(0.5), vec3(0.0, 0.3, 0.63), vec3(w + 0.04, 0.2, 0.1), rgb(0xf5f3ee)).rough(0.95);
    let pw = if w > 1.2 { w / 2.0 - 0.1 } else { w - 0.2 };
    let n = if w > 1.2 { 2 } else { 1 };
    for i in 0..n {
        let x = if n == 2 { (i as f32 - 0.5) * (pw + 0.08) } else { 0.0 };
        b.add(&format!("Pillow {}", i + 1), Sh::Round(0.6), vec3(x, l / 2.0 - 0.3, 0.68), vec3(pw, 0.38, 0.14), rgb(WHITE)).rough(0.95);
    }
    b.bx("Headboard", vec3(-w / 2.0 - 0.08, l / 2.0, 0.0), vec3(w / 2.0 + 0.08, l / 2.0 + 0.07, 1.1), rgb(WOOD)).rough(0.5);
    b.bx("Headboard Panel", vec3(-w / 2.0 + 0.05, l / 2.0 - 0.02, 0.55), vec3(w / 2.0 - 0.05, l / 2.0, 1.0), blanket).rough(0.95);
}

fn nightstand(b: &mut B) {
    b.bx("Body", vec3(-0.25, -0.2, 0.05), vec3(0.25, 0.2, 0.55), rgb(LIGHTWOOD)).rough(0.5);
    b.bx("Drawer", vec3(-0.22, -0.215, 0.32), vec3(0.22, -0.2, 0.52), rgb(0xd8b582));
    b.add("Handle", Sh::Sphere, vec3(0.0, -0.23, 0.42), Vec3::splat(0.04), rgb(GOLD)).metal(1.0).rough(0.3);
    b.cyl("Lamp Base", vec3(0.0, 0.05, 0.55), 0.07, 0.04, rgb(0x444444));
    b.cyl("Lamp Stem", vec3(0.0, 0.05, 0.59), 0.012, 0.22, rgb(METAL)).metal(1.0);
    b.add("Lamp Shade", Sh::Cyl(24), vec3(0.0, 0.05, 0.86), vec3(0.24, 0.24, 0.18), rgb(0xf6e7c8)).emit(1.5).rough(0.9);
}

fn wardrobe(b: &mut B, c: Color) {
    b.bx("Body", vec3(-0.6, -0.3, 0.05), vec3(0.6, 0.3, 2.0), c).rough(0.5);
    b.bx("Plinth", vec3(-0.58, -0.28, 0.0), vec3(0.58, 0.28, 0.05), rgb(DARKWOOD));
    b.bx("Crown", vec3(-0.63, -0.33, 2.0), vec3(0.63, 0.33, 2.05), c);
    for (i, x) in [-0.3f32, 0.3].into_iter().enumerate() {
        b.bx(&format!("Door {}", i + 1), vec3(x - 0.29, -0.32, 0.1), vec3(x + 0.29, -0.3, 1.95), c).rough(0.45);
        b.bx(&format!("Handle {}", i + 1), vec3(-x * 0.1 - 0.012, -0.35, 0.9), vec3(-x * 0.1 + 0.012, -0.32, 1.2), rgb(METAL)).metal(1.0).rough(0.3);
    }
}

fn wardrobe_low(b: &mut B) {
    b.bx("Body", vec3(-0.8, -0.22, 0.05), vec3(0.8, 0.22, 0.85), rgb(DARKWOOD)).rough(0.45);
    for (i, x) in [-0.4f32, 0.4].into_iter().enumerate() {
        b.bx(&format!("Door {}", i + 1), vec3(x - 0.38, -0.235, 0.1), vec3(x + 0.38, -0.22, 0.8), rgb(WOOD));
    }
    b.add("Vase", Sh::Sphere, vec3(0.4, 0.0, 0.98), vec3(0.18, 0.18, 0.28), rgb(0x3d7fb3)).rough(0.2);
}

fn bookshelf(b: &mut B, w: f32) {
    let (h, d) = (1.9, 0.32);
    let c = rgb(DARKWOOD);
    b.bx("Side L", vec3(-w / 2.0, -d / 2.0, 0.0), vec3(-w / 2.0 + 0.03, d / 2.0, h), c);
    b.bx("Side R", vec3(w / 2.0 - 0.03, -d / 2.0, 0.0), vec3(w / 2.0, d / 2.0, h), c);
    b.bx("Back", vec3(-w / 2.0, d / 2.0 - 0.015, 0.0), vec3(w / 2.0, d / 2.0, h), c);
    let shelves = 5;
    let cols = [0xb03a2e, 0x2e6fb0, 0x3a9a5a, 0xd9a33a, 0x7a4fa0, 0x2a2a2a, 0xe0d8c8, 0x8a5a3a];
    let mut seed = 7u32;
    for s in 0..shelves {
        let z = s as f32 * h / shelves as f32;
        b.bx(&format!("Shelf {}", s + 1), vec3(-w / 2.0 + 0.03, -d / 2.0, z), vec3(w / 2.0 - 0.03, d / 2.0 - 0.015, z + 0.025), c);
        if s + 1 < shelves {
            let mut x = -w / 2.0 + 0.06;
            let mut k = 0;
            while x < w / 2.0 - 0.12 && k < 12 {
                seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
                let bw = 0.03 + (seed >> 16) as f32 / 65536.0 * 0.04;
                let bh = 0.2 + ((seed >> 8) & 255) as f32 / 255.0 * 0.12;
                if (seed >> 4) % 7 == 0 {
                    x += 0.08;
                    continue;
                }
                b.bx(&format!("Book {}-{}", s + 1, k + 1), vec3(x, -d / 2.0 + 0.05, z + 0.025), vec3(x + bw, d / 2.0 - 0.04, z + 0.025 + bh), rgb(cols[(seed >> 20) as usize % cols.len()])).rough(0.8);
                x += bw + 0.004;
                k += 1;
            }
        }
    }
    b.bx("Top", vec3(-w / 2.0, -d / 2.0, h), vec3(w / 2.0, d / 2.0, h + 0.03), c);
}

fn desk(b: &mut B) {
    let c = rgb(0xe5e1d8);
    b.bx("Top", vec3(-0.65, -0.32, 0.72), vec3(0.65, 0.32, 0.76), c).rough(0.4);
    b.bx("Drawers", vec3(0.25, -0.3, 0.0), vec3(0.62, 0.3, 0.72), c);
    for i in 0..3 {
        let z = 0.06 + i as f32 * 0.22;
        b.bx(&format!("Drawer {}", i + 1), vec3(0.27, -0.315, z), vec3(0.6, -0.3, z + 0.19), rgb(0xd5d0c4));
        b.bx(&format!("Drawer Handle {}", i + 1), vec3(0.38, -0.33, z + 0.15), vec3(0.49, -0.315, z + 0.165), rgb(METAL)).metal(1.0);
    }
    b.bx("Leg L", vec3(-0.63, -0.3, 0.0), vec3(-0.59, 0.3, 0.72), c);
    b.bx("Monitor Stand", vec3(-0.12, 0.1, 0.76), vec3(-0.08, 0.14, 0.98), rgb(0x333338));
    b.bx("Monitor Foot", vec3(-0.22, 0.02, 0.76), vec3(0.02, 0.2, 0.775), rgb(0x333338));
    b.bx("Monitor", vec3(-0.42, 0.06, 0.9), vec3(0.22, 0.1, 1.26), rgb(BLACK)).rough(0.2);
    b.bx("Monitor Screen", vec3(-0.4, 0.055, 0.92), vec3(0.2, 0.06, 1.24), rgb(0x3d6fd6)).emit(2.0).rough(0.1);
    b.bx("Keyboard", vec3(-0.32, -0.2, 0.76), vec3(0.08, -0.05, 0.78), rgb(0x2a2a2e));
    b.bx("Mouse", vec3(0.14, -0.16, 0.76), vec3(0.2, -0.08, 0.785), rgb(0x2a2a2e));
    b.add("Mug", Sh::Cyl(16), vec3(0.45, 0.1, 0.81), vec3(0.08, 0.08, 0.1), rgb(0xc94b3b));
}

fn office_chair(b: &mut B) {
    let c = rgb(0x2b2d33);
    b.add("Seat", Sh::Round(0.4), vec3(0.0, 0.0, 0.48), vec3(0.5, 0.48, 0.09), c).rough(0.9);
    b.add("Back", Sh::Round(0.4), vec3(0.0, 0.25, 0.85), vec3(0.46, 0.08, 0.6), c).rough(0.9).tilt(vec3(-8.0, 0.0, 0.0));
    b.cyl("Post", vec3(0.0, 0.0, 0.08), 0.03, 0.38, rgb(METAL)).metal(1.0).rough(0.3);
    for i in 0..5 {
        let a = i as f32 * 72.0;
        let dir = rotz(vec3(0.0, 0.28, 0.0), a);
        b.add(&format!("Base Leg {}", i + 1), Sh::Box, vec3(dir.x / 2.0, dir.y / 2.0, 0.07), vec3(0.04, 0.3, 0.03), c).tilt(vec3(0.0, 0.0, a));
        b.add(&format!("Wheel {}", i + 1), Sh::Sphere, vec3(dir.x, dir.y, 0.03), Vec3::splat(0.06), rgb(BLACK));
    }
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        b.bx(&format!("Armrest {}", i + 1), vec3(s * 0.27 - 0.03, -0.15, 0.65), vec3(s * 0.27 + 0.03, 0.15, 0.68), c);
        b.bx(&format!("Arm Post {}", i + 1), vec3(s * 0.27 - 0.015, -0.015, 0.5), vec3(s * 0.27 + 0.015, 0.015, 0.65), c);
    }
}

fn tv(b: &mut B) {
    b.bx("Stand", vec3(-0.85, -0.22, 0.05), vec3(0.85, 0.22, 0.5), rgb(DARKWOOD)).rough(0.45);
    b.bx("Stand Feet", vec3(-0.8, -0.18, 0.0), vec3(0.8, 0.18, 0.05), rgb(BLACK));
    for (i, x) in [-0.42f32, 0.42].into_iter().enumerate() {
        b.bx(&format!("Stand Door {}", i + 1), vec3(x - 0.4, -0.235, 0.1), vec3(x + 0.4, -0.22, 0.45), rgb(WOOD));
    }
    b.bx("Neck", vec3(-0.08, 0.0, 0.5), vec3(0.08, 0.05, 0.62), rgb(BLACK));
    b.bx("Screen Body", vec3(-0.72, 0.0, 0.6), vec3(0.72, 0.05, 1.42), rgb(BLACK)).rough(0.2);
    b.bx("Screen", vec3(-0.69, -0.005, 0.63), vec3(0.69, 0.0, 1.39), rgb(0x203a6a)).emit(1.2).rough(0.05);
    b.bx("Speaker", vec3(-0.45, -0.15, 0.5), vec3(0.45, -0.05, 0.57), rgb(0x2a2a2e));
}

fn counter(b: &mut B, len: f32) {
    let l = len.max(1.0);
    let cab = rgb(0xf4f1ea);
    b.bx("Cabinets", vec3(-l / 2.0, -0.3, 0.1), vec3(l / 2.0, 0.3, 0.88), cab).rough(0.5);
    b.bx("Toe Kick", vec3(-l / 2.0 + 0.05, -0.25, 0.0), vec3(l / 2.0 - 0.05, 0.3, 0.1), rgb(0x3a3a3a));
    b.bx("Countertop", vec3(-l / 2.0 - 0.02, -0.32, 0.88), vec3(l / 2.0 + 0.02, 0.32, 0.92), rgb(0x3b3d42)).rough(0.15);
    let doors = (l / 0.6).floor().max(1.0) as usize;
    let dw = l / doors as f32;
    for i in 0..doors {
        let x = -l / 2.0 + dw * (i as f32 + 0.5);
        b.bx(&format!("Door {}", i + 1), vec3(x - dw / 2.0 + 0.015, -0.315, 0.13), vec3(x + dw / 2.0 - 0.015, -0.3, 0.85), cab);
        b.bx(&format!("Handle {}", i + 1), vec3(x - 0.08, -0.335, 0.78), vec3(x + 0.08, -0.315, 0.795), rgb(METAL)).metal(1.0).rough(0.3);
    }
    // Sink (left) and hob (right).
    let sx = -l / 2.0 + 0.45;
    b.bx("Sink", vec3(sx - 0.25, -0.2, 0.86), vec3(sx + 0.25, 0.18, 0.925), rgb(0xc9ccd1)).metal(0.9).rough(0.25);
    b.bx("Sink Basin", vec3(sx - 0.22, -0.17, 0.87), vec3(sx + 0.22, 0.15, 0.93), rgb(0x8d9095)).metal(0.9).rough(0.3);
    b.cyl("Faucet", vec3(sx, 0.24, 0.92), 0.018, 0.3, rgb(METAL)).metal(1.0).rough(0.2);
    b.bx("Faucet Spout", vec3(sx - 0.015, 0.06, 1.18), vec3(sx + 0.015, 0.26, 1.21), rgb(METAL)).metal(1.0).rough(0.2);
    if l >= 1.6 {
        let hx = l / 2.0 - 0.42;
        b.bx("Hob", vec3(hx - 0.3, -0.25, 0.92), vec3(hx + 0.3, 0.25, 0.93), rgb(0x111111)).rough(0.1);
        for (i, (dx, dy)) in [(-0.14, -0.11), (0.14, -0.11), (-0.14, 0.11), (0.14, 0.11)].into_iter().enumerate() {
            b.add(&format!("Burner {}", i + 1), Sh::Tube(0.75), vec3(hx + dx, dy, 0.935), vec3(0.17, 0.17, 0.006), rgb(0x555555));
        }
        b.bx("Hood", vec3(hx - 0.32, 0.0, 1.6), vec3(hx + 0.32, 0.32, 1.75), rgb(METAL)).metal(0.9).rough(0.3);
        b.bx("Hood Chimney", vec3(hx - 0.12, 0.12, 1.75), vec3(hx + 0.12, 0.32, 2.6), rgb(METAL)).metal(0.9).rough(0.3);
    }
    // Wall cabinets.
    let ux = if l >= 1.6 { -0.25 } else { 0.0 };
    let uw = if l >= 1.6 { l - 1.0 } else { l };
    if uw > 0.4 {
        b.bx("Wall Cabinets", vec3(ux - uw / 2.0 - 0.25 + 0.25, 0.0, 1.5), vec3(ux + uw / 2.0, 0.32, 2.2), cab).rough(0.5);
    }
    b.add("Fruit Bowl", Sh::Sphere, vec3(0.0, 0.0, 0.95), vec3(0.3, 0.3, 0.1), rgb(0xe9e4da));
    for (i, (dx, c)) in [(-0.05f32, 0xd73b2b), (0.06, 0xe8b23a), (0.0, 0x6fae3b)].into_iter().enumerate() {
        b.add(&format!("Fruit {}", i + 1), Sh::Sphere, vec3(dx, (i as f32 - 1.0) * 0.05, 1.0), Vec3::splat(0.08), rgb(c)).rough(0.4);
    }
}

fn fridge(b: &mut B) {
    let c = rgb(0xe4e6e8);
    b.add("Body", Sh::Round(0.06), vec3(0.0, 0.0, 0.93), vec3(0.8, 0.7, 1.86), c).metal(0.6).rough(0.25);
    b.bx("Door Line", vec3(-0.4, -0.355, 1.15), vec3(0.4, -0.345, 1.17), rgb(0x9a9ea3));
    b.bx("Handle Top", vec3(0.3, -0.4, 1.3), vec3(0.33, -0.36, 1.7), rgb(METAL)).metal(1.0).rough(0.2);
    b.bx("Handle Bottom", vec3(0.3, -0.4, 0.55), vec3(0.33, -0.36, 1.05), rgb(METAL)).metal(1.0).rough(0.2);
    b.bx("Display", vec3(-0.25, -0.36, 1.45), vec3(-0.1, -0.35, 1.55), rgb(0x2266cc)).emit(2.0);
}

fn floor_lamp(b: &mut B) {
    b.cyl("Base", Vec3::ZERO, 0.16, 0.03, rgb(0x2a2a2a)).metal(0.6);
    b.cyl("Pole", vec3(0.0, 0.0, 0.03), 0.015, 1.45, rgb(GOLD)).metal(1.0).rough(0.3);
    b.add("Shade", Sh::Cyl(24), vec3(0.0, 0.0, 1.55), vec3(0.42, 0.42, 0.3), rgb(0xf6e7c8)).emit(2.5).rough(0.9);
    b.light("Bulb", vec3(0.0, 0.0, 1.5), 60.0);
}

fn ceiling_light(b: &mut B, at: Vec3) {
    b.cyl("Mount", at - vec3(0.0, 0.0, 0.05), 0.06, 0.05, rgb(WHITE));
    b.add("Fixture", Sh::Sphere, at - vec3(0.0, 0.0, 0.12), vec3(0.42, 0.42, 0.18), rgb(0xfff4dc)).emit(5.0).rough(0.4);
    b.light("Light", at - vec3(0.0, 0.0, 0.4), 220.0);
}

fn rug(b: &mut B, w: f32, d: f32, c: Color) {
    b.bx("Rug", vec3(-w / 2.0, -d / 2.0, 0.0), vec3(w / 2.0, d / 2.0, 0.015), c).rough(1.0);
    b.bx("Rug Border", vec3(-w / 2.0 + 0.12, -d / 2.0 + 0.12, 0.0), vec3(w / 2.0 - 0.12, d / 2.0 - 0.12, 0.02), Color::new(c.r * 0.7 + 0.25, c.g * 0.7 + 0.25, c.b * 0.7 + 0.2, 1.0)).rough(1.0);
}

fn plant(b: &mut B) {
    b.add("Pot", Sh::Cyl(20), vec3(0.0, 0.0, 0.2), vec3(0.34, 0.34, 0.4), rgb(0xc26a43)).rough(0.8);
    b.cyl("Soil", vec3(0.0, 0.0, 0.38), 0.15, 0.02, rgb(0x3b2a1e));
    for (i, (x, y, z, s)) in [(0.0, 0.0, 0.75, 0.42), (0.12, 0.06, 0.6, 0.3), (-0.1, -0.08, 0.62, 0.3), (0.02, -0.1, 0.95, 0.26)].into_iter().enumerate() {
        b.add(&format!("Leaves {}", i + 1), Sh::Ico, vec3(x, y, z), vec3(s, s, s * 1.15), rgb([0x3f8f3a, 0x4fa047, 0x2f7a33, 0x5aad4f][i])).rough(0.8);
    }
    b.cyl("Stem", vec3(0.0, 0.0, 0.38), 0.015, 0.4, rgb(0x4a6b2a));
}

fn toilet(b: &mut B) {
    let w = rgb(WHITE);
    b.add("Bowl", Sh::Round(0.6), vec3(0.0, -0.1, 0.22), vec3(0.4, 0.5, 0.42), w).rough(0.15);
    b.add("Seat", Sh::Tube(0.7), vec3(0.0, -0.12, 0.44), vec3(0.4, 0.48, 0.03), w).rough(0.2);
    b.add("Tank", Sh::Round(0.3), vec3(0.0, 0.22, 0.62), vec3(0.42, 0.18, 0.4), w).rough(0.15);
    b.bx("Button", vec3(-0.04, 0.18, 0.82), vec3(0.04, 0.26, 0.83), rgb(METAL)).metal(1.0);
}

fn bathtub(b: &mut B) {
    let w = rgb(WHITE);
    b.add("Tub", Sh::Round(0.25), vec3(0.0, 0.0, 0.3), vec3(1.7, 0.8, 0.6), w).rough(0.15);
    b.add("Water", Sh::Round(0.4), vec3(0.0, 0.0, 0.52), vec3(1.5, 0.62, 0.06), rgb(0x8fd0ec)).rough(0.02).metal(0.2);
    b.cyl("Tap", vec3(0.75, 0.0, 0.6), 0.02, 0.2, rgb(METAL)).metal(1.0).rough(0.2);
}

fn sink(b: &mut B) {
    b.bx("Vanity", vec3(-0.4, -0.25, 0.0), vec3(0.4, 0.25, 0.8), rgb(LIGHTWOOD)).rough(0.5);
    b.add("Basin", Sh::Round(0.4), vec3(0.0, -0.02, 0.85), vec3(0.6, 0.42, 0.12), rgb(WHITE)).rough(0.15);
    b.cyl("Faucet", vec3(0.0, 0.18, 0.85), 0.015, 0.2, rgb(METAL)).metal(1.0).rough(0.2);
    b.bx("Mirror", vec3(-0.35, 0.22, 1.1), vec3(0.35, 0.25, 1.8), rgb(0xd5e6ee)).metal(1.0).rough(0.02);
}

// ─────────────────────────── outdoor ───────────────────────────

fn tree(b: &mut B, h: f32, leaf: Color) {
    let s = h / 5.0;
    b.add("Trunk", Sh::Cyl(12), vec3(0.0, 0.0, 1.4 * s), vec3(0.45 * s, 0.45 * s, 2.8 * s), rgb(0x6b4a2b)).rough(0.95);
    b.add("Branch", Sh::Cyl(8), vec3(0.35 * s, 0.0, 2.5 * s), vec3(0.18 * s, 0.18 * s, 1.0 * s), rgb(0x6b4a2b)).tilt(vec3(0.0, 40.0, 0.0));
    for (i, (x, y, z, r)) in [(0.0, 0.0, 3.6, 1.5), (0.9, 0.3, 3.1, 1.0), (-0.8, -0.3, 3.2, 1.05), (0.2, -0.8, 3.0, 0.95), (-0.2, 0.8, 3.3, 1.0), (0.1, 0.1, 4.4, 1.0)].into_iter().enumerate() {
        let k = 0.85 + 0.1 * (i % 3) as f32;
        let c = Color::new(leaf.r * k, leaf.g * k, leaf.b * k, 1.0);
        b.add(&format!("Leaves {}", i + 1), Sh::Ico, vec3(x * s, y * s, z * s), Vec3::splat(2.0 * r * s), c).rough(0.9);
    }
}

fn pine(b: &mut B, h: f32, leaf: Color) {
    let s = h / 6.0;
    b.add("Trunk", Sh::Cyl(10), vec3(0.0, 0.0, 0.8 * s), vec3(0.35 * s, 0.35 * s, 1.6 * s), rgb(0x5d3f24)).rough(0.95);
    for (i, (z, r, hh)) in [(1.0, 1.5, 2.0), (2.3, 1.15, 1.8), (3.5, 0.8, 1.6), (4.6, 0.5, 1.4)].into_iter().enumerate() {
        let k = 0.9 + 0.08 * i as f32;
        b.add(&format!("Needles {}", i + 1), Sh::Cone, vec3(0.0, 0.0, (z + hh / 2.0) * s), vec3(2.0 * r * s, 2.0 * r * s, hh * s), Color::new(leaf.r * k, leaf.g * k, leaf.b * k, 1.0)).rough(0.9);
    }
}

fn bush(b: &mut B, c: Color) {
    for (i, (x, y, r)) in [(0.0, 0.0, 0.55), (0.4, 0.15, 0.4), (-0.38, -0.1, 0.42), (0.1, -0.3, 0.35)].into_iter().enumerate() {
        b.add(&format!("Leaves {}", i + 1), Sh::Ico, vec3(x, y, r * 0.8), Vec3::splat(2.0 * r), Color::new(c.r * (0.9 + 0.05 * i as f32), c.g * (0.9 + 0.05 * i as f32), c.b, 1.0)).rough(0.9);
    }
}

fn rock(b: &mut B, s: f32, c: Color) {
    b.add("Rock", Sh::Ico, vec3(0.0, 0.0, 0.3 * s), vec3(1.0 * s, 0.8 * s, 0.65 * s), c).rough(0.95).tilt(vec3(8.0, -6.0, 25.0));
    b.add("Rock Small", Sh::Ico, vec3(0.55 * s, -0.35 * s, 0.15 * s), vec3(0.45 * s, 0.4 * s, 0.32 * s), c).rough(0.95).tilt(vec3(-10.0, 12.0, 70.0));
}

fn fence(b: &mut B, len: f32, c: Color) {
    let l = len.clamp(1.0, 200.0);
    let posts = (l / 1.5).ceil().max(1.0) as usize;
    for i in 0..=posts {
        let x = -l / 2.0 + l * i as f32 / posts as f32;
        b.bx(&format!("Post {}", i + 1), vec3(x - 0.05, -0.05, 0.0), vec3(x + 0.05, 0.05, 1.1), c);
        b.add(&format!("Post Cap {}", i + 1), Sh::Pyramid(4), vec3(x, 0.0, 1.15), vec3(0.12, 0.12, 0.1), c);
    }
    for (i, z) in [0.35f32, 0.85].into_iter().enumerate() {
        b.bx(&format!("Rail {}", i + 1), vec3(-l / 2.0, -0.02, z), vec3(l / 2.0, 0.02, z + 0.08), c);
    }
    let pickets = (l / 0.18) as usize;
    for i in 0..pickets {
        let x = -l / 2.0 + 0.09 + i as f32 * 0.18;
        if (x - (-l / 2.0)).rem_euclid(l / posts as f32) < 0.08 {
            continue;
        }
        b.bx(&format!("Picket {}", i + 1), vec3(x - 0.04, -0.045, 0.05), vec3(x + 0.04, -0.025, 0.98), c);
    }
}

fn street_lamp(b: &mut B) {
    let c = rgb(0x2b2f33);
    b.cyl("Base", Vec3::ZERO, 0.18, 0.4, c).metal(0.7).rough(0.4);
    b.cyl("Pole", vec3(0.0, 0.0, 0.4), 0.06, 3.8, c).metal(0.7).rough(0.4);
    b.bx("Arm", vec3(-0.04, -0.75, 4.05), vec3(0.04, 0.0, 4.12), c).metal(0.7);
    b.add("Head", Sh::Pyramid(4), vec3(0.0, -0.75, 4.08), vec3(0.45, 0.45, 0.25), c).metal(0.7);
    b.bx("Bulb", vec3(-0.16, -0.91, 3.9), vec3(0.16, -0.59, 3.96), rgb(0xffe3a0)).emit(12.0);
    b.light("Light", vec3(0.0, -0.75, 3.7), 300.0);
}

fn bench(b: &mut B, c: Color) {
    for i in 0..3 {
        let y = -0.2 + i as f32 * 0.14;
        b.bx(&format!("Seat Slat {}", i + 1), vec3(-0.9, y - 0.055, 0.42), vec3(0.9, y + 0.055, 0.46), c).rough(0.7);
    }
    for i in 0..2 {
        let z = 0.62 + i as f32 * 0.16;
        b.add(&format!("Back Slat {}", i + 1), Sh::Box, vec3(0.0, 0.24, z), vec3(1.8, 0.03, 0.11), c).tilt(vec3(-12.0, 0.0, 0.0));
    }
    let iron = rgb(0x2b2f33);
    for (i, x) in [-0.75f32, 0.75].into_iter().enumerate() {
        b.bx(&format!("Leg Front {}", i + 1), vec3(x - 0.03, -0.24, 0.0), vec3(x + 0.03, -0.18, 0.42), iron).metal(0.8);
        b.bx(&format!("Leg Back {}", i + 1), vec3(x - 0.03, 0.18, 0.0), vec3(x + 0.03, 0.24, 0.9), iron).metal(0.8);
        b.bx(&format!("Armrest {}", i + 1), vec3(x - 0.04, -0.26, 0.6), vec3(x + 0.04, 0.24, 0.64), iron).metal(0.8);
        b.bx(&format!("Arm Post {}", i + 1), vec3(x - 0.02, -0.24, 0.42), vec3(x + 0.02, -0.2, 0.6), iron).metal(0.8);
    }
}

fn car(b: &mut B, c: Color) {
    // Length along X, front at +X.
    b.add("Body", Sh::Round(0.25), vec3(0.0, 0.0, 0.62), vec3(4.2, 1.8, 0.7), c).metal(0.6).rough(0.25);
    b.add("Cabin", Sh::Round(0.35), vec3(-0.25, 0.0, 1.18), vec3(2.2, 1.6, 0.6), c).metal(0.6).rough(0.25);
    b.add("Windshield", Sh::Box, vec3(0.88, 0.0, 1.18), vec3(0.05, 1.45, 0.5), rgb(0x1e2a36)).tilt(vec3(0.0, -35.0, 0.0)).rough(0.05).metal(0.4);
    b.add("Rear Window", Sh::Box, vec3(-1.36, 0.0, 1.18), vec3(0.05, 1.4, 0.45), rgb(0x1e2a36)).tilt(vec3(0.0, 35.0, 0.0)).rough(0.05).metal(0.4);
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        b.bx(&format!("Side Window {}", i + 1), vec3(-1.15, s * 0.8 - 0.02, 1.0), vec3(0.65, s * 0.8 + 0.02, 1.38), rgb(0x1e2a36)).rough(0.05).metal(0.4);
        b.bx(&format!("Mirror {}", i + 1), vec3(0.6, s * 0.95 - 0.08, 1.0), vec3(0.75, s * 0.95 + 0.08, 1.1), c).metal(0.6);
        b.bx(&format!("Handle {}", i + 1), vec3(-0.1, s * 0.905 - 0.01, 0.8), vec3(0.1, s * 0.905 + 0.01, 0.83), rgb(METAL)).metal(1.0);
        b.bx(&format!("Headlight {}", i + 1), vec3(2.06, s * 0.6 - 0.2, 0.62), vec3(2.12, s * 0.6 + 0.2, 0.75), rgb(0xfff6d8)).emit(8.0);
        b.bx(&format!("Taillight {}", i + 1), vec3(-2.12, s * 0.65 - 0.18, 0.66), vec3(-2.06, s * 0.65 + 0.18, 0.78), rgb(0xe02020)).emit(4.0);
    }
    b.bx("Grille", vec3(2.08, -0.4, 0.42), vec3(2.13, 0.4, 0.58), rgb(BLACK));
    b.bx("Bumper Front", vec3(2.0, -0.85, 0.3), vec3(2.15, 0.85, 0.42), rgb(0x2a2a2a));
    b.bx("Bumper Back", vec3(-2.15, -0.85, 0.3), vec3(-2.0, 0.85, 0.42), rgb(0x2a2a2a));
    b.bx("Plate", vec3(-2.17, -0.25, 0.45), vec3(-2.14, 0.25, 0.58), rgb(0xf4f4f0));
    for (i, (x, y)) in [(1.35, -0.85), (1.35, 0.85), (-1.35, -0.85), (-1.35, 0.85)].into_iter().enumerate() {
        b.add(&format!("Tire {}", i + 1), Sh::Cyl(24), vec3(x, y, 0.36), vec3(0.72, 0.72, 0.28), rgb(0x18181a)).tilt(vec3(90.0, 0.0, 0.0)).rough(0.95);
        b.add(&format!("Rim {}", i + 1), Sh::Cyl(16), vec3(x, y * 1.02, 0.36), vec3(0.42, 0.42, 0.29), rgb(0xc8ccd0)).tilt(vec3(90.0, 0.0, 0.0)).metal(1.0).rough(0.25);
    }
}

/// One cross-section of a lofted hull: at `x`, half width `hw` at the beltline
/// `zm`, bottom `zb`, top `zt` with half width `tw`.
struct Sec {
    x: f32,
    hw: f32,
    zb: f32,
    zm: f32,
    zt: f32,
    tw: f32,
}

/// A smooth-ish closed hull lofted through cross-sections along X.
fn hull(secs: &[Sec]) -> MeshData {
    let mut m = MeshData::default();
    let ring = |s: &Sec| -> Vec<Vec3> {
        let lo = s.zb + (s.zm - s.zb) * 0.35;
        let hi = s.zm + (s.zt - s.zm) * 0.45;
        let wi = s.tw + (s.hw - s.tw) * 0.55;
        vec![
            vec3(s.x, -s.hw * 0.86, s.zb),
            vec3(s.x, s.hw * 0.86, s.zb),
            vec3(s.x, s.hw, lo),
            vec3(s.x, s.hw, s.zm),
            vec3(s.x, wi, hi),
            vec3(s.x, s.tw, s.zt),
            vec3(s.x, -s.tw, s.zt),
            vec3(s.x, -wi, hi),
            vec3(s.x, -s.hw, s.zm),
            vec3(s.x, -s.hw, lo),
        ]
    };
    let n = 10u32;
    for s in secs {
        m.verts.extend(ring(s));
    }
    let axis = |k: usize| vec3(secs[k].x, 0.0, (secs[k].zb + secs[k].zt) / 2.0);
    for k in 0..secs.len() - 1 {
        let (a, b) = (k as u32 * n, (k as u32 + 1) * n);
        for i in 0..n {
            let j = (i + 1) % n;
            let mut f = vec![a + i, a + j, b + j, b + i];
            let c = (axis(k) + axis(k + 1)) / 2.0;
            if m.face_normal(&f).dot(m.face_center(&f) - c) < 0.0 {
                f.reverse();
            }
            m.faces.push(f);
        }
    }
    // End caps.
    let last = (secs.len() as u32 - 1) * n;
    for (base, dir) in [(0u32, -1.0f32), (last, 1.0)] {
        let mut f: Vec<u32> = (base..base + n).collect();
        if m.face_normal(&f).x * dir < 0.0 {
            f.reverse();
        }
        m.faces.push(f);
    }
    m
}

fn sports_car(b: &mut B, c: Color, wing: bool) {
    // Length 4.6 m along X, front at +X, 2 m wide, 1.15 m tall.
    let sec = |x, hw, zb, zm, zt, tw| Sec { x, hw, zb, zm, zt, tw };
    let body = hull(&[
        sec(2.32, 0.78, 0.24, 0.38, 0.44, 0.55),
        sec(2.12, 0.94, 0.17, 0.46, 0.54, 0.74),
        sec(1.55, 1.0, 0.15, 0.58, 0.66, 0.84),
        sec(0.95, 1.0, 0.15, 0.66, 0.72, 0.86),
        sec(0.1, 0.98, 0.15, 0.7, 0.76, 0.86),
        sec(-0.7, 1.02, 0.15, 0.76, 0.82, 0.9),
        sec(-1.6, 1.03, 0.17, 0.8, 0.86, 0.92),
        sec(-2.15, 0.98, 0.24, 0.8, 0.86, 0.88),
        sec(-2.3, 0.92, 0.32, 0.76, 0.82, 0.84),
    ]);
    b.add("Body", Sh::Mesh(body), Vec3::ZERO, Vec3::ONE, c).metal(0.55).rough(0.22);
    let glass = rgb(0x111821);
    let canopy = hull(&[
        sec(1.05, 0.78, 0.68, 0.7, 0.72, 0.7),
        sec(0.35, 0.8, 0.72, 0.8, 1.05, 0.58),
        sec(-0.35, 0.83, 0.76, 0.86, 1.13, 0.56),
        sec(-0.9, 0.85, 0.8, 0.88, 1.08, 0.6),
        sec(-1.75, 0.86, 0.84, 0.88, 0.9, 0.78),
    ]);
    b.add("Canopy", Sh::Mesh(canopy), Vec3::ZERO, Vec3::ONE, glass).metal(0.6).rough(0.05);
    b.add("Roof", Sh::Box, vec3(-0.35, 0.0, 1.13), vec3(0.9, 1.0, 0.02), c).metal(0.55).rough(0.22);
    let black = rgb(0x121212);
    let carbon = rgb(0x202326);
    b.bx("Front Splitter", vec3(2.0, -0.9, 0.12), vec3(2.4, 0.9, 0.17), carbon).rough(0.4);
    b.bx("Front Intake", vec3(2.18, -0.55, 0.22), vec3(2.3, 0.55, 0.34), black);
    b.bx("Rear Diffuser", vec3(-2.38, -0.8, 0.14), vec3(-2.1, 0.8, 0.3), carbon).rough(0.4);
    b.bx("Rear Grille", vec3(-2.33, -0.7, 0.42), vec3(-2.28, 0.7, 0.6), black);
    b.bx("Taillight Bar", vec3(-2.34, -0.8, 0.66), vec3(-2.29, 0.8, 0.71), rgb(0xff2418)).emit(6.0);
    b.bx("Engine Vent", vec3(-1.6, -0.45, 0.86), vec3(-0.95, 0.45, 0.9), black);
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        let n = i + 1;
        b.add(&format!("Headlight {n}"), Sh::Box, vec3(2.07, s * 0.62, 0.5), vec3(0.32, 0.36, 0.04), rgb(0xf4fbff)).tilt(vec3(s * 8.0, -18.0, s * -22.0)).emit(10.0);
        b.bx(&format!("Side Intake {n}"), vec3(-1.25, s * 1.0 - 0.04, 0.42), vec3(-0.65, s * 1.0 + 0.04, 0.68), black);
        b.bx(&format!("Side Skirt {n}"), vec3(-1.05, s * 0.99 - 0.05, 0.14), vec3(1.05, s * 0.99 + 0.05, 0.24), carbon).rough(0.4);
        b.bx(&format!("Mirror {n}"), vec3(0.62, s * 0.95 - 0.12, 0.86), vec3(0.8, s * 0.95 + 0.12, 0.96), c).metal(0.55).rough(0.22);
        b.add(&format!("Mirror Arm {n}"), Sh::Box, vec3(0.7, s * 0.85, 0.82), vec3(0.06, 0.18, 0.04), black);
        b.add(&format!("Taillight {n}"), Sh::Box, vec3(-2.3, s * 0.68, 0.58), vec3(0.04, 0.3, 0.05), rgb(0xff2418)).tilt(vec3(s * 40.0, 0.0, 0.0)).emit(6.0);
        for (k, y) in [0.16f32, 0.34].into_iter().enumerate() {
            b.add(&format!("Exhaust {}", i * 2 + k + 1), Sh::Tube(0.75), vec3(-2.34, s * y, 0.36), vec3(0.11, 0.11, 0.16), rgb(0x9a9ea3)).tilt(vec3(0.0, 90.0, 0.0)).metal(1.0).rough(0.3);
        }
    }
    // Wheels: big low-profile tyres, five-spoke rims, brake discs and calipers.
    let rim = rgb(0x2b2d31);
    for (i, (x, y)) in [(1.42f32, -0.9f32), (1.42, 0.9), (-1.45, -0.9), (-1.45, 0.9)].into_iter().enumerate() {
        let n = i + 1;
        let s = y.signum();
        let r = if x > 0.0 { 0.35 } else { 0.37 };
        b.add(&format!("Wheel Arch {n}"), Sh::Cyl(24), vec3(x, s * 0.97, r), vec3(2.0 * r + 0.12, 2.0 * r + 0.12, 0.12), black).tilt(vec3(90.0, 0.0, 0.0));
        b.add(&format!("Tire {n}"), Sh::Tube(0.68), vec3(x, y, r), vec3(2.0 * r, 2.0 * r, 0.3), rgb(0x151517)).tilt(vec3(90.0, 0.0, 0.0)).rough(0.95);
        b.add(&format!("Rim {n}"), Sh::Cyl(20), vec3(x, y + s * 0.03, r), vec3(1.34 * r, 1.34 * r, 0.24), rim).tilt(vec3(90.0, 0.0, 0.0)).metal(1.0).rough(0.3);
        for k in 0..5 {
            let a = k as f32 * 72.0;
            b.add(&format!("Rim {n} Spoke {}", k + 1), Sh::Box, vec3(x, y + s * 0.16, r), vec3(0.07, 0.03, 1.25 * r), rgb(0xb9bec4)).tilt(vec3(0.0, a, 0.0)).metal(1.0).rough(0.25);
        }
        b.add(&format!("Hub {n}"), Sh::Cyl(12), vec3(x, y + s * 0.17, r), vec3(0.12, 0.12, 0.03), rgb(0xd8dce0)).tilt(vec3(90.0, 0.0, 0.0)).metal(1.0);
        b.add(&format!("Caliper {n}"), Sh::Box, vec3(x + 0.14, y + s * 0.11, r + 0.12), vec3(0.16, 0.04, 0.12), rgb(0xf2c200)).rough(0.4);
    }
    if wing {
        b.bx("Wing", vec3(-2.25, -0.85, 1.02), vec3(-1.95, 0.85, 1.05), carbon).rough(0.35);
        for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
            b.bx(&format!("Wing Stand {}", i + 1), vec3(-2.15, s * 0.5 - 0.03, 0.84), vec3(-2.05, s * 0.5 + 0.03, 1.02), carbon);
            b.bx(&format!("Wing Endplate {}", i + 1), vec3(-2.27, s * 0.86 - 0.015, 0.95), vec3(-1.93, s * 0.86 + 0.015, 1.1), carbon);
        }
    }
}

fn crate_box(b: &mut B, s: f32) {
    let c = rgb(0xb07a3e);
    let dark = rgb(0x7a5228);
    b.bx("Box", vec3(-s / 2.0, -s / 2.0, 0.0), vec3(s / 2.0, s / 2.0, s), c).rough(0.85);
    let e = s * 0.08;
    let h = s / 2.0 + 0.01;
    for (i, (lo, hi)) in [
        (vec3(-h, -h, 0.0), vec3(h, -h + e, e)),
        (vec3(-h, -h, s - e), vec3(h, -h + e, s)),
        (vec3(-h, h - e, 0.0), vec3(h, h, e)),
        (vec3(-h, h - e, s - e), vec3(h, h, s)),
        (vec3(-h, -h, 0.0), vec3(-h + e, h, e)),
        (vec3(h - e, -h, 0.0), vec3(h, h, e)),
        (vec3(-h, -h, s - e), vec3(-h + e, h, s)),
        (vec3(h - e, -h, s - e), vec3(h, h, s)),
        (vec3(-h, -h, 0.0), vec3(-h + e, -h + e, s)),
        (vec3(h - e, -h, 0.0), vec3(h, -h + e, s)),
        (vec3(-h, h - e, 0.0), vec3(-h + e, h, s)),
        (vec3(h - e, h - e, 0.0), vec3(h, h, s)),
    ]
    .into_iter()
    .enumerate()
    {
        b.bx(&format!("Edge {}", i + 1), lo, hi, dark);
    }
    let len = (2.0f32).sqrt() * (s - 2.0 * e);
    b.add("Brace", Sh::Box, vec3(0.0, -h + e / 2.0, s / 2.0), vec3(len, e * 0.9, e), dark).tilt(vec3(0.0, 45.0, 0.0));
}

fn chest(b: &mut B) {
    let wood = rgb(0x8a4f22);
    let gold = rgb(GOLD);
    b.bx("Base", vec3(-0.5, -0.32, 0.0), vec3(0.5, 0.32, 0.45), wood).rough(0.7);
    b.add("Lid", Sh::Cyl(20), vec3(0.0, 0.0, 0.45), vec3(0.64, 0.64, 1.0), wood).tilt(vec3(0.0, 90.0, 0.0)).rough(0.7);
    for (i, x) in [-0.38f32, 0.0, 0.38].into_iter().enumerate() {
        b.bx(&format!("Band {}", i + 1), vec3(x - 0.04, -0.335, 0.0), vec3(x + 0.04, 0.335, 0.45), gold).metal(1.0).rough(0.3);
        b.add(&format!("Lid Band {}", i + 1), Sh::Cyl(20), vec3(x, 0.0, 0.45), vec3(0.67, 0.67, 0.08), gold).tilt(vec3(0.0, 90.0, 0.0)).metal(1.0).rough(0.3);
    }
    b.bx("Lock", vec3(-0.08, -0.36, 0.3), vec3(0.08, -0.32, 0.5), gold).metal(1.0).rough(0.25);
    b.add("Keyhole", Sh::Sphere, vec3(0.0, -0.365, 0.39), Vec3::splat(0.03), rgb(BLACK));
}

fn sword(b: &mut B) {
    b.add("Blade", Sh::Box, vec3(0.0, 0.0, 1.0), vec3(0.08, 0.015, 1.1), rgb(0xd8dde3)).metal(1.0).rough(0.15);
    b.add("Tip", Sh::Pyramid(4), vec3(0.0, 0.0, 1.62), vec3(0.08, 0.015, 0.14), rgb(0xd8dde3)).metal(1.0).rough(0.15);
    b.bx("Fuller", vec3(-0.012, -0.009, 0.5), vec3(0.012, 0.009, 1.45), rgb(0xa9b0b8)).metal(1.0);
    b.add("Guard", Sh::Round(0.4), vec3(0.0, 0.0, 0.42), vec3(0.36, 0.06, 0.06), rgb(GOLD)).metal(1.0).rough(0.3);
    b.add("Grip", Sh::Cyl(12), vec3(0.0, 0.0, 0.27), vec3(0.04, 0.04, 0.26), rgb(0x4a2a1a)).rough(0.9);
    b.add("Pommel", Sh::Sphere, vec3(0.0, 0.0, 0.12), Vec3::splat(0.08), rgb(GOLD)).metal(1.0).rough(0.3);
    b.add("Gem", Sh::Sphere, vec3(0.0, -0.035, 0.42), Vec3::splat(0.04), rgb(0xd0203a)).emit(1.0).rough(0.05);
}

fn well(b: &mut B) {
    b.add("Wall", Sh::Tube(0.78), vec3(0.0, 0.0, 0.45), vec3(1.8, 1.8, 0.9), rgb(STONE)).rough(0.95);
    b.add("Rim", Sh::Tube(0.75), vec3(0.0, 0.0, 0.93), vec3(1.9, 1.9, 0.08), rgb(0xa09d98));
    b.cyl("Water", vec3(0.0, 0.0, 0.5), 0.68, 0.05, rgb(0x2a5f8a)).rough(0.05);
    for (i, x) in [-0.85f32, 0.85].into_iter().enumerate() {
        b.bx(&format!("Post {}", i + 1), vec3(x - 0.06, -0.06, 0.9), vec3(x + 0.06, 0.06, 2.3), rgb(WOOD));
    }
    b.add("Crank", Sh::Cyl(12), vec3(0.0, 0.0, 1.9), vec3(0.1, 0.1, 1.8), rgb(DARKWOOD)).tilt(vec3(0.0, 90.0, 0.0));
    b.bx("Rope", vec3(-0.01, -0.01, 1.35), vec3(0.01, 0.01, 1.9), rgb(0xc9b07a));
    b.add("Bucket", Sh::Cyl(16), vec3(0.0, 0.0, 1.22), vec3(0.25, 0.25, 0.26), rgb(WOOD)).rough(0.8);
    for (s, nm) in [(1.0f32, "Back"), (-1.0, "Front")] {
        b.add(&format!("Roof {nm}"), Sh::Box, vec3(0.0, s * 0.42, 2.45), vec3(2.2, 1.1, 0.06), rgb(0x8a3b2e)).tilt(vec3(-s * 35.0, 0.0, 0.0)).rough(0.85);
    }
}

fn tower(b: &mut B, h: f32, c: Color) {
    let r = 2.2;
    b.add("Body", Sh::Cyl(24), vec3(0.0, 0.0, h / 2.0), vec3(2.0 * r, 2.0 * r, h), c).rough(0.95);
    b.add("Band", Sh::Cyl(24), vec3(0.0, 0.0, h), vec3(2.0 * r + 0.4, 2.0 * r + 0.4, 0.3), c).rough(0.95);
    let n = 12;
    for i in 0..n {
        if i % 2 == 1 {
            continue;
        }
        let a = 360.0 * i as f32 / n as f32;
        let p = rotz(vec3(r + 0.05, 0.0, 0.0), a);
        b.add(&format!("Merlon {}", i / 2 + 1), Sh::Box, vec3(p.x, p.y, h + 0.5), vec3(0.4, 0.95, 0.7), c).tilt(vec3(0.0, 0.0, a)).rough(0.95);
    }
    b.add("Roof", Sh::Cone, vec3(0.0, 0.0, h + 0.15 + 2.0), vec3(2.0 * r - 0.3, 2.0 * r - 0.3, 4.0), rgb(0x3d4f7a)).rough(0.7);
    b.add("Flag Pole", Sh::Cyl(8), vec3(0.0, 0.0, h + 4.6), vec3(0.06, 0.06, 1.6), rgb(METAL)).metal(1.0);
    b.bx("Flag", vec3(0.03, -0.01, h + 4.8), vec3(0.8, 0.01, h + 5.3), rgb(0xd03030));
    b.bx("Door", vec3(-0.55, -r - 0.05, 0.0), vec3(0.55, -r + 0.3, 2.2), rgb(DARKWOOD));
    for (i, z) in [h * 0.45, h * 0.75].into_iter().enumerate() {
        b.bx(&format!("Window {}", i + 1), vec3(-0.2, -r - 0.03, z), vec3(0.2, -r + 0.3, z + 0.9), rgb(0x1a1d22));
    }
}

fn castle(b: &mut B, size: f32, c: Color) {
    let s = size.clamp(10.0, 80.0);
    let h = 6.0;
    let half = s / 2.0;
    for (i, (x, y)) in [(-half, -half), (half, -half), (half, half), (-half, half)].into_iter().enumerate() {
        b.sub(&format!("Tower {}", i + 1), vec3(x, y, 0.0), 0.0, |b| tower(b, h + 4.0, c));
    }
    let t = 1.2;
    let walls = [("Front", true, -half), ("Back", true, half), ("Left", false, -half), ("Right", false, half)];
    for (nm, along_x, v) in walls {
        let ops: Vec<Op> = if nm == "Front" { vec![Op { c: 0.0, w: 3.4, lo: 0.0, hi: 4.2, door: false }] } else { vec![] };
        let st = WallStyle { wall: c, trim: rgb(DARKWOOD), fill: false };
        wall(b, &format!("Wall {nm}"), along_x, -half + 2.0, half - 2.0, v - t / 2.0, v + t / 2.0, 0.0, h, &ops, &st);
        let n = ((s - 4.0) / 1.4) as usize;
        for i in 0..n {
            if i % 2 == 1 {
                continue;
            }
            let u = -half + 2.0 + 0.7 + i as f32 * 1.4;
            let (lo, hi) = if along_x { (vec3(u - 0.35, v - t / 2.0, h), vec3(u + 0.35, v + t / 2.0, h + 0.8)) } else { (vec3(v - t / 2.0, u - 0.35, h), vec3(v + t / 2.0, u + 0.35, h + 0.8)) };
            b.bx(&format!("Wall {nm} Merlon {}", i / 2 + 1), lo, hi, c).rough(0.95);
        }
    }
    b.bx("Gate", vec3(-1.6, -half - 0.1, 0.0), vec3(1.6, -half + 0.1, 4.0), rgb(DARKWOOD)).rough(0.8);
    for i in 0..5 {
        let x = -1.3 + i as f32 * 0.65;
        b.bx(&format!("Gate Bar {}", i + 1), vec3(x - 0.05, -half - 0.18, 0.0), vec3(x + 0.05, -half - 0.1, 4.0), rgb(0x333333)).metal(0.8);
    }
    b.bx("Courtyard", vec3(-half + 0.6, -half + 0.6, 0.0), vec3(half - 0.6, half - 0.6, 0.05), rgb(0x9b8f7a)).rough(0.95);
    b.sub("Keep", vec3(0.0, half * 0.3, 0.0), 0.0, |b| {
        b.bx("Body", vec3(-3.0, -2.5, 0.0), vec3(3.0, 2.5, 9.0), c).rough(0.95);
        b.bx("Door", vec3(-0.8, -2.6, 0.0), vec3(0.8, -2.45, 2.6), rgb(DARKWOOD));
        b.add("Roof", Sh::Pyramid(4), vec3(0.0, 0.0, 10.5), vec3(6.6, 5.6, 3.0), rgb(0x3d4f7a)).rough(0.7);
    });
}

fn bridge(b: &mut B, len: f32, c: Color) {
    let l = len.clamp(3.0, 200.0);
    let w = 3.0;
    let planks = (l / 0.35) as usize;
    for i in 0..planks {
        let x = -l / 2.0 + (i as f32 + 0.5) * l / planks as f32;
        let k = if i % 3 == 0 { 0.9 } else { 1.0 };
        b.bx(&format!("Plank {}", i + 1), vec3(x - 0.16, -w / 2.0, 1.0), vec3(x + 0.16, w / 2.0, 1.12), Color::new(c.r * k, c.g * k, c.b * k, 1.0)).rough(0.85);
    }
    for (i, y) in [-w / 2.0 + 0.1, w / 2.0 - 0.1].into_iter().enumerate() {
        b.bx(&format!("Beam {}", i + 1), vec3(-l / 2.0, y - 0.12, 0.75), vec3(l / 2.0, y + 0.12, 1.0), rgb(DARKWOOD));
        b.bx(&format!("Handrail {}", i + 1), vec3(-l / 2.0, y - 0.05, 2.0), vec3(l / 2.0, y + 0.05, 2.1), rgb(DARKWOOD));
        let posts = (l / 2.0).ceil() as usize;
        for p in 0..=posts {
            let x = -l / 2.0 + l * p as f32 / posts as f32;
            b.bx(&format!("Post {}-{}", i + 1, p + 1), vec3(x - 0.06, y - 0.06, 1.12), vec3(x + 0.06, y + 0.06, 2.0), rgb(DARKWOOD));
        }
    }
    for (i, x) in [-l / 2.0, l / 2.0].into_iter().enumerate() {
        b.bx(&format!("Pier {}", i + 1), vec3(x - 0.4, -w / 2.0, 0.0), vec3(x + 0.4, w / 2.0, 0.75), rgb(STONE)).rough(0.95);
    }
    if l > 8.0 {
        b.bx("Pier Middle", vec3(-0.4, -w / 2.0 + 0.3, 0.0), vec3(0.4, w / 2.0 - 0.3, 0.75), rgb(STONE)).rough(0.95);
    }
}

fn obby(b: &mut B, n: usize) {
    let n = n.clamp(3, 60);
    let cols = [0xe74c3c, 0xf39c12, 0xf1c40f, 0x2ecc71, 0x3498db, 0x9b59b6];
    b.bx("Start", vec3(-2.0, -2.0, 0.0), vec3(2.0, 2.0, 0.5), rgb(0x7f8c8d));
    b.cyl("Spawn", vec3(0.0, 0.0, 0.5), 1.0, 0.1, rgb(0x2ecc71)).emit(1.5);
    let mut x = 2.0;
    let mut z = 0.5;
    for i in 0..n {
        let gap = 1.8 + (i % 3) as f32 * 0.4;
        x += gap;
        z += 0.45;
        let size = if i % 4 == 3 { 1.0 } else { 1.8 };
        let y = if i % 2 == 0 { 0.6 } else { -0.6 };
        b.bx(&format!("Platform {}", i + 1), vec3(x, y - size / 2.0, z - 0.3), vec3(x + size, y + size / 2.0, z), rgb(cols[i % cols.len()])).rough(0.3);
        if i % 5 == 4 {
            b.bx(&format!("Lava {}", i + 1), vec3(x + 0.2, y - 0.3, z), vec3(x + size - 0.2, y + 0.3, z + 0.08), rgb(0xff4400)).emit(4.0);
        }
        x += size;
    }
    b.bx("Finish", vec3(x + 1.8, -2.0, z), vec3(x + 5.8, 2.0, z + 0.5), rgb(0xf1c40f)).emit(0.6);
    b.cyl("Trophy", vec3(x + 3.8, 0.0, z + 0.5), 0.3, 0.9, rgb(GOLD)).metal(1.0).rough(0.2);
}

fn shop(b: &mut B, c: Color) {
    let wood = rgb(WOOD);
    b.bx("Counter", vec3(-1.5, -0.4, 0.0), vec3(1.5, 0.4, 1.0), wood).rough(0.7);
    b.bx("Counter Top", vec3(-1.6, -0.5, 1.0), vec3(1.6, 0.5, 1.08), rgb(LIGHTWOOD));
    for (i, (x, y)) in [(-1.5, -0.4), (1.5, -0.4), (-1.5, 1.4), (1.5, 1.4)].into_iter().enumerate() {
        b.bx(&format!("Post {}", i + 1), vec3(x - 0.06, y - 0.06, 0.0), vec3(x + 0.06, y + 0.06, 2.6), wood);
    }
    let stripes = 6;
    for i in 0..stripes {
        let x = -1.7 + (i as f32 + 0.5) * 3.4 / stripes as f32;
        let k = if i % 2 == 0 { c } else { rgb(WHITE) };
        b.add(&format!("Awning {}", i + 1), Sh::Box, vec3(x, 0.4, 2.7), vec3(3.4 / stripes as f32, 2.4, 0.06), k).tilt(vec3(14.0, 0.0, 0.0)).rough(0.9);
    }
    b.bx("Sign", vec3(-0.9, -0.62, 2.2), vec3(0.9, -0.55, 2.55), rgb(0xf5e6c8));
    for (i, (x, k)) in [(-1.0f32, 0xd73b2b), (-0.5, 0xe8b23a), (0.0, 0x6fae3b), (0.5, 0xe07b2a), (1.0, 0x8e44ad)].into_iter().enumerate() {
        b.bx(&format!("Basket {}", i + 1), vec3(x - 0.2, -0.3, 1.08), vec3(x + 0.2, 0.1, 1.2), rgb(0xa67c45));
        for j in 0..3 {
            b.add(&format!("Fruit {}-{}", i + 1, j + 1), Sh::Sphere, vec3(x - 0.1 + j as f32 * 0.1, -0.1, 1.25), Vec3::splat(0.11), rgb(k)).rough(0.4);
        }
    }
}

/// Colour for block `i`: one colour, or a rainbow.
fn block_color(p: &Value, i: usize) -> Color {
    const RAINBOW: [u32; 7] = [0xe74c3c, 0xe67e22, 0xf1c40f, 0x2ecc71, 0x3498db, 0x5b4bd6, 0x9b59b6];
    if p.get("color").is_none() || flag(p, "rainbow", false) {
        rgb(RAINBOW[i % RAINBOW.len()])
    } else {
        col(p, &["color"], 0xcccccc)
    }
}

fn stack(b: &mut B, p: &Value) {
    let n = (num(p, &["count", "blocks", "height"], 5.0).round() as usize).clamp(1, 200);
    let s = num(p, &["size"], 1.0).clamp(0.05, 50.0);
    let gap = num(p, &["gap"], 0.0).max(0.0);
    let twist = num(p, &["twist"], 0.0);
    for i in 0..n {
        let z = i as f32 * (s + gap);
        b.add(&format!("Block {}", i + 1), Sh::Box, vec3(0.0, 0.0, z + s / 2.0), Vec3::splat(s), block_color(p, i)).tilt(vec3(0.0, 0.0, twist * i as f32)).rough(0.5);
    }
}

fn block_pyramid(b: &mut B, p: &Value) {
    let levels = (num(p, &["levels", "count", "height"], 4.0).round() as usize).clamp(1, 20);
    let s = num(p, &["size"], 1.0).clamp(0.05, 50.0);
    let mut k = 0;
    for l in 0..levels {
        let side = levels - l;
        let start = -(side as f32 - 1.0) * s / 2.0;
        for x in 0..side {
            for y in 0..side {
                k += 1;
                let c = vec3(start + x as f32 * s, start + y as f32 * s, l as f32 * s + s / 2.0);
                b.add(&format!("Level {} Block {k}", l + 1), Sh::Box, c, Vec3::splat(s * 0.98), block_color(p, l)).rough(0.5);
            }
        }
    }
}

fn brick_wall(b: &mut B, p: &Value) {
    let len = num(p, &["length", "width"], 6.0).clamp(0.5, 100.0);
    let h = num(p, &["height"], 2.0).clamp(0.2, 30.0);
    let bs = num(p, &["brick", "size"], 0.5).clamp(0.1, 5.0);
    let (bw, bh) = (bs, bs / 2.0);
    let rows = (h / bh).round().max(1.0) as usize;
    let c = col(p, &["color"], 0xa5482f);
    let mut k = 0;
    for r in 0..rows {
        let shift = if r % 2 == 1 { bw / 2.0 } else { 0.0 };
        let mut x = -len / 2.0 - shift;
        while x < len / 2.0 - 0.001 {
            let (a, e) = (x.max(-len / 2.0), (x + bw).min(len / 2.0));
            if e - a > 0.01 {
                k += 1;
                let tone = 0.88 + 0.12 * (((k * 7919) % 13) as f32 / 12.0);
                b.bx(&format!("Brick {k}"), vec3(a + 0.005, -bh / 2.0, r as f32 * bh + 0.005), vec3(e - 0.005, bh / 2.0, (r + 1) as f32 * bh - 0.005), Color::new(c.r * tone, c.g * tone, c.b * tone, 1.0)).rough(0.9);
            }
            x += bw;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_build_makes_parts() {
        for w in [
            "house", "room", "table", "chair", "sofa", "armchair", "bed", "nightstand", "wardrobe", "bookshelf", "desk", "office_chair", "tv", "counter", "fridge", "lamp", "ceiling_light", "rug", "plant", "toilet", "bathtub", "sink", "tree", "pine", "bush", "rock",
            "fence", "street_lamp", "bench", "car", "sports_car", "Lambo", "truck", "bus", "airplane", "helicopter", "boat", "rocket", "ufo", "train", "bike", "person", "robot", "dog", "cat", "horse", "bird", "fish", "skyscraper", "apartment", "road", "traffic_light", "mailbox", "campfire", "tent", "mountain", "volcano", "flower", "cactus", "lighthouse", "windmill", "playground", "fountain", "crate", "chest", "sword", "well", "tower", "castle", "bridge", "obby", "shop", "stack", "block_pyramid", "brick_wall", "Stack", "Pine Tree", "Street Lamp", "kitchen", "bedroom",
        ] {
            let parts = build(w, &serde_json::json!({}), Vec3::ZERO, 0.0).unwrap();
            assert!(!parts.is_empty(), "{w}");
            for p in &parts {
                assert!(p.pos.is_finite() && p.size.is_finite(), "{w}: {}", p.name);
            }
        }
        for t in ["living_room", "bedroom", "kitchen", "office", "bathroom", "dining"] {
            assert!(build("room", &serde_json::json!({"type": t}), Vec3::ZERO, 0.0).is_ok(), "{t}");
        }
        let two = build("house", &serde_json::json!({"floors": 2, "roof": "flat"}), Vec3::ZERO, 90.0).unwrap();
        assert!(two.iter().any(|p| p.name.contains("Stairs")));
        assert!(two.iter().any(|p| p.name.starts_with("Kitchen/")));
        assert!(build("time_machine", &serde_json::json!({}), Vec3::ZERO, 0.0).is_err());
    }
}

// ───────────────────────────── more vehicles ─────────────────────────────

/// A wheel with its axle along Y, centre at (x, y, r).
fn wheel(b: &mut B, n: &str, x: f32, y: f32, r: f32, w: f32) {
    b.add(&format!("Tire {n}"), Sh::Tube(0.62), vec3(x, y, r), vec3(2.0 * r, 2.0 * r, w), rgb(0x18181a)).tilt(vec3(90.0, 0.0, 0.0)).rough(0.95);
    b.add(&format!("Rim {n}"), Sh::Cyl(16), vec3(x, y, r), vec3(1.3 * r, 1.3 * r, w * 0.9), rgb(0xc8ccd0)).tilt(vec3(90.0, 0.0, 0.0)).metal(1.0).rough(0.3);
}

fn truck(b: &mut B, c: Color) {
    let glass = rgb(0x1e2a36);
    b.add("Chassis", Sh::Box, vec3(0.0, 0.0, 0.6), vec3(5.2, 1.9, 0.3), rgb(0x2a2a2a));
    b.add("Hood", Sh::Round(0.15), vec3(1.85, 0.0, 1.0), vec3(1.5, 1.9, 0.6), c).metal(0.5).rough(0.3);
    b.add("Cab", Sh::Round(0.15), vec3(0.4, 0.0, 1.35), vec3(1.5, 1.9, 1.3), c).metal(0.5).rough(0.3);
    b.add("Windshield", Sh::Box, vec3(1.17, 0.0, 1.62), vec3(0.04, 1.7, 0.62), glass).tilt(vec3(0.0, -20.0, 0.0)).metal(0.4).rough(0.05);
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        let n = i + 1;
        b.bx(&format!("Side Window {n}"), vec3(0.0, s * 0.96 - 0.02, 1.35), vec3(0.95, s * 0.96 + 0.02, 1.85), glass).metal(0.4).rough(0.05);
        b.bx(&format!("Bed Side {n}"), vec3(-2.6, s * 0.95 - 0.06, 0.75), vec3(-0.4, s * 0.95 + 0.06, 1.35), c).metal(0.5).rough(0.3);
        b.bx(&format!("Headlight {n}"), vec3(2.6, s * 0.7 - 0.18, 0.95), vec3(2.65, s * 0.7 + 0.18, 1.12), rgb(0xfff6d8)).emit(8.0);
        b.bx(&format!("Taillight {n}"), vec3(-2.67, s * 0.8 - 0.1, 1.0), vec3(-2.62, s * 0.8 + 0.1, 1.25), rgb(0xe02020)).emit(4.0);
        b.bx(&format!("Mirror {n}"), vec3(1.0, s * 1.05 - 0.06, 1.5), vec3(1.15, s * 1.05 + 0.06, 1.68), rgb(BLACK));
    }
    b.bx("Bed Floor", vec3(-2.6, -0.9, 0.75), vec3(-0.4, 0.9, 0.85), rgb(0x333333));
    b.bx("Tailgate", vec3(-2.66, -0.95, 0.75), vec3(-2.6, 0.95, 1.35), c).metal(0.5);
    b.bx("Grille", vec3(2.6, -0.55, 0.85), vec3(2.66, 0.55, 1.15), rgb(METAL)).metal(1.0).rough(0.3);
    b.bx("Bumper Front", vec3(2.55, -1.0, 0.55), vec3(2.75, 1.0, 0.75), rgb(METAL)).metal(1.0);
    b.bx("Bumper Back", vec3(-2.75, -1.0, 0.55), vec3(-2.6, 1.0, 0.72), rgb(METAL)).metal(1.0);
    for (i, (x, y)) in [(1.7, -0.95), (1.7, 0.95), (-1.6, -0.95), (-1.6, 0.95)].into_iter().enumerate() {
        wheel(b, &(i + 1).to_string(), x, y, 0.45, 0.35);
    }
}

fn bus(b: &mut B, c: Color) {
    let glass = rgb(0x1e2a36);
    b.add("Body", Sh::Round(0.2), vec3(0.0, 0.0, 1.85), vec3(10.0, 2.5, 2.9), c).rough(0.4);
    b.bx("Stripe", vec3(-5.02, -1.27, 1.2), vec3(5.02, 1.27, 1.35), rgb(BLACK));
    b.bx("Windshield", vec3(4.98, -1.1, 1.9), vec3(5.04, 1.1, 3.0), glass).metal(0.4).rough(0.05);
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        for k in 0..6 {
            let x = -4.2 + k as f32 * 1.5;
            b.bx(&format!("Window {}", i * 6 + k + 1), vec3(x - 0.6, s * 1.25 - 0.02, 2.0), vec3(x + 0.6, s * 1.25 + 0.02, 2.9), glass).metal(0.4).rough(0.05);
        }
        b.bx(&format!("Headlight {}", i + 1), vec3(5.0, s * 0.9 - 0.2, 0.75), vec3(5.06, s * 0.9 + 0.2, 0.95), rgb(0xfff6d8)).emit(8.0);
        b.bx(&format!("Taillight {}", i + 1), vec3(-5.06, s * 0.95 - 0.15, 0.8), vec3(-5.0, s * 0.95 + 0.15, 1.1), rgb(0xe02020)).emit(4.0);
    }
    b.bx("Door", vec3(3.6, -1.27, 0.45), vec3(4.6, -1.24, 2.9), glass).metal(0.4).rough(0.05);
    b.bx("Sign", vec3(5.0, -0.8, 3.05), vec3(5.06, 0.8, 3.25), rgb(0xffa020)).emit(3.0);
    for (i, (x, y)) in [(3.3, -1.1), (3.3, 1.1), (-3.0, -1.1), (-3.0, 1.1)].into_iter().enumerate() {
        wheel(b, &(i + 1).to_string(), x, y, 0.5, 0.35);
    }
}

fn airplane(b: &mut B, c: Color, stripe: Color) {
    // Nose at +X, 16 m long, 15 m wingspan.
    let z = 2.4;
    b.add("Fuselage", Sh::Cyl(24), vec3(0.0, 0.0, z), vec3(2.2, 2.2, 12.0), c).tilt(vec3(0.0, 90.0, 0.0)).rough(0.35);
    b.add("Nose", Sh::Sphere, vec3(6.0, 0.0, z), vec3(3.6, 2.2, 2.2), c).rough(0.35);
    b.add("Tail Cone", Sh::Cone, vec3(-7.6, 0.0, z + 0.25), vec3(2.2, 1.7, 3.2), c).tilt(vec3(0.0, -90.0, 0.0)).rough(0.35);
    b.add("Cockpit", Sh::Box, vec3(7.0, 0.0, z + 0.45), vec3(0.6, 1.2, 0.35), rgb(0x1e2a36)).tilt(vec3(0.0, 30.0, 0.0)).metal(0.4).rough(0.05);
    b.bx("Stripe", vec3(-6.0, -1.11, z - 0.2), vec3(6.0, 1.11, z + 0.05), stripe);
    for k in 0..14 {
        let x = -5.0 + k as f32 * 0.75;
        for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
            b.add(&format!("Window {}", i * 14 + k + 1), Sh::Box, vec3(x, s * 1.08, z + 0.4), vec3(0.3, 0.05, 0.35), rgb(0x1e2a36)).metal(0.4).rough(0.05);
        }
    }
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        let n = i + 1;
        b.add(&format!("Wing {n}"), Sh::Box, vec3(0.0, s * 4.3, z - 0.5), vec3(2.6, 6.8, 0.22), c).tilt(vec3(s * -4.0, 0.0, s * 14.0)).rough(0.35);
        b.add(&format!("Wing Tip {n}"), Sh::Box, vec3(-0.9, s * 7.6, z + 0.1), vec3(0.9, 0.1, 0.9), stripe).tilt(vec3(0.0, 0.0, s * 14.0));
        b.add(&format!("Engine {n}"), Sh::Cyl(20), vec3(0.9, s * 3.2, z - 1.25), vec3(1.1, 1.1, 2.2), rgb(0xa8acb2)).tilt(vec3(0.0, 90.0, 0.0)).metal(0.8).rough(0.3);
        b.add(&format!("Engine Intake {n}"), Sh::Cyl(20), vec3(2.02, s * 3.2, z - 1.25), vec3(0.9, 0.9, 0.05), rgb(0x222222)).tilt(vec3(0.0, 90.0, 0.0));
        b.add(&format!("Stabilizer {n}"), Sh::Box, vec3(-7.3, s * 1.8, z + 0.4), vec3(1.4, 3.0, 0.15), c).tilt(vec3(0.0, 0.0, s * 12.0));
        b.add(&format!("Gear {n}"), Sh::Cyl(16), vec3(-0.6, s * 1.4, 0.4), vec3(0.8, 0.8, 0.35), rgb(0x18181a)).tilt(vec3(90.0, 0.0, 0.0));
        b.bx(&format!("Gear Leg {n}"), vec3(-0.66, s * 1.4 - 0.06, 0.4), vec3(-0.54, s * 1.4 + 0.06, z - 0.6), rgb(METAL)).metal(1.0);
    }
    b.add("Tail Fin", Sh::Box, vec3(-7.2, 0.0, z + 1.9), vec3(2.0, 0.16, 2.8), stripe).tilt(vec3(0.0, -25.0, 0.0));
    b.add("Nose Gear", Sh::Cyl(16), vec3(5.4, 0.0, 0.35), vec3(0.7, 0.7, 0.3), rgb(0x18181a)).tilt(vec3(90.0, 0.0, 0.0));
    b.bx("Nose Gear Leg", vec3(5.34, -0.05, 0.35), vec3(5.46, 0.05, z - 0.9), rgb(METAL)).metal(1.0);
}

fn helicopter(b: &mut B, c: Color) {
    b.add("Cabin", Sh::Sphere, vec3(0.6, 0.0, 1.6), vec3(3.4, 2.0, 2.0), c).rough(0.3).metal(0.3);
    b.add("Canopy", Sh::Sphere, vec3(1.5, 0.0, 1.85), vec3(1.8, 1.7, 1.4), rgb(0x1e2a36)).metal(0.5).rough(0.05);
    b.add("Tail Boom", Sh::Cyl(16), vec3(-2.6, 0.0, 1.9), vec3(0.45, 0.45, 4.2), c).tilt(vec3(0.0, 90.0, 0.0));
    b.add("Tail Fin", Sh::Box, vec3(-4.6, 0.0, 2.4), vec3(0.7, 0.08, 1.2), c).tilt(vec3(0.0, -20.0, 0.0));
    b.add("Tail Rotor", Sh::Box, vec3(-4.7, 0.12, 2.5), vec3(0.12, 0.04, 1.3), rgb(BLACK));
    b.cyl("Mast", vec3(0.5, 0.0, 2.5), 0.12, 0.45, rgb(METAL)).metal(1.0);
    for k in 0..4 {
        b.add(&format!("Blade {}", k + 1), Sh::Box, vec3(0.5, 0.0, 2.97) + rotz(vec3(2.6, 0.0, 0.0), k as f32 * 90.0), vec3(5.0, 0.28, 0.05), rgb(0x2a2a2a)).tilt(vec3(0.0, 0.0, k as f32 * 90.0));
    }
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        b.add(&format!("Skid {}", i + 1), Sh::Cyl(12), vec3(0.6, s * 0.9, 0.1), vec3(0.14, 0.14, 3.4), rgb(METAL)).tilt(vec3(0.0, 90.0, 0.0)).metal(1.0);
        for (k, x) in [-0.2f32, 1.4].into_iter().enumerate() {
            b.bx(&format!("Strut {}", i * 2 + k + 1), vec3(x - 0.05, s * 0.85 - 0.05, 0.1), vec3(x + 0.05, s * 0.85 + 0.05, 0.9), rgb(METAL)).metal(1.0);
        }
    }
}

fn boat(b: &mut B, c: Color, stripe: Color) {
    let sec = |x, hw, zb, zm, zt, tw| Sec { x, hw, zb, zm, zt, tw };
    let hullm = hull(&[
        sec(3.6, 0.05, 0.9, 1.0, 1.1, 0.05),
        sec(2.6, 0.9, 0.25, 0.8, 1.05, 0.85),
        sec(1.0, 1.25, 0.05, 0.7, 1.0, 1.2),
        sec(-1.5, 1.3, 0.0, 0.65, 1.0, 1.25),
        sec(-3.0, 1.25, 0.05, 0.65, 1.0, 1.2),
    ]);
    b.add("Hull", Sh::Mesh(hullm), Vec3::ZERO, Vec3::ONE, c).rough(0.3);
    b.bx("Deck", vec3(-3.0, -1.15, 0.95), vec3(2.4, 1.15, 1.02), rgb(0xc9a26b)).rough(0.6);
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        b.bx(&format!("Stripe {}", i + 1), vec3(-3.0, s * 1.27 - 0.02, 0.55), vec3(1.5, s * 1.27 + 0.02, 0.7), stripe);
    }
    b.add("Windshield", Sh::Box, vec3(0.9, 0.0, 1.35), vec3(0.05, 2.0, 0.6), rgb(0x9fd3f0)).tilt(vec3(0.0, -35.0, 0.0)).metal(0.4).rough(0.05);
    b.bx("Console", vec3(0.0, -0.5, 1.0), vec3(0.6, 0.5, 1.5), rgb(WHITE));
    b.add("Steering Wheel", Sh::Tube(0.8), vec3(0.1, 0.0, 1.62), vec3(0.4, 0.4, 0.05), rgb(BLACK)).tilt(vec3(0.0, -60.0, 0.0));
    for (i, y) in [-0.55f32, 0.55].into_iter().enumerate() {
        b.add(&format!("Seat {}", i + 1), Sh::Round(0.3), vec3(-0.8, y, 1.25), vec3(0.7, 0.7, 0.45), rgb(0xe8e2d6)).rough(0.8);
    }
    b.add("Motor", Sh::Round(0.3), vec3(-3.25, 0.0, 1.0), vec3(0.6, 0.6, 1.1), rgb(0x222222)).metal(0.3);
    b.bx("Motor Leg", vec3(-3.35, -0.08, 0.0), vec3(-3.15, 0.08, 0.5), rgb(0x333333));
}

fn rocket(b: &mut B, c: Color, accent: Color) {
    b.cyl("Body", vec3(0.0, 0.0, 1.2), 1.0, 7.0, c).rough(0.3).metal(0.3);
    b.add("Nose", Sh::Cone, vec3(0.0, 0.0, 9.6), vec3(2.0, 2.0, 2.8), accent).rough(0.3);
    b.cyl("Band", vec3(0.0, 0.0, 7.6), 1.02, 0.3, accent);
    b.add("Window", Sh::Cyl(24), vec3(0.0, -0.98, 6.2), vec3(0.8, 0.8, 0.1), rgb(0x6fc3ff)).tilt(vec3(90.0, 0.0, 0.0)).emit(1.0).metal(0.5);
    b.add("Window Ring", Sh::Tube(0.8), vec3(0.0, -1.0, 6.2), vec3(0.95, 0.95, 0.1), rgb(METAL)).tilt(vec3(90.0, 0.0, 0.0)).metal(1.0);
    b.add("Engine", Sh::Cone, vec3(0.0, 0.0, 0.85), vec3(1.6, 1.6, 0.9), rgb(0x444444)).metal(0.8);
    b.add("Flame", Sh::Cone, vec3(0.0, 0.0, -0.4), vec3(1.2, 1.2, 1.8), rgb(0xffa020)).tilt(vec3(180.0, 0.0, 0.0)).emit(8.0);
    for k in 0..4 {
        let a = k as f32 * 90.0 + 45.0;
        b.add(&format!("Fin {}", k + 1), Sh::Wedge, rotz(vec3(1.35, 0.0, 1.9), a), vec3(1.0, 0.12, 1.6), accent).tilt(vec3(0.0, 0.0, a + 180.0));
        b.add(&format!("Leg {}", k + 1), Sh::Box, rotz(vec3(1.25, 0.0, 0.6), a), vec3(0.15, 0.15, 1.3), rgb(METAL)).tilt(vec3(0.0, 0.0, a)).metal(1.0);
    }
}

fn ufo(b: &mut B, c: Color) {
    b.add("Saucer", Sh::Sphere, vec3(0.0, 0.0, 2.0), vec3(7.0, 7.0, 1.2), c).metal(0.9).rough(0.2);
    b.add("Dome", Sh::Sphere, vec3(0.0, 0.0, 2.55), vec3(2.6, 2.6, 2.2), rgb(0x7fe0ff)).metal(0.4).rough(0.05).emit(0.6);
    b.add("Rim", Sh::Tube(0.9), vec3(0.0, 0.0, 2.0), vec3(7.1, 7.1, 0.15), rgb(0x555a60)).metal(1.0);
    for k in 0..10 {
        let a = k as f32 * 36.0;
        b.add(&format!("Light {}", k + 1), Sh::Sphere, rotz(vec3(3.2, 0.0, 1.85), a), vec3(0.3, 0.3, 0.3), rgb(if k % 2 == 0 { 0x3affb0 } else { 0xffe14a })).emit(8.0);
    }
    b.add("Beam", Sh::Cone, vec3(0.0, 0.0, 0.7), vec3(3.0, 3.0, 2.4), rgb(0xb6ffcf)).emit(2.0);
}

fn train(b: &mut B, cars: usize, c: Color) {
    let cars = cars.clamp(0, 8);
    // Locomotive at the front (+X); carriages behind.
    for (i, y) in [-0.72f32, 0.72].into_iter().enumerate() {
        let len = 7.0 + cars as f32 * 7.2 + 2.0;
        b.bx(&format!("Rail {}", i + 1), vec3(-len + 6.0, y - 0.05, 0.12), vec3(6.0, y + 0.05, 0.25), rgb(METAL)).metal(1.0);
    }
    let sleepers = (7.0 + cars as f32 * 7.2) as usize + 2;
    for k in 0..sleepers {
        let x = 5.5 - k as f32;
        b.bx(&format!("Sleeper {}", k + 1), vec3(x - 0.15, -1.1, 0.0), vec3(x + 0.15, 1.1, 0.12), rgb(DARKWOOD));
    }
    b.add("Boiler", Sh::Cyl(24), vec3(1.6, 0.0, 1.7), vec3(1.7, 1.7, 3.6), rgb(0x222222)).tilt(vec3(0.0, 90.0, 0.0)).metal(0.6).rough(0.3);
    b.add("Boiler Front", Sh::Cyl(24), vec3(3.42, 0.0, 1.7), vec3(1.5, 1.5, 0.05), c).tilt(vec3(0.0, 90.0, 0.0));
    b.cyl("Chimney", vec3(2.7, 0.0, 2.4), 0.25, 1.0, rgb(0x222222));
    b.add("Lamp", Sh::Cyl(16), vec3(3.5, 0.0, 2.25), vec3(0.35, 0.35, 0.12), rgb(0xfff6d8)).tilt(vec3(0.0, 90.0, 0.0)).emit(8.0);
    b.bx("Cab", vec3(-1.6, -0.95, 0.8), vec3(-0.2, 0.95, 3.0), c).rough(0.4);
    b.bx("Cab Roof", vec3(-1.8, -1.05, 3.0), vec3(0.0, 1.05, 3.15), rgb(0x222222));
    b.bx("Frame", vec3(-1.8, -0.9, 0.5), vec3(3.6, 0.9, 0.85), rgb(0x8b1e1e));
    b.bx("Cowcatcher", vec3(3.6, -0.8, 0.25), vec3(4.0, 0.8, 0.6), rgb(0x8b1e1e));
    for (k, x) in [2.6f32, 1.2, -0.9].into_iter().enumerate() {
        for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
            b.add(&format!("Wheel {}", k * 2 + i + 1), Sh::Cyl(20), vec3(x, s * 0.75, 0.6), vec3(1.0, 1.0, 0.12), rgb(0x8b1e1e)).tilt(vec3(90.0, 0.0, 0.0)).metal(0.6);
        }
    }
    for n in 0..cars {
        let x0 = -2.0 - n as f32 * 7.2;
        b.sub(&format!("Carriage {}", n + 1), vec3(x0 - 3.2, 0.0, 0.0), 0.0, |b| {
            b.bx("Body", vec3(-3.2, -1.0, 0.8), vec3(3.2, 1.0, 2.8), c).rough(0.4);
            b.bx("Roof", vec3(-3.3, -1.1, 2.8), vec3(3.3, 1.1, 3.0), rgb(0x333333));
            for k in 0..4 {
                let x = -2.4 + k as f32 * 1.6;
                for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
                    b.bx(&format!("Window {}", i * 4 + k + 1), vec3(x - 0.5, s * 1.0 - 0.02, 1.7), vec3(x + 0.5, s * 1.0 + 0.02, 2.4), rgb(0xffe8a8)).emit(1.5);
                }
            }
            for (k, x) in [-2.2f32, 2.2].into_iter().enumerate() {
                for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
                    b.add(&format!("Wheel {}", k * 2 + i + 1), Sh::Cyl(16), vec3(x, s * 0.75, 0.5), vec3(0.8, 0.8, 0.12), rgb(0x333333)).tilt(vec3(90.0, 0.0, 0.0)).metal(0.6);
                }
            }
        });
    }
}

fn bike(b: &mut B, c: Color) {
    for (i, x) in [0.75f32, -0.75].into_iter().enumerate() {
        b.add(&format!("Tire {}", i + 1), Sh::Tube(0.7), vec3(x, 0.0, 0.33), vec3(0.66, 0.66, 0.14), rgb(0x18181a)).tilt(vec3(90.0, 0.0, 0.0));
        b.add(&format!("Disc {}", i + 1), Sh::Cyl(16), vec3(x, 0.0, 0.33), vec3(0.4, 0.4, 0.06), rgb(METAL)).tilt(vec3(90.0, 0.0, 0.0)).metal(1.0);
    }
    b.add("Tank", Sh::Round(0.4), vec3(0.15, 0.0, 0.85), vec3(0.6, 0.35, 0.3), c).metal(0.5).rough(0.25);
    b.add("Engine", Sh::Round(0.2), vec3(0.0, 0.0, 0.45), vec3(0.5, 0.3, 0.35), rgb(0x555a60)).metal(0.8);
    b.add("Seat", Sh::Round(0.4), vec3(-0.35, 0.0, 0.85), vec3(0.6, 0.3, 0.12), rgb(BLACK)).rough(0.8);
    b.add("Fork", Sh::Box, vec3(0.62, 0.0, 0.7), vec3(0.06, 0.18, 0.8), rgb(METAL)).tilt(vec3(0.0, 20.0, 0.0)).metal(1.0);
    b.add("Swingarm", Sh::Box, vec3(-0.4, 0.0, 0.4), vec3(0.75, 0.16, 0.06), rgb(METAL)).tilt(vec3(0.0, -10.0, 0.0)).metal(1.0);
    b.add("Handlebar", Sh::Cyl(10), vec3(0.5, 0.0, 1.1), vec3(0.05, 0.05, 0.75), rgb(BLACK)).tilt(vec3(90.0, 0.0, 0.0));
    b.add("Headlight", Sh::Cyl(16), vec3(0.72, 0.0, 0.95), vec3(0.18, 0.18, 0.08), rgb(0xfff6d8)).tilt(vec3(0.0, 90.0, 0.0)).emit(8.0);
    b.add("Exhaust", Sh::Cyl(12), vec3(-0.45, 0.2, 0.35), vec3(0.09, 0.09, 0.7), rgb(0x9a9ea3)).tilt(vec3(0.0, 80.0, 0.0)).metal(1.0);
}

// ───────────────────────────── characters & animals ─────────────────────────────

fn person(b: &mut B, p: &Value) {
    // Faces -Y, 1.8 m tall.
    let skin = col(p, &["skin_color"], 0xe0ac84);
    let shirt = col(p, &["shirt_color", "color"], 0x3a78c8);
    let pants = col(p, &["pants_color"], 0x2c3550);
    let hair = col(p, &["hair_color"], 0x3a2618);
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        let n = i + 1;
        b.add(&format!("Leg {n}"), Sh::Round(0.4), vec3(s * 0.11, 0.0, 0.47), vec3(0.17, 0.2, 0.82), pants).rough(0.8);
        b.add(&format!("Shoe {n}"), Sh::Round(0.4), vec3(s * 0.11, -0.04, 0.05), vec3(0.17, 0.3, 0.1), rgb(0x222222));
        b.add(&format!("Arm {n}"), Sh::Round(0.4), vec3(s * 0.31, 0.0, 1.18), vec3(0.13, 0.15, 0.62), shirt).rough(0.8);
        b.add(&format!("Hand {n}"), Sh::Sphere, vec3(s * 0.31, 0.0, 0.82), vec3(0.11, 0.11, 0.13), skin);
        b.add(&format!("Eye {n}"), Sh::Sphere, vec3(s * 0.07, -0.13, 1.66), vec3(0.04, 0.02, 0.05), rgb(0x1a1a1a));
    }
    b.add("Torso", Sh::Round(0.35), vec3(0.0, 0.0, 1.17), vec3(0.48, 0.26, 0.66), shirt).rough(0.8);
    b.cyl("Neck", vec3(0.0, 0.0, 1.48), 0.06, 0.1, skin);
    b.add("Head", Sh::Sphere, vec3(0.0, 0.0, 1.66), vec3(0.26, 0.28, 0.3), skin).rough(0.6);
    b.add("Hair", Sh::Sphere, vec3(0.0, 0.03, 1.73), vec3(0.28, 0.29, 0.22), hair).rough(0.9);
    b.add("Mouth", Sh::Box, vec3(0.0, -0.14, 1.58), vec3(0.07, 0.01, 0.015), rgb(0x9a4a3a));
}

fn robot(b: &mut B, c: Color) {
    let dark = rgb(0x33373d);
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        let n = i + 1;
        b.bx(&format!("Leg {n}"), vec3(s * 0.2 - 0.1, -0.1, 0.1), vec3(s * 0.2 + 0.1, 0.1, 0.85), dark).metal(0.8);
        b.bx(&format!("Foot {n}"), vec3(s * 0.2 - 0.14, -0.22, 0.0), vec3(s * 0.2 + 0.14, 0.14, 0.12), c).metal(0.8);
        b.bx(&format!("Arm {n}"), vec3(s * 0.48 - 0.08, -0.08, 0.75), vec3(s * 0.48 + 0.08, 0.08, 1.45), dark).metal(0.8);
        b.add(&format!("Shoulder {n}"), Sh::Sphere, vec3(s * 0.48, 0.0, 1.47), vec3(0.24, 0.24, 0.24), c).metal(0.8);
        b.add(&format!("Claw {n}"), Sh::Tube(0.5), vec3(s * 0.48, 0.0, 0.7), vec3(0.2, 0.2, 0.12), c).metal(0.8);
        b.add(&format!("Eye {n}"), Sh::Sphere, vec3(s * 0.11, -0.2, 1.9), vec3(0.11, 0.05, 0.11), rgb(0x3ad7ff)).emit(6.0);
    }
    b.add("Body", Sh::Round(0.15), vec3(0.0, 0.0, 1.2), vec3(0.75, 0.45, 0.75), c).metal(0.8).rough(0.3);
    b.bx("Chest Panel", vec3(-0.2, -0.24, 1.1), vec3(0.2, -0.22, 1.35), dark);
    b.add("Chest Light", Sh::Cyl(16), vec3(0.0, -0.245, 1.22), vec3(0.12, 0.12, 0.02), rgb(0xff4040)).tilt(vec3(90.0, 0.0, 0.0)).emit(6.0);
    b.cyl("Neck", vec3(0.0, 0.0, 1.57), 0.08, 0.1, dark);
    b.add("Head", Sh::Round(0.25), vec3(0.0, 0.0, 1.88), vec3(0.5, 0.4, 0.4), c).metal(0.8).rough(0.3);
    b.cyl("Antenna", vec3(0.0, 0.0, 2.08), 0.02, 0.3, dark);
    b.add("Antenna Tip", Sh::Sphere, vec3(0.0, 0.0, 2.4), vec3(0.08, 0.08, 0.08), rgb(0xff4040)).emit(6.0);
}

/// Dog, cat or horse: a four-legged animal facing -Y; `s` is the shoulder height scale.
fn quadruped(b: &mut B, s: f32, c: Color, kind: &str) {
    let leg_h = 0.32 * s;
    let (bl, bw, bh) = (0.3 * s, 0.75 * s, 0.28 * s);
    let body_z = leg_h + bh / 2.0;
    b.add("Body", Sh::Round(0.6), vec3(0.0, 0.0, body_z), vec3(bl, bw, bh), c).rough(0.8);
    for (i, (x, y)) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].into_iter().enumerate() {
        b.add(&format!("Leg {}", i + 1), Sh::Round(0.5), vec3(x * bl * 0.3, y * bw * 0.36, leg_h / 2.0 + 0.01), vec3(0.08 * s, 0.08 * s, leg_h + 0.04 * s), c).rough(0.8);
    }
    let neck_y = -bw / 2.0;
    let head_z = body_z + bh * if kind == "horse" { 1.6 } else { 0.9 };
    if kind == "horse" {
        b.add("Neck", Sh::Round(0.5), vec3(0.0, neck_y - 0.05 * s, body_z + bh * 0.85), vec3(0.11 * s, 0.13 * s, 0.38 * s), c).tilt(vec3(-30.0, 0.0, 0.0));
        b.add("Mane", Sh::Box, vec3(0.0, neck_y + 0.0 * s, body_z + bh * 1.0), vec3(0.03 * s, 0.1 * s, 0.34 * s), rgb(0x2a1a10)).tilt(vec3(-30.0, 0.0, 0.0));
    }
    let head = if kind == "cat" { vec3(0.22, 0.2, 0.18) } else if kind == "horse" { vec3(0.13, 0.22, 0.13) } else { vec3(0.2, 0.22, 0.2) } * s;
    let hy = neck_y - head.y * 0.45;
    b.add("Head", Sh::Round(0.6), vec3(0.0, hy, head_z), head, c).rough(0.8);
    b.add("Snout", Sh::Round(0.6), vec3(0.0, hy - head.y * 0.55, head_z - head.z * 0.2), vec3(head.x * 0.6, head.y * 0.5, head.z * 0.5), c).rough(0.8);
    b.add("Nose", Sh::Sphere, vec3(0.0, hy - head.y * 0.8, head_z - head.z * 0.1), vec3(0.035, 0.03, 0.03) * s, rgb(0x1a1a1a));
    for (i, x) in [-1.0f32, 1.0].into_iter().enumerate() {
        b.add(&format!("Eye {}", i + 1), Sh::Sphere, vec3(x * head.x * 0.28, hy - head.y * 0.45, head_z + head.z * 0.15), vec3(0.03, 0.02, 0.03) * s, rgb(0x1a1a1a));
        let ear = if kind == "cat" { Sh::Pyramid(3) } else { Sh::Round(0.5) };
        b.add(&format!("Ear {}", i + 1), ear, vec3(x * head.x * 0.32, hy + head.y * 0.1, head_z + head.z * 0.6), vec3(0.06, 0.03, 0.08) * s, c);
    }
    let tail = if kind == "horse" { rgb(0x2a1a10) } else { c };
    b.add("Tail", Sh::Round(0.5), vec3(0.0, bw / 2.0 + 0.08 * s, body_z + bh * 0.2), vec3(0.04 * s, 0.04 * s, if kind == "horse" { 0.4 } else { 0.28 } * s), tail).tilt(vec3(if kind == "horse" { 20.0 } else { -40.0 }, 0.0, 0.0));
}

fn bird(b: &mut B, c: Color) {
    b.add("Body", Sh::Sphere, vec3(0.0, 0.0, 0.2), vec3(0.22, 0.3, 0.22), c).rough(0.8);
    b.add("Head", Sh::Sphere, vec3(0.0, -0.15, 0.36), vec3(0.15, 0.15, 0.15), c).rough(0.8);
    b.add("Beak", Sh::Cone, vec3(0.0, -0.25, 0.35), vec3(0.05, 0.05, 0.08), rgb(0xff8a1a)).tilt(vec3(90.0, 0.0, 0.0));
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        b.add(&format!("Wing {}", i + 1), Sh::Sphere, vec3(s * 0.11, 0.02, 0.22), vec3(0.05, 0.22, 0.12), c).tilt(vec3(0.0, s * 15.0, 0.0));
        b.add(&format!("Eye {}", i + 1), Sh::Sphere, vec3(s * 0.05, -0.2, 0.39), vec3(0.025, 0.02, 0.025), rgb(0x111111));
        b.bx(&format!("Leg {}", i + 1), vec3(s * 0.05 - 0.01, -0.01, 0.0), vec3(s * 0.05 + 0.01, 0.01, 0.1), rgb(0xff8a1a));
    }
    b.add("Tail", Sh::Wedge, vec3(0.0, 0.18, 0.24), vec3(0.12, 0.14, 0.06), c);
}

fn fish(b: &mut B, c: Color) {
    b.add("Body", Sh::Sphere, vec3(0.0, 0.0, 0.5), vec3(0.18, 0.6, 0.32), c).rough(0.3).metal(0.2);
    b.add("Tail", Sh::Pyramid(3), vec3(0.0, 0.38, 0.5), vec3(0.04, 0.22, 0.3), c).tilt(vec3(-90.0, 0.0, 0.0));
    b.add("Fin", Sh::Wedge, vec3(0.0, 0.05, 0.7), vec3(0.03, 0.18, 0.12), c);
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        b.add(&format!("Eye {}", i + 1), Sh::Sphere, vec3(s * 0.07, -0.2, 0.55), vec3(0.04, 0.04, 0.04), rgb(0x111111));
    }
}

// ───────────────────────────── city & nature ─────────────────────────────

fn skyscraper(b: &mut B, floors: usize, c: Color, w: f32) {
    let fh = 3.2;
    let h = floors as f32 * fh;
    let d = w * 0.8;
    let glass = rgb(0x5d8fb8);
    b.bx("Lobby", vec3(-w / 2.0, -d / 2.0, 0.0), vec3(w / 2.0, d / 2.0, 0.3), rgb(0x9a9a96));
    b.bx("Core", vec3(-w / 2.0 + 0.2, -d / 2.0 + 0.2, 0.3), vec3(w / 2.0 - 0.2, d / 2.0 - 0.2, h), glass).metal(0.6).rough(0.1);
    for f in 1..=floors {
        let z = f as f32 * fh;
        b.bx(&format!("Floor Band {f}"), vec3(-w / 2.0, -d / 2.0, z - 0.35), vec3(w / 2.0, d / 2.0, z), c).rough(0.6);
    }
    let cols = (w / 3.0).round().max(2.0) as usize;
    for k in 0..=cols {
        let x = -w / 2.0 + k as f32 * w / cols as f32;
        for (i, y) in [-d / 2.0, d / 2.0].into_iter().enumerate() {
            b.bx(&format!("Column {}", k * 2 + i + 1), vec3(x - 0.2, y - 0.2, 0.3), vec3(x + 0.2, y + 0.2, h), c);
        }
    }
    b.bx("Entrance", vec3(-1.5, -d / 2.0 - 0.05, 0.3), vec3(1.5, -d / 2.0 + 0.1, 3.0), rgb(0x2a3440)).metal(0.5).rough(0.1);
    b.bx("Canopy", vec3(-2.0, -d / 2.0 - 1.2, 3.0), vec3(2.0, -d / 2.0, 3.2), c);
    b.bx("Roof", vec3(-w / 2.0, -d / 2.0, h), vec3(w / 2.0, d / 2.0, h + 0.4), c);
    b.bx("Roof Unit", vec3(-w / 4.0, -d / 4.0, h + 0.4), vec3(w / 4.0, d / 4.0, h + 2.4), rgb(0x9a9a96));
    b.cyl("Antenna", vec3(0.0, 0.0, h + 2.4), 0.12, 6.0, rgb(METAL)).metal(1.0);
    b.add("Beacon", Sh::Sphere, vec3(0.0, 0.0, h + 8.5), vec3(0.35, 0.35, 0.35), rgb(0xff2020)).emit(8.0);
}

fn road(b: &mut B, len: f32) {
    b.bx("Asphalt", vec3(-len / 2.0, -3.5, 0.0), vec3(len / 2.0, 3.5, 0.05), rgb(0x34363a)).rough(0.95);
    for (i, y) in [-4.5f32, 4.5].into_iter().enumerate() {
        b.bx(&format!("Sidewalk {}", i + 1), vec3(-len / 2.0, y - 1.0, 0.0), vec3(len / 2.0, y + 1.0, 0.15), rgb(0xb9b6ae)).rough(0.9);
        b.bx(&format!("Edge Line {}", i + 1), vec3(-len / 2.0, y * 0.72 - 0.06, 0.05), vec3(len / 2.0, y * 0.72 + 0.06, 0.06), rgb(WHITE));
    }
    let n = (len / 4.0).floor() as usize;
    for k in 0..n {
        let x = -len / 2.0 + 1.0 + k as f32 * 4.0;
        b.bx(&format!("Dash {}", k + 1), vec3(x, -0.08, 0.05), vec3(x + 2.0, 0.08, 0.06), rgb(0xf2c200));
    }
}

fn traffic_light(b: &mut B) {
    b.cyl("Pole", Vec3::ZERO, 0.08, 3.0, rgb(0x2a2a2a)).metal(0.6);
    b.bx("Housing", vec3(-0.2, -0.18, 3.0), vec3(0.2, 0.18, 4.1), rgb(0x1c1c1e));
    for (i, (z, c, e)) in [(3.9f32, 0xff2a2a, 6.0f32), (3.55, 0xffb020, 0.3), (3.2, 0x2aff5a, 0.3)].into_iter().enumerate() {
        b.add(&format!("Lamp {}", i + 1), Sh::Cyl(16), vec3(0.0, -0.19, z), vec3(0.24, 0.24, 0.04), rgb(c)).tilt(vec3(90.0, 0.0, 0.0)).emit(e);
    }
}

fn mailbox(b: &mut B) {
    b.cyl("Post", Vec3::ZERO, 0.05, 1.0, rgb(WOOD));
    b.bx("Box", vec3(-0.15, -0.25, 1.0), vec3(0.15, 0.25, 1.2), rgb(0x2a5fbf)).metal(0.5);
    b.add("Lid", Sh::Cyl(16), vec3(0.0, 0.0, 1.2), vec3(0.3, 0.3, 0.5), rgb(0x2a5fbf)).tilt(vec3(90.0, 0.0, 0.0)).metal(0.5);
    b.bx("Flag", vec3(0.15, 0.05, 1.15), vec3(0.17, 0.1, 1.4), rgb(0xe02020));
}

fn campfire(b: &mut B) {
    for k in 0..8 {
        let a = k as f32 * 45.0;
        b.add(&format!("Stone {}", k + 1), Sh::Ico, rotz(vec3(0.7, 0.0, 0.1), a), vec3(0.3, 0.25, 0.22), rgb(STONE)).rough(0.95);
    }
    for k in 0..4 {
        b.add(&format!("Log {}", k + 1), Sh::Cyl(10), vec3(0.0, 0.0, 0.25), vec3(0.14, 0.14, 1.0), rgb(DARKWOOD)).tilt(vec3(35.0, 0.0, k as f32 * 45.0));
    }
    b.add("Flame", Sh::Cone, vec3(0.0, 0.0, 0.5), vec3(0.5, 0.5, 0.8), rgb(0xff8a1a)).emit(8.0);
    b.add("Flame Core", Sh::Cone, vec3(0.0, 0.0, 0.42), vec3(0.3, 0.3, 0.55), rgb(0xffe14a)).emit(10.0);
    b.light("Fire Light", vec3(0.0, 0.0, 1.0), 300.0);
}

fn tent(b: &mut B, c: Color) {
    b.add("Tent", Sh::Mesh(prism_x(-1.2, 1.2, -1.0, 1.0, 0.0, 1.4)), Vec3::ZERO, Vec3::ONE, c).rough(0.8);
    b.add("Door", Sh::Mesh(prism_x(-1.22, -1.2, -0.4, 0.4, 0.0, 0.9)), Vec3::ZERO, Vec3::ONE, rgb(0x1c2a20));
    b.bx("Ground Sheet", vec3(-1.4, -1.2, 0.0), vec3(1.4, 1.2, 0.02), rgb(0x5a4a38));
}

fn mountain(b: &mut B, h: f32, volcano: bool) {
    let rock = rgb(if volcano { 0x4a3a34 } else { 0x7a776f });
    b.add("Base", Sh::Cone, vec3(0.0, 0.0, h * 0.3), vec3(h * 1.8, h * 1.6, h * 0.6), rgb(if volcano { 0x3a302c } else { 0x5f7a45 })).rough(0.95);
    if volcano {
        // A cone with its top cut off, and a lava lake in the crater.
        let mut m = mesh::cylinder(32, 0.18);
        for v in &mut m.verts {
            *v = vec3(v.x * h * 0.6, v.y * h * 0.55, (v.z + 1.0) * h * 0.45);
        }
        b.add("Peak", Sh::Mesh(m), Vec3::ZERO, Vec3::ONE, rock).rough(0.95);
        b.cyl("Lava", vec3(0.0, 0.0, h * 0.9), h * 0.1, h * 0.012, rgb(0xff4a10)).emit(6.0);
        b.light("Lava Glow", vec3(0.0, 0.0, h * 0.97), h * 20.0);
    } else {
        b.add("Peak", Sh::Cone, vec3(0.0, 0.0, h * 0.5), vec3(h * 1.2, h * 1.1, h), rock).rough(0.95);
        b.add("Snow Cap", Sh::Cone, vec3(0.0, 0.0, h * 0.86), vec3(h * 0.34, h * 0.31, h * 0.28), rgb(0xf4f6f8)).rough(0.7);
    }
    b.add("Side Peak", Sh::Cone, vec3(h * 0.45, h * 0.2, h * 0.33), vec3(h * 0.8, h * 0.8, h * 0.66), rock).rough(0.95);
}

fn flower(b: &mut B, c: Color) {
    b.cyl("Stem", Vec3::ZERO, 0.012, 0.4, rgb(0x3f8f3a));
    b.add("Leaf", Sh::Sphere, vec3(0.05, 0.0, 0.15), vec3(0.1, 0.03, 0.04), rgb(0x3f8f3a)).tilt(vec3(0.0, -30.0, 0.0));
    for k in 0..6 {
        b.add(&format!("Petal {}", k + 1), Sh::Sphere, rotz(vec3(0.045, 0.0, 0.41), k as f32 * 60.0), vec3(0.07, 0.04, 0.015), c).tilt(vec3(0.0, 0.0, k as f32 * 60.0));
    }
    b.add("Center", Sh::Sphere, vec3(0.0, 0.0, 0.415), vec3(0.04, 0.04, 0.03), rgb(0xf2c200));
}

fn cactus(b: &mut B) {
    let g = rgb(0x3f8a4a);
    b.add("Trunk", Sh::Round(0.9), vec3(0.0, 0.0, 1.0), vec3(0.4, 0.4, 2.0), g).rough(0.8);
    b.add("Arm 1", Sh::Round(0.9), vec3(0.4, 0.0, 1.25), vec3(0.24, 0.24, 0.7), g).rough(0.8);
    b.add("Arm 1 Join", Sh::Round(0.9), vec3(0.26, 0.0, 0.95), vec3(0.4, 0.22, 0.22), g);
    b.add("Arm 2", Sh::Round(0.9), vec3(-0.38, 0.0, 1.55), vec3(0.22, 0.22, 0.6), g).rough(0.8);
    b.add("Arm 2 Join", Sh::Round(0.9), vec3(-0.25, 0.0, 1.3), vec3(0.36, 0.2, 0.2), g);
    b.add("Flower", Sh::Sphere, vec3(0.0, 0.0, 2.02), vec3(0.14, 0.14, 0.08), rgb(0xe8457a)).emit(0.3);
}

fn lighthouse(b: &mut B) {
    for k in 0..5 {
        let z = k as f32 * 2.4;
        let r = 1.8 - k as f32 * 0.15;
        b.cyl(&format!("Section {}", k + 1), vec3(0.0, 0.0, z), r, 2.4, rgb(if k % 2 == 0 { WHITE } else { 0xd23a2a })).rough(0.6);
    }
    b.cyl("Gallery", vec3(0.0, 0.0, 12.0), 1.5, 0.2, rgb(0x222222));
    b.cyl("Lantern", vec3(0.0, 0.0, 12.2), 0.9, 1.4, rgb(0xfff2b0)).emit(6.0);
    b.add("Cap", Sh::Cone, vec3(0.0, 0.0, 14.1), vec3(2.0, 2.0, 1.0), rgb(0x222222));
    b.light("Beacon", vec3(0.0, 0.0, 12.9), 3000.0);
    b.bx("Door", vec3(-0.45, -1.85, 0.0), vec3(0.45, -1.7, 2.0), rgb(DARKWOOD));
}

fn windmill(b: &mut B) {
    b.add("Tower", Sh::Cone, vec3(0.0, 0.0, 5.0), vec3(5.0, 5.0, 12.0), rgb(0xe8e0d0)).rough(0.8);
    b.cyl("Body", vec3(0.0, 0.0, 0.0), 2.0, 7.5, rgb(0xe8e0d0)).rough(0.8);
    b.add("Cap", Sh::Cone, vec3(0.0, 0.0, 8.2), vec3(4.2, 4.2, 1.8), rgb(0x8a4b3a));
    b.add("Hub", Sh::Cyl(16), vec3(0.0, -2.2, 7.6), vec3(0.6, 0.6, 0.6), rgb(DARKWOOD)).tilt(vec3(90.0, 0.0, 0.0));
    for k in 0..4 {
        let a = k as f32 * 90.0 + 20.0;
        let (sa, ca) = a.to_radians().sin_cos();
        b.add(&format!("Sail {}", k + 1), Sh::Box, vec3(ca * 2.8, -2.5, 7.6 + sa * 2.8), vec3(5.0, 0.08, 0.9), rgb(0xf4efe2)).tilt(vec3(0.0, -a, 0.0));
    }
    b.bx("Door", vec3(-0.5, -2.05, 0.0), vec3(0.5, -1.9, 2.0), rgb(DARKWOOD));
}

fn playground(b: &mut B) {
    let red = rgb(0xd23a2a);
    let blue = rgb(0x2a6fd2);
    // Swing set on the left, slide on the right.
    for (i, x) in [-4.5f32, -1.5].into_iter().enumerate() {
        for (k, y) in [-0.8f32, 0.8].into_iter().enumerate() {
            b.add(&format!("Swing Leg {}", i * 2 + k + 1), Sh::Cyl(10), vec3(x, y * 0.6, 1.2), vec3(0.1, 0.1, 2.5), blue).tilt(vec3(y * 20.0, 0.0, 0.0)).metal(0.6);
        }
    }
    b.add("Swing Bar", Sh::Cyl(10), vec3(-3.0, 0.0, 2.4), vec3(0.1, 0.1, 3.2), blue).tilt(vec3(0.0, 90.0, 0.0)).metal(0.6);
    for (i, x) in [-3.75f32, -2.25].into_iter().enumerate() {
        b.bx(&format!("Swing Seat {}", i + 1), vec3(x - 0.25, -0.12, 0.5), vec3(x + 0.25, 0.12, 0.55), red);
        for dx in [-0.2f32, 0.2] {
            b.bx(&format!("Swing Chain {}", i + 1), vec3(x + dx - 0.01, -0.01, 0.55), vec3(x + dx + 0.01, 0.01, 2.4), rgb(METAL)).metal(1.0);
        }
    }
    b.bx("Slide Deck", vec3(1.5, -0.6, 1.8), vec3(2.7, 0.6, 1.9), rgb(0xf2c200));
    for (i, (x, y)) in [(1.55, -0.55), (2.65, -0.55), (1.55, 0.55), (2.65, 0.55)].into_iter().enumerate() {
        b.bx(&format!("Slide Post {}", i + 1), vec3(x - 0.05, y - 0.05, 0.0), vec3(x + 0.05, y + 0.05, 2.6), blue);
    }
    b.add("Slide", Sh::Box, vec3(4.2, 0.0, 1.0), vec3(3.4, 1.0, 0.08), red).tilt(vec3(0.0, 33.0, 0.0)).rough(0.3);
    for k in 0..6 {
        b.bx(&format!("Ladder Rung {}", k + 1), vec3(1.2, -0.4, 0.3 * k as f32 + 0.2), vec3(1.3, 0.4, 0.3 * k as f32 + 0.25), rgb(METAL)).metal(1.0);
    }
    b.bx("Sand", vec3(-6.0, -2.5, 0.0), vec3(6.5, 2.5, 0.03), rgb(0xe3cf9a)).rough(1.0);
}

fn fountain(b: &mut B) {
    let stone = rgb(0xc9c3b6);
    b.add("Basin", Sh::Tube(0.88), vec3(0.0, 0.0, 0.3), vec3(4.0, 4.0, 0.6), stone).rough(0.8);
    b.cyl("Water", vec3(0.0, 0.0, 0.05), 1.78, 0.4, rgb(0x4aa8e0)).metal(0.3).rough(0.05);
    b.cyl("Pillar", vec3(0.0, 0.0, 0.0), 0.25, 1.6, stone);
    b.cyl("Bowl", vec3(0.0, 0.0, 1.6), 0.9, 0.2, stone);
    b.cyl("Top", vec3(0.0, 0.0, 1.8), 0.12, 0.6, stone);
    b.add("Spray", Sh::Cone, vec3(0.0, 0.0, 2.2), vec3(0.6, 0.6, 0.9), rgb(0xbfe6ff)).tilt(vec3(180.0, 0.0, 0.0)).emit(0.5);
}
