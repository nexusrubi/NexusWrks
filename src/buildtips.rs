//! Steers AI builders away from piles of plain boxes toward the real modeling tools.

use serde_json::Value;

/// The building rules every AI gets (MCP instructions, the guide and the relay's scene info).
pub const RULES: &str = "BUILD RULES - plain boxes and cylinders look cheap; use the real tools, in this order: \
1) build / prefab: whole detailed models in one command (houses with interiors, rooms, furniture, trees, cars, castles, bridges, shops...). \
2) generate_mesh: one-piece organic models (rock, crystal, tree, pine, bush, mushroom, sword, axe, terrain, island, cloud, gem, vase, barrel, coin, heart, star). \
3) custom_shape: sweep (pipes, cables, rails, handles, tails, horns, tentacles along a path), lathe (bottles, vases, cups, wheels, columns, lamps, domes from a side profile), extrude_shape (any flat outline made 3D: logos, gears, leaves, signs, window frames, letters). \
4) Shaped parts, not boxes: rounded_cube (soft furniture, cushions, car bodies), wedge (roofs, ramps), arch, dome, tube, prism, pyramid, stairs. \
5) Shape the mesh: edit ops (inset + extrude for windows, panels and doors; bevel edges; loop_cut; spin), boolean (cut doors, windows and holes), modifiers bevel (round every hard edge, width 0.03-0.1), subsurf (smooth organic shapes), solidify, array (repeats: fences, rails, steps), mirror (symmetric models), taper, twist, displace. \
6) surface / texture presets (wood, brick, stone, metal, fabric...) and real material values (metallic, roughness, emission) on every part. \
A plain cube or cylinder is only for hidden supports or deliberately blocky (Roblox-brick) styles; when you do use one, give it a bevel modifier and a texture.";

const PLAIN: &[&str] = &["cube", "box", "cylinder", "uv_sphere", "ico_sphere", "sphere", "cone", "plane", "part", "block"];

fn act(c: &Value) -> &str {
    c.get("action").and_then(|v| v.as_str()).unwrap_or("")
}

/// A tip for a batch built mostly from plain primitives with none of the better tools.
pub fn primitive_tip(cmds: &[Value]) -> Option<String> {
    let mut plain = 0;
    for c in cmds {
        let a = act(c);
        let t = c.get("type").or_else(|| c.get("shape")).and_then(|v| v.as_str()).unwrap_or("").to_ascii_lowercase();
        match a {
            "create" | "add" if PLAIN.contains(&t.as_str()) => plain += c.get("count").and_then(|v| v.as_u64()).unwrap_or(1).max(1) as usize,
            "build" | "prefab" | "blueprint" | "generate_mesh" | "custom_shape" | "sweep" | "lathe" | "extrude_shape" | "edit" | "mesh_edit" | "boolean" | "mesh" => return None,
            "modifier" if c.get("type").and_then(|v| v.as_str()).is_some_and(|t| t != "array") => return None,
            _ => {}
        }
    }
    (plain >= 4).then(|| {
        format!(
            "This build used {plain} plain primitives and none of the modeling tools, so it will look blocky. Upgrade it: rounded_cube/wedge/arch/dome instead of boxes, bevel modifiers on hard edges, edit inset+extrude for windows and panels, boolean for holes, custom_shape sweep/lathe/extrude_shape for curved parts, generate_mesh for rocks/trees/props, build for whole houses/cars/furniture, and surface textures. Call guide for details."
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tips_only_for_box_piles() {
        let boxes: Vec<Value> = (0..5).map(|_| json!({"action": "create", "type": "cube"})).collect();
        assert!(primitive_tip(&boxes).is_some());
        let mut good = boxes.clone();
        good.push(json!({"action": "modifier", "type": "bevel"}));
        assert!(primitive_tip(&good).is_none());
        assert!(primitive_tip(&boxes[..2]).is_none());
    }
}
