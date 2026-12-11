use glam::{Affine3A, EulerRot, Quat, Vec2, Vec3};

use super::model::SkinModel;

pub const ARM_ROTATION_DEGREES: f32 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartTexture {
    Skin,
    Cape,
    ShadowRectangle,
    ShadowSquare,
}

#[derive(Clone, Copy, Debug)]
pub struct Quad {
    pub vertices: [Vec3; 4],
    pub uvs: [Vec2; 4],
    pub normal: Vec3,
    pub texture: PartTexture,
    pub shadow: bool,
}

#[derive(Clone, Copy)]
struct FaceUv {
    top_left: (u16, u16),
    top_right: (u16, u16),
    bottom_left: (u16, u16),
    bottom_right: (u16, u16),
}

#[derive(Clone, Copy)]
struct CubeUvs {
    north: FaceUv,
    south: FaceUv,
    east: FaceUv,
    west: FaceUv,
    up: FaceUv,
    down: FaceUv,
}

impl FaceUv {
    fn new(x1: u16, y1: u16, x2: u16, y2: u16) -> Self {
        Self {
            top_left: (x1, y1),
            top_right: (x2, y1),
            bottom_left: (x1, y2),
            bottom_right: (x2, y2),
        }
    }

    fn flip_horizontally(self) -> Self {
        Self {
            top_left: self.top_right,
            top_right: self.top_left,
            bottom_left: self.bottom_right,
            bottom_right: self.bottom_left,
        }
    }

    fn normalized(self, width: u32, height: u32) -> [Vec2; 4] {
        let width = width as f32;
        let height = height as f32;
        [
            Vec2::new(
                self.top_left.0 as f32 / width,
                self.top_left.1 as f32 / height,
            ),
            Vec2::new(
                self.top_right.0 as f32 / width,
                self.top_right.1 as f32 / height,
            ),
            Vec2::new(
                self.bottom_left.0 as f32 / width,
                self.bottom_left.1 as f32 / height,
            ),
            Vec2::new(
                self.bottom_right.0 as f32 / width,
                self.bottom_right.1 as f32 / height,
            ),
        ]
    }
}

fn box_uv(x: u16, y: u16, size: [u16; 3]) -> CubeUvs {
    let [size_x, size_y, size_z] = size;
    CubeUvs {
        north: FaceUv::new(x, y, x + size_x, y + size_y),
        south: FaceUv::new(x + size_x + size_z, y, x + size_x * 2 + size_z, y + size_y),
        east: FaceUv::new(x.saturating_sub(size_z), y, x, y + size_y),
        west: FaceUv::new(x + size_x, y, x + size_x + size_z, y + size_y),
        up: FaceUv::new(x, y.saturating_sub(size_z), x + size_x, y),
        down: FaceUv::new(x + size_x, y.saturating_sub(size_z), x + size_x * 2, y),
    }
}

#[derive(Clone, Copy, Debug)]
enum PartKind {
    Head,
    Body,
    LeftArm,
    RightArm,
    LeftLeg,
    RightLeg,
}

impl PartKind {
    const ALL: [Self; 6] = [
        Self::Head,
        Self::Body,
        Self::LeftArm,
        Self::RightArm,
        Self::LeftLeg,
        Self::RightLeg,
    ];

    fn base(self, slim: bool) -> (Vec3, Vec3, [u16; 3], (i32, i32), f32) {
        match self {
            Self::Head => (
                Vec3::new(-4.0, 24.0, -4.0),
                Vec3::new(8.0, 8.0, 8.0),
                [8, 8, 8],
                (32, 0),
                0.5,
            ),
            Self::Body => (
                Vec3::new(-4.0, 12.0, -2.0),
                Vec3::new(8.0, 12.0, 4.0),
                [8, 12, 4],
                (0, 16),
                0.25,
            ),
            Self::LeftArm => {
                let width = if slim { 3.0 } else { 4.0 };
                let x = if slim { -7.0 } else { -8.0 };
                (
                    Vec3::new(x, 12.0, -2.0),
                    Vec3::new(width, 12.0, 4.0),
                    [width as u16, 12, 4],
                    (16, 0),
                    0.25,
                )
            }
            Self::RightArm => {
                let width = if slim { 3.0 } else { 4.0 };
                (
                    Vec3::new(4.0, 12.0, -2.0),
                    Vec3::new(width, 12.0, 4.0),
                    [width as u16, 12, 4],
                    (0, 16),
                    0.25,
                )
            }
            Self::LeftLeg => (
                Vec3::new(-4.0, 0.0, -2.0),
                Vec3::new(4.0, 12.0, 4.0),
                [4, 12, 4],
                (-16, 0),
                0.25,
            ),
            Self::RightLeg => (
                Vec3::new(0.0, 0.0, -2.0),
                Vec3::new(4.0, 12.0, 4.0),
                [4, 12, 4],
                (0, 16),
                0.25,
            ),
        }
    }

    fn uv_start(self) -> (u16, u16) {
        match self {
            Self::Head => (8, 8),
            Self::Body => (20, 20),
            Self::LeftArm => (36, 52),
            Self::RightArm => (44, 20),
            Self::LeftLeg => (20, 52),
            Self::RightLeg => (4, 20),
        }
    }
}

pub fn build_full(cape: bool, model: SkinModel, overlay: bool) -> Vec<Quad> {
    let mut quads = Vec::with_capacity(100);
    push_shadow(&mut quads, 0.0, false);
    for part in PartKind::ALL {
        push_part(&mut quads, part, model == SkinModel::Slim, overlay, true);
    }
    if cape {
        push_cape(&mut quads);
    }
    quads
}

pub fn build_head(overlay: bool) -> Vec<Quad> {
    let mut quads = Vec::with_capacity(24);
    push_shadow(&mut quads, 24.0, true);
    push_part(&mut quads, PartKind::Head, false, overlay, false);
    quads
}

fn push_part(quads: &mut Vec<Quad>, part: PartKind, slim: bool, overlay: bool, open_arms: bool) {
    let (position, size, uv_size, layer_offset, layer_expand) = part.base(slim);
    let uv_start = part.uv_start();
    let mut transform = Affine3A::from_scale_rotation_translation(size, Quat::IDENTITY, position);

    if open_arms {
        if matches!(part, PartKind::LeftArm) {
            rotate_part(
                &mut transform,
                Vec3::new(0.0, 0.0, -ARM_ROTATION_DEGREES),
                position + size * Vec3::new(1.0, 1.0, 0.5),
            );
        } else if matches!(part, PartKind::RightArm) {
            rotate_part(
                &mut transform,
                Vec3::new(0.0, 0.0, ARM_ROTATION_DEGREES),
                position + size * Vec3::new(0.0, 1.0, 0.5),
            );
        }
    }

    push_cube(
        quads,
        transform,
        box_uv(uv_start.0, uv_start.1, uv_size),
        PartTexture::Skin,
        64,
        64,
    );

    if overlay {
        let mut layer_transform = Affine3A::from_scale_rotation_translation(
            size + Vec3::splat(layer_expand * 2.0),
            Quat::IDENTITY,
            position - Vec3::splat(layer_expand),
        );
        if open_arms {
            if matches!(part, PartKind::LeftArm) {
                rotate_part(
                    &mut layer_transform,
                    Vec3::new(0.0, 0.0, -ARM_ROTATION_DEGREES),
                    position + size * Vec3::new(1.0, 1.0, 0.5),
                );
            } else if matches!(part, PartKind::RightArm) {
                rotate_part(
                    &mut layer_transform,
                    Vec3::new(0.0, 0.0, ARM_ROTATION_DEGREES),
                    position + size * Vec3::new(0.0, 1.0, 0.5),
                );
            }
        }
        push_cube(
            quads,
            layer_transform,
            box_uv(
                (uv_start.0 as i32 + layer_offset.0) as u16,
                (uv_start.1 as i32 + layer_offset.1) as u16,
                uv_size,
            ),
            PartTexture::Skin,
            64,
            64,
        );
    }
}

fn push_cape(quads: &mut Vec<Quad>) {
    let position = Vec3::new(-5.0, 8.0, 1.0);
    let size = Vec3::new(10.0, 16.0, 1.0);
    let mut transform = Affine3A::from_scale_rotation_translation(size, Quat::IDENTITY, position);
    rotate_part(
        &mut transform,
        Vec3::new(5.0, 180.0, 0.0),
        Vec3::new(0.0, 24.0, 2.0),
    );
    push_cube(
        quads,
        transform,
        box_uv(1, 1, [10, 16, 1]),
        PartTexture::Cape,
        64,
        32,
    );
}

fn push_shadow(quads: &mut Vec<Quad>, y: f32, square: bool) {
    let texture = if square {
        PartTexture::ShadowSquare
    } else {
        PartTexture::ShadowRectangle
    };
    let translation = Vec3::new(-8.0, y, -8.0);
    let vertices = [
        translation + Vec3::new(0.0, 0.0, 0.0),
        translation + Vec3::new(16.0, 0.0, 0.0),
        translation + Vec3::new(0.0, 0.0, 16.0),
        translation + Vec3::new(16.0, 0.0, 16.0),
    ];
    quads.push(Quad {
        vertices,
        uvs: [
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(0.0, 1.0),
            Vec2::new(1.0, 1.0),
        ],
        normal: Vec3::Y,
        texture,
        shadow: true,
    });
}

fn rotate_part(transform: &mut Affine3A, rotation: Vec3, anchor: Vec3) {
    let rotation = Quat::from_euler(
        EulerRot::YXZ,
        rotation.y.to_radians(),
        rotation.x.to_radians(),
        rotation.z.to_radians(),
    );
    let matrix = Affine3A::from_translation(anchor)
        * Affine3A::from_quat(rotation)
        * Affine3A::from_translation(-anchor);
    *transform = matrix * *transform;
}

fn push_cube(
    quads: &mut Vec<Quad>,
    transform: Affine3A,
    uvs: CubeUvs,
    texture: PartTexture,
    uv_width: u32,
    uv_height: u32,
) {
    let uv = |face: FaceUv| face.normalized(uv_width, uv_height);
    let point = |position: Vec3| transform.transform_point3(position);
    let normal = |normal: Vec3| transform.transform_vector3(normal).normalize();

    push_quad(
        quads,
        [
            point(Vec3::new(1.0, 1.0, 0.0)),
            point(Vec3::new(0.0, 1.0, 0.0)),
            point(Vec3::new(1.0, 0.0, 0.0)),
            point(Vec3::new(0.0, 0.0, 0.0)),
        ],
        uv(uvs.north),
        normal(Vec3::NEG_Z),
        texture,
    );

    push_quad(
        quads,
        [
            point(Vec3::new(0.0, 1.0, 1.0)),
            point(Vec3::new(1.0, 1.0, 1.0)),
            point(Vec3::new(0.0, 0.0, 1.0)),
            point(Vec3::new(1.0, 0.0, 1.0)),
        ],
        uv(uvs.south),
        normal(Vec3::Z),
        texture,
    );

    push_quad(
        quads,
        [
            point(Vec3::new(1.0, 1.0, 1.0)),
            point(Vec3::new(0.0, 1.0, 1.0)),
            point(Vec3::new(1.0, 1.0, 0.0)),
            point(Vec3::new(0.0, 1.0, 0.0)),
        ],
        uv(uvs.up),
        normal(Vec3::Y),
        texture,
    );

    push_quad(
        quads,
        [
            point(Vec3::new(0.0, 0.0, 1.0)),
            point(Vec3::new(1.0, 0.0, 1.0)),
            point(Vec3::new(0.0, 0.0, 0.0)),
            point(Vec3::new(1.0, 0.0, 0.0)),
        ],
        uv(uvs.down.flip_horizontally()),
        normal(Vec3::NEG_Y),
        texture,
    );

    push_quad(
        quads,
        [
            point(Vec3::new(0.0, 1.0, 0.0)),
            point(Vec3::new(0.0, 1.0, 1.0)),
            point(Vec3::new(0.0, 0.0, 0.0)),
            point(Vec3::new(0.0, 0.0, 1.0)),
        ],
        uv(uvs.west),
        normal(Vec3::NEG_X),
        texture,
    );

    push_quad(
        quads,
        [
            point(Vec3::new(1.0, 1.0, 1.0)),
            point(Vec3::new(1.0, 1.0, 0.0)),
            point(Vec3::new(1.0, 0.0, 1.0)),
            point(Vec3::new(1.0, 0.0, 0.0)),
        ],
        uv(uvs.east),
        normal(Vec3::X),
        texture,
    );
}

fn push_quad(
    quads: &mut Vec<Quad>,
    vertices: [Vec3; 4],
    uvs: [Vec2; 4],
    normal: Vec3,
    texture: PartTexture,
) {
    quads.push(Quad {
        vertices,
        uvs,
        normal,
        texture,
        shadow: false,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_scene_contains_shadow_and_layers() {
        let quads = build_full(false, SkinModel::Classic, true);
        assert!(quads.iter().any(|quad| quad.shadow));
        assert_eq!(quads.len(), 1 + 12 * 6);
    }

    #[test]
    fn cape_and_no_overlay_add_expected_parts() {
        let quads = build_full(true, SkinModel::Classic, false);
        assert_eq!(quads.len(), 1 + 6 * 6 + 6);
    }

    #[test]
    fn head_scene_contains_only_head_parts() {
        let quads = build_head(true);
        assert_eq!(quads.len(), 1 + 12);
    }
}
