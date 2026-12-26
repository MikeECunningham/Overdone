//! Common terrain and level writer for the abandoned fields and landscapes.
//! Adapted from Overgrowth Online's field_level.cpp and land_level.cpp.
// SPDX-License-Identifier: Apache-2.0
use std::{fmt::Write, ops::Range};
pub(super) const N: usize = 1024;
pub(super) const IDENTITY: [f64; 4] = [0., 0., 0., 1.];
pub(super) const WHITE: [f64; 3] = [1.; 3];
pub(super) const TURNER: &str = "Data/Objects/IGF_Characters/IGF_TurnerActor.xml";
pub(super) const WALL: &str = "Data/Objects/invisibleblock.xml";
pub(super) type Files = Vec<(String, Vec<u8>)>;

/// The hints live only in the local generator. They neither change an
/// existing recipe's digest nor add data to a map, save or network packet.
pub(super) struct Generated {
    pub files: Files,
    pub fixed: Vec<Range<i32>>,
    pub sites: Vec<[f32; 3]>,
}

/// Order of the masks is the order of the detail-object layers in the XML.
pub(super) struct Layer {
    pub name: &'static str,
    pub file: &'static str,
    pub density: f32,
    pub range: [f32; 2],
    pub conform: f32,
    pub distance: u32,
    pub tint: f32,
}
pub(super) struct Sky {
    pub dome: &'static str,
    pub sun: [f64; 3],
    pub angle: f64,
    pub fog: f64,
}
pub(super) struct Level {
    pub stem: String,
    pub files: Files,
    xml: String,
    next: u32,
    fixed: Vec<Range<i32>>,
}

impl Level {
    pub fn new(
        stem: &str,
        title: &str,
        field: bool,
        arena: bool,
        sky: Sky,
        layers: &[Layer],
    ) -> Self {
        let base = format!("Data/Textures/Terrain/_gen/{stem}");
        let mut xml = format!(
            r##"<?xml version="2.0" ?>
<Type>saved</Type>
<Name>{stem}</Name>
<Title>{title}</Title>
<Description></Description>
<Shader>post</Shader>
<LoadingScreen><Image>Data/Images/full_fallback.png</Image></LoadingScreen>
<Terrain>
    <Heightmap>{base}_hm.png</Heightmap>
    <DetailMap></DetailMap>
    <ColorMap>{base}_c.png</ColorMap>
    <WeightMap>{base}_w.png</WeightMap>
    <DetailMaps>
"##
        );
        let dirt = if field {
            ("dirt.tga", "dirt_normal.png", "dirt")
        } else {
            ("dirt_rubble.tga", "dirt_rubble_normal.tga", "gravel")
        };
        for (colour, normal, material) in [
            ("grass.tga", "grass_normal.png", "grass"),
            ("chipped_rock.tga", "chipped_rock_normal.tga", "rock"),
            ("dead_leaves_c.tga", "dead_leaves_n.tga", "dirt"),
            dirt,
        ] {
            writeln!(xml,r#"        <DetailMap colorpath="Data/Textures/Terrain/DetailTextures/{colour}" normalpath="Data/Textures/Terrain/DetailTextures/{normal}" materialpath="Data/Materials/{material}.xml" />"#).unwrap();
        }
        xml.push_str("    </DetailMaps>\n    <DetailObjects>\n");
        for layer in layers {
            writeln!(xml,r#"        <DetailObject obj_path="Data/Objects/{}" weight_path="{base}_{}.png" normal_conform="{:.2}" density="{:.2}" min_embed="0" max_embed="0.06" min_scale="{:.2}" max_scale="{:.2}" view_distance="{}" jitter_degrees="9" overbright="0.08" tint_weight="{:.2}" />"#,
                layer.file,layer.name,layer.conform,layer.density,layer.range[0],layer.range[1],layer.distance,layer.tint).unwrap();
        }
        let (size, climb, slope) = if field {
            (0.3f32, 0.7f32, 60)
        } else {
            (0.4, 1.5, 50)
        };
        // The engine compares six little-endian floats against this field.
        // Generated maps still build their actual navmesh locally.
        let bytes = [size, 0.2, 1.7, 0.4, climb, slope as f32].map(f32::to_le_bytes);
        let nav_hash = super::adler32(&bytes.concat()) as i32;
        let script = if arena { "multi_arena.as" } else { "" };
        writeln!(
            xml,
            r#"    </DetailObjects>
</Terrain>
<OutOfDate NavMesh="false" NavMeshParamHash="{nav_hash}" />
<AmbientSounds>
    <Ambient path="Data/Sounds/ambient/amb_grassfield_loop" />
</AmbientSounds>
<Script>{script}</Script>
<LevelScriptParameters>"#
        )
        .unwrap();
        if arena {
            xml.push_str(r#"    <parameter name="Achievements" type="string" val="flawless, no_injuries, no_kills" />
    <parameter name="Level Boundaries" type="int" val="1" />
    <parameter name="Objectives" type="string" val="destroy_all" />
"#);
        }
        writeln!(xml,r##"    <parameter name="Fog amount" type="float" val="{:.2}" />
    <parameter name="Custom Shader" type="string" val="#NATURAL #PBR #TERRAIN_NO_EDGE_FADE" />
</LevelScriptParameters>
<NavMeshParameters generate="true" cell_size="{size}" cell_height="0.2" agent_height="1.7" agent_radius="0.4" agent_max_climb="{climb}" agent_max_slope="{slope}" />
<Sky>
    <DomeTexture>Data/Textures/skies/{}</DomeTexture>
    <SunAngularRad>0.15</SunAngularRad>
    <SunColorAngle>{:.3}</SunColorAngle>
    <RayToSun r0="{:.4}" r1="{:.4}" r2="{:.4}" />
</Sky>
<ActorObjects>"##,sky.fog,sky.dome,sky.angle,sky.sun[0],sky.sun[1],sky.sun[2]).unwrap();
        Self {
            stem: stem.to_owned(),
            xml,
            files: Vec::new(),
            next: 1,
            fixed: Vec::new(),
        }
    }
    pub fn object_count(&self) -> u32 {
        self.next - 1
    }
    pub fn finish(mut self) -> Generated {
        self.xml.push_str("</ActorObjects>\n<RecentItems />\n");
        self.files.push((
            format!("Data/Levels/_gen/{}.xml", self.stem),
            self.xml.into_bytes(),
        ));
        Generated {
            files: self.files,
            fixed: self.fixed,
            sites: Vec::new(),
        }
    }
    pub fn png(&mut self, suffix: &str, channels: u8, depth: u8, data: &[u8]) {
        self.files.push((
            format!("Data/Textures/Terrain/_gen/{}_{suffix}.png", self.stem),
            super::png::encode(N, channels, depth, data),
        ));
    }
    pub fn ground(&mut self, vertices: &[[f32; 3]], indices: &[[u32; 3]]) {
        let mut mesh = Vec::with_capacity(16 + 12 * (vertices.len() + indices.len()));
        for w in [
            0x444E5247_u32,
            1,
            vertices.len() as u32,
            indices.len() as u32,
        ] {
            mesh.extend_from_slice(&w.to_le_bytes());
        }
        for v in vertices.iter().flatten() {
            mesh.extend_from_slice(&v.to_le_bytes());
        }
        for i in indices.iter().flatten() {
            mesh.extend_from_slice(&i.to_le_bytes());
        }
        self.files.push((
            format!("Data/Textures/Terrain/_gen/{}_hm.png.ground", self.stem),
            mesh,
        ));
    }
    pub fn object(
        &mut self,
        tag: &str,
        file: &str,
        p: [f64; 3],
        s: [f64; 3],
        q: [f64; 4],
        colour: [f64; 3],
        params: &str,
    ) {
        let id = self.next;
        self.next += 1;
        let xml = &mut self.xml;
        write!(xml,r#"    <{tag} id="{id}" t0="{:.5}" t1="{:.5}" t2="{:.5}" s0="{:.6}" s1="{:.6}" s2="{:.6}" q0="{:.8}" q1="{:.8}" q2="{:.8}" q3="{:.8}""#,
            p[0],p[1],p[2],s[0],s[1],s[2],q[0],q[1],q[2],q[3]).unwrap();
        if !file.is_empty() {
            write!(
                xml,
                r#" type_file="{file}" color_r="{:.4}" color_g="{:.4}" color_b="{:.4}""#,
                colour[0], colour[1], colour[2]
            )
            .unwrap();
        }
        match tag {
            "ActorObject" => xml.push_str(r#" is_player="1""#),
            "PlaceholderObject" => xml.push_str(r#" special_type="0""#),
            _ => {}
        }
        if params.is_empty() {
            writeln!(xml, "><parameters /></{tag}>").unwrap();
        } else {
            writeln!(xml, "><parameters>{params}</parameters></{tag}>").unwrap();
        }
    }
    pub fn env(&mut self, file: &str, p: [f64; 3], s: [f64; 3], q: [f64; 4], colour: [f64; 3]) {
        self.object("EnvObject", file, p, s, q, colour, "");
    }

    /// Opt in a prop whose placement and collision are supplied by this
    /// recipe for the whole match. Use env() for interactive scenery.
    pub fn fixed_env(
        &mut self,
        file: &str,
        p: [f64; 3],
        s: [f64; 3],
        q: [f64; 4],
        colour: [f64; 3],
    ) {
        let id = self.next as i32;
        self.env(file, p, s, q, colour);
        if let Some(last) = self.fixed.last_mut() {
            if last.end == id {
                last.end += 1;
                return;
            }
        }
        self.fixed.push(id..id + 1);
    }
}
/// Each worker receives disjoint, contiguous rows. Join in row order and
/// leave enough CPUs for the game's loading screen and networking.
pub(super) fn rows<T: Send>(buf: &mut [T], width: usize, fill: impl Fn(usize, &mut [T]) + Sync) {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let workers = cores.saturating_sub(1).clamp(1, 8);
    if buf.is_empty() {
        return;
    }
    let block = buf.len().div_ceil(width).div_ceil(workers);
    std::thread::scope(|scope| {
        for (index, chunk) in buf.chunks_mut(block * width).enumerate() {
            let fill = &fill;
            scope.spawn(move || {
                for (j, row) in chunk.chunks_mut(width).enumerate() {
                    fill(index * block + j, row);
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(declare: bool) -> Generated {
        let sky = Sky {
            dome: "",
            sun: WHITE,
            angle: 0.,
            fog: 0.,
        };
        let mut level = Level::new("example", "Example", false, false, sky, &[]);
        for id in 1..=6 {
            if declare && matches!(id, 1 | 2 | 4 | 5) {
                level.fixed_env(WALL, WHITE, WHITE, IDENTITY, WHITE);
            } else {
                level.env(WALL, WHITE, WHITE, IDENTITY, WHITE);
            }
        }
        level.finish()
    }

    #[test]
    fn only_declared_ids_inherit_and_the_recipe_bytes_are_unchanged() {
        let live = sample(false);
        let mixed = sample(true);
        assert!(live.fixed.is_empty());
        assert_eq!(mixed.fixed, [1..3, 4..6]);
        assert_eq!(mixed.files, live.files);
    }
}
