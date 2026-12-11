use std::f32::consts::PI;

use glam::{EulerRot, Mat4, Quat, Vec3, camera::rh::view::look_at_mat4};
use image::{RgbaImage, imageops};
use rayon::prelude::*;

use super::{
    geometry::{PartTexture, Quad},
    texture::{CapeTexture, SHADOW_RECTANGLE, SHADOW_SQUARE, SkinTexture},
};

const SHADOW_AMBIENT: f32 = 0.621;
const SHADOW_INTENSITY: f32 = 2.0;
const NEAR_PLANE: f32 = 0.05;

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub look_at: Vec3,
    pub distance: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub rotate_x: f32,
    pub rotate_y: f32,
    pub fov: f32,
    pub width: u32,
    pub height: u32,
}

impl Camera {
    pub fn full(width: u32, height: u32, rotate_x: f32, rotate_y: f32) -> Self {
        Self {
            look_at: Vec3::new(0.0, 16.5, 0.0),
            distance: 45.0,
            yaw: 20.0,
            pitch: 10.0,
            rotate_x,
            rotate_y,
            fov: 45.0,
            width,
            height,
        }
    }

    pub fn head(size: u32, rotate_x: f32, rotate_y: f32) -> Self {
        Self {
            look_at: Vec3::new(0.0, 28.0, 0.0),
            distance: 19.0,
            yaw: 25.0,
            pitch: 15.0,
            rotate_x,
            rotate_y,
            fov: 45.0,
            width: size,
            height: size,
        }
    }
}

pub struct Scene<'a> {
    pub quads: Vec<Quad>,
    pub camera: Camera,
    pub skin: &'a SkinTexture,
    pub cape: Option<&'a CapeTexture>,
    pub shading: bool,
}

#[derive(Clone, Copy)]
struct ProjectedVertex {
    x: f32,
    y: f32,
    inv_w: f32,
    u: f32,
    v: f32,
}

#[derive(Clone, Copy)]
struct ProjectedTriangle {
    vertices: [ProjectedVertex; 3],
    area: f32,
    inv_area: f32,
    dx0: f32,
    dx1: f32,
    dx2: f32,
    min_x: i32,
    max_x: i32,
    min_y: i32,
    max_y: i32,
    texture: PartTexture,
    shade: f32,
    shadow: bool,
}

struct TextureSet<'a> {
    skin: &'a RgbaImage,
    cape: Option<&'a RgbaImage>,
    shadow_rectangle: &'a RgbaImage,
    shadow_square: &'a RgbaImage,
}

pub fn render_scene(scene: &Scene<'_>) -> RgbaImage {
    let (width, height) = (scene.camera.width, scene.camera.height);
    let scale = supersample_scale(width, height);
    let render_width = width * scale;
    let render_height = height * scale;

    let view = view_matrix(scene.camera);
    let focal = 1.0 / (scene.camera.fov.to_radians() * 0.5).tan();
    let aspect = width as f32 / height as f32;
    let sun = sun_direction(scene.camera.yaw + scene.camera.rotate_y);

    let (shadow_triangles, solid_triangles) =
        project_scene(scene, view, focal, aspect, render_width, render_height, sun);

    let textures = TextureSet {
        skin: &scene.skin.image,
        cape: scene.cape.map(|cape| &cape.image),
        shadow_rectangle: &SHADOW_RECTANGLE,
        shadow_square: &SHADOW_SQUARE,
    };

    let mut color = vec![0u8; (render_width as usize) * (render_height as usize) * 4];
    let mut depth = vec![0f32; (render_width as usize) * (render_height as usize)];

    color
        .par_chunks_mut(render_width as usize * 4)
        .zip(depth.par_chunks_mut(render_width as usize))
        .enumerate()
        .for_each(|(y, (row_color, row_depth))| {
            for triangle in &shadow_triangles {
                rasterize_row(
                    triangle,
                    y as i32,
                    row_color,
                    row_depth,
                    render_width,
                    &textures,
                );
            }
            for triangle in &solid_triangles {
                rasterize_row(
                    triangle,
                    y as i32,
                    row_color,
                    row_depth,
                    render_width,
                    &textures,
                );
            }
        });

    downsample(&color, render_width, render_height, width, height, scale)
}

fn project_scene(
    scene: &Scene<'_>,
    view: Mat4,
    focal: f32,
    aspect: f32,
    width: u32,
    height: u32,
    sun: Vec3,
) -> (Vec<ProjectedTriangle>, Vec<ProjectedTriangle>) {
    let mut shadow_triangles = Vec::new();
    let mut solid_triangles = Vec::new();

    for quad in &scene.quads {
        let mut vertices = [ProjectedVertex {
            x: 0.0,
            y: 0.0,
            inv_w: 0.0,
            u: 0.0,
            v: 0.0,
        }; 4];
        let mut visible = true;

        for (index, (position, uv)) in quad.vertices.iter().zip(quad.uvs).enumerate() {
            let view_position = view.transform_point3(*position);
            let depth = -view_position.z;
            if depth <= NEAR_PLANE {
                visible = false;
                break;
            }
            let inv_w = 1.0 / depth;
            let ndc_x = view_position.x * focal / aspect * inv_w;
            let ndc_y = view_position.y * focal * inv_w;
            vertices[index] = ProjectedVertex {
                x: (ndc_x * 0.5 + 0.5) * width as f32,
                y: (1.0 - (ndc_y * 0.5 + 0.5)) * height as f32,
                inv_w,
                u: uv.x,
                v: uv.y,
            };
        }

        if !visible {
            continue;
        }

        let shade = if scene.shading {
            shadow_factor(quad.normal, sun)
        } else {
            1.0
        };

        for indices in [[2usize, 0, 3], [0, 1, 3]] {
            if let Some(triangle) = build_triangle(
                [
                    vertices[indices[0]],
                    vertices[indices[1]],
                    vertices[indices[2]],
                ],
                quad.texture,
                shade,
                quad.shadow,
                width,
                height,
            ) {
                if quad.shadow {
                    shadow_triangles.push(triangle);
                } else {
                    solid_triangles.push(triangle);
                }
            }
        }
    }

    (shadow_triangles, solid_triangles)
}

fn build_triangle(
    vertices: [ProjectedVertex; 3],
    texture: PartTexture,
    shade: f32,
    shadow: bool,
    width: u32,
    height: u32,
) -> Option<ProjectedTriangle> {
    let [a, b, c] = vertices;
    let area = edge(a, b, c);
    if area.abs() < 1e-6 {
        return None;
    }

    let min_x = a.x.min(b.x).min(c.x).floor().max(0.0);
    let max_x = a.x.max(b.x).max(c.x).ceil().min(width as f32 - 1.0);
    let min_y = a.y.min(b.y).min(c.y).floor().max(0.0);
    let max_y = a.y.max(b.y).max(c.y).ceil().min(height as f32 - 1.0);

    if min_x > max_x || min_y > max_y {
        return None;
    }

    Some(ProjectedTriangle {
        vertices,
        area,
        inv_area: 1.0 / area,
        dx0: b.y - c.y,
        dx1: c.y - a.y,
        dx2: a.y - b.y,
        min_x: min_x as i32,
        max_x: max_x as i32,
        min_y: min_y as i32,
        max_y: max_y as i32,
        texture,
        shade,
        shadow,
    })
}

fn rasterize_row(
    triangle: &ProjectedTriangle,
    y: i32,
    row_color: &mut [u8],
    row_depth: &mut [f32],
    width: u32,
    textures: &TextureSet<'_>,
) {
    if y < triangle.min_y || y > triangle.max_y {
        return;
    }

    let [a, b, c] = triangle.vertices;
    let py = y as f32 + 0.5;
    let x_start = triangle.min_x.max(0);
    let x_end = triangle.max_x.min(width as i32 - 1);
    if x_start > x_end {
        return;
    }

    let px = x_start as f32 + 0.5;
    let mut w0 = edge_at(b, c, px, py);
    let mut w1 = edge_at(c, a, px, py);
    let mut w2 = edge_at(a, b, px, py);
    let positive = triangle.area > 0.0;

    for x in x_start..=x_end {
        let inside = if positive {
            w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0
        } else {
            w0 <= 0.0 && w1 <= 0.0 && w2 <= 0.0
        };

        if inside {
            let b0 = w0 * triangle.inv_area;
            let b1 = w1 * triangle.inv_area;
            let b2 = w2 * triangle.inv_area;
            let inv_w = b0 * a.inv_w + b1 * b.inv_w + b2 * c.inv_w;

            if inv_w > 0.0 {
                let u = (b0 * a.u * a.inv_w + b1 * b.u * b.inv_w + b2 * c.u * c.inv_w) / inv_w;
                let v = (b0 * a.v * a.inv_w + b1 * b.v * b.inv_w + b2 * c.v * c.inv_w) / inv_w;
                let pixel_index = x as usize * 4;

                if triangle.shadow {
                    let [red, green, blue, alpha] = sample_shadow(textures, triangle.texture, u, v);
                    if alpha > 0 {
                        blend(
                            &mut row_color[pixel_index..pixel_index + 4],
                            red,
                            green,
                            blue,
                            alpha,
                        );
                    }
                } else {
                    let depth_index = x as usize;
                    if inv_w > row_depth[depth_index] {
                        let sample = sample_solid(textures, triangle.texture, u, v);
                        if sample[3] > 0 {
                            row_depth[depth_index] = inv_w;
                            let red = shade_channel(sample[0], triangle.shade);
                            let green = shade_channel(sample[1], triangle.shade);
                            let blue = shade_channel(sample[2], triangle.shade);
                            blend(
                                &mut row_color[pixel_index..pixel_index + 4],
                                red,
                                green,
                                blue,
                                sample[3],
                            );
                        }
                    }
                }
            }
        }

        w0 += triangle.dx0;
        w1 += triangle.dx1;
        w2 += triangle.dx2;
    }
}

fn sample_solid(textures: &TextureSet<'_>, texture: PartTexture, u: f32, v: f32) -> [u8; 4] {
    let image = match texture {
        PartTexture::Skin => Some(textures.skin),
        PartTexture::Cape => textures.cape,
        PartTexture::ShadowRectangle | PartTexture::ShadowSquare => None,
    };
    match image {
        Some(image) => sample_nearest(image, u, v),
        None => [0, 0, 0, 0],
    }
}

fn sample_shadow(textures: &TextureSet<'_>, texture: PartTexture, u: f32, v: f32) -> [u8; 4] {
    let image = match texture {
        PartTexture::ShadowRectangle => textures.shadow_rectangle,
        PartTexture::ShadowSquare => textures.shadow_square,
        PartTexture::Skin | PartTexture::Cape => return [0, 0, 0, 0],
    };
    let alpha = sample_bilinear_alpha(image, u, v);
    [0, 0, 0, alpha]
}

#[inline]
fn sample_nearest(image: &RgbaImage, u: f32, v: f32) -> [u8; 4] {
    let width = image.width() as i32;
    let height = image.height() as i32;
    let x = ((u * width as f32).floor() as i32).clamp(0, width - 1) as usize;
    let y = ((v * height as f32).floor() as i32).clamp(0, height - 1) as usize;
    let index = (y * width as usize + x) * 4;
    let data = image.as_raw();
    [
        data[index],
        data[index + 1],
        data[index + 2],
        data[index + 3],
    ]
}

#[inline]
fn sample_bilinear_alpha(image: &RgbaImage, u: f32, v: f32) -> u8 {
    let width = image.width();
    let height = image.height();
    let x = u.clamp(0.0, 1.0) * (width - 1) as f32;
    let y = v.clamp(0.0, 1.0) * (height - 1) as f32;
    let x0 = x.floor() as u32;
    let y0 = y.floor() as u32;
    let x1 = (x0 + 1).min(width - 1);
    let y1 = (y0 + 1).min(height - 1);
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let data = image.as_raw();
    let alpha = |x: u32, y: u32| data[((y * width + x) * 4 + 3) as usize] as f32;
    let top = alpha(x0, y0) * (1.0 - fx) + alpha(x1, y0) * fx;
    let bottom = alpha(x0, y1) * (1.0 - fx) + alpha(x1, y1) * fx;
    (top * (1.0 - fy) + bottom * fy).round() as u8
}

#[inline]
fn shade_channel(channel: u8, shade: f32) -> u8 {
    (channel as f32 * shade).round().clamp(0.0, 255.0) as u8
}

#[inline]
fn blend(destination: &mut [u8], red: u8, green: u8, blue: u8, alpha: u8) {
    if alpha == 255 {
        destination[0] = red;
        destination[1] = green;
        destination[2] = blue;
        destination[3] = 255;
        return;
    }

    let source_alpha = alpha as f32 / 255.0;
    let destination_alpha = destination[3] as f32 / 255.0;
    let output_alpha = source_alpha + destination_alpha * (1.0 - source_alpha);
    if output_alpha <= 0.0 {
        return;
    }

    let blend = |source: u8, destination: u8| {
        ((source as f32 * source_alpha
            + destination as f32 * destination_alpha * (1.0 - source_alpha))
            / output_alpha)
            .round()
            .clamp(0.0, 255.0) as u8
    };

    destination[0] = blend(red, destination[0]);
    destination[1] = blend(green, destination[1]);
    destination[2] = blend(blue, destination[2]);
    destination[3] = (output_alpha * 255.0).round() as u8;
}

fn downsample(
    color: &[u8],
    render_width: u32,
    render_height: u32,
    width: u32,
    height: u32,
    scale: u32,
) -> RgbaImage {
    let mut output = vec![0u8; (width as usize) * (height as usize) * 4];
    let samples = scale * scale;

    output
        .par_chunks_mut(width as usize * 4)
        .enumerate()
        .for_each(|(y, row)| {
            for x in 0..width {
                let mut alpha_sum = 0u32;
                let mut red_sum = 0u32;
                let mut green_sum = 0u32;
                let mut blue_sum = 0u32;

                for sample_y in 0..scale {
                    let source_y = y as u32 * scale + sample_y;
                    if source_y >= render_height {
                        continue;
                    }
                    for sample_x in 0..scale {
                        let source_x = x * scale + sample_x;
                        if source_x >= render_width {
                            continue;
                        }
                        let index = ((source_y * render_width + source_x) * 4) as usize;
                        let alpha = color[index + 3] as u32;
                        alpha_sum += alpha;
                        red_sum += color[index] as u32 * alpha;
                        green_sum += color[index + 1] as u32 * alpha;
                        blue_sum += color[index + 2] as u32 * alpha;
                    }
                }

                let output_index = x as usize * 4;
                if let (Some(red), Some(green), Some(blue)) = (
                    red_sum.checked_div(alpha_sum),
                    green_sum.checked_div(alpha_sum),
                    blue_sum.checked_div(alpha_sum),
                ) {
                    row[output_index] = red as u8;
                    row[output_index + 1] = green as u8;
                    row[output_index + 2] = blue as u8;
                    row[output_index + 3] = (alpha_sum / samples) as u8;
                }
            }
        });

    RgbaImage::from_raw(width, height, output).expect("downsampled image has valid dimensions")
}

fn view_matrix(camera: Camera) -> Mat4 {
    let look = look_from_yaw_pitch(camera.yaw, camera.pitch);
    let offset = -look * camera.distance;
    let rotation = Mat4::from_rotation_y(camera.rotate_y.to_radians())
        * Mat4::from_rotation_x(camera.rotate_x.to_radians());
    let offset = rotation.transform_vector3(offset);
    let up = rotation.transform_vector3(Vec3::Y);
    let position = camera.look_at + offset;
    look_at_mat4(position, camera.look_at, up)
}

fn look_from_yaw_pitch(yaw: f32, pitch: f32) -> Vec3 {
    let (y_sin, y_cos) = ((-yaw).to_radians() - PI).sin_cos();
    let (p_sin, p_cos) = (-pitch).to_radians().sin_cos();
    Vec3::new(y_sin * p_cos, p_sin, y_cos * p_cos) * Vec3::new(-1.0, 1.0, -1.0)
}

fn sun_direction(yaw: f32) -> Vec3 {
    let one_eighty_diff = (yaw.abs() - 180.0).abs();
    let yaw = if one_eighty_diff < 0.01 {
        yaw.abs() + 90.0
    } else if yaw.is_sign_positive() || yaw <= -90.0 {
        yaw
    } else {
        yaw + 90.0
    };
    let aligned_yaw = ((yaw + 180.0) / 90.0).floor() * 90.0;
    let rotation = Quat::from_euler(EulerRot::ZXY, 0.0, 0.0, aligned_yaw.to_radians());
    (rotation * Vec3::new(0.0, -6.21, 6.21)) * Vec3::new(1.0, 1.0, -1.0)
}

#[inline]
fn shadow_factor(normal: Vec3, sun: Vec3) -> f32 {
    (SHADOW_INTENSITY * normal.normalize().dot(-sun.normalize())).clamp(SHADOW_AMBIENT, 1.0)
}

#[inline]
fn edge(a: ProjectedVertex, b: ProjectedVertex, c: ProjectedVertex) -> f32 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

#[inline]
fn edge_at(a: ProjectedVertex, b: ProjectedVertex, px: f32, py: f32) -> f32 {
    (b.x - a.x) * (py - a.y) - (b.y - a.y) * (px - a.x)
}

fn supersample_scale(width: u32, height: u32) -> u32 {
    let pixels = width as u64 * height as u64;
    if pixels <= 600_000 {
        3
    } else if pixels <= 2_000_000 {
        2
    } else {
        1
    }
}

pub fn crop(image: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    imageops::crop_imm(
        image,
        0,
        0,
        width.min(image.width()),
        height.min(image.height()),
    )
    .to_image()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn super_sample_scales_by_size() {
        assert_eq!(supersample_scale(128, 128), 3);
        assert_eq!(supersample_scale(512, 869), 3);
        assert_eq!(supersample_scale(1024, 1738), 2);
    }

    #[test]
    fn camera_views_first_quadrant() {
        let view = view_matrix(Camera::full(512, 869, 0.0, 0.0));
        let position = view.transform_point3(Vec3::new(0.0, 16.5, 0.0));
        assert!(position.z < 0.0);
    }

    #[test]
    fn sun_lights_front_and_top() {
        let sun = sun_direction(20.0);
        assert!(shadow_factor(Vec3::NEG_Z, sun) > 0.99);
        assert!(shadow_factor(Vec3::Y, sun) > 0.99);
        assert!((shadow_factor(Vec3::X, sun) - 0.621).abs() < 0.01);
    }
}
