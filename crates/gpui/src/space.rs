//! maynard: a three-dimensional space painted inside a window: objects made of triangle meshes and
//! physically based materials, lit by a sun with shadows, by the light of the surroundings and by
//! glowing panels, and seen through a camera.
//!
//! This module only describes what is to be seen, in meters, right-handed with y pointing up. The
//! platform's renderer draws it. A [`Space`] never changes: something that moves is a new space
//! built from the same meshes and textures, which stay on the GPU. So the renderer draws a space
//! again only when the space, the camera or the size differs from the last frame, and draws its
//! shadows again only when the space differs.

use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use glam::{Affine2, Affine3A, Mat4, Vec2, Vec3, Vec4};
use thiserror::Error;

use crate::{Bounds, Canvas, ContentMask, DrawOrder, ScaledPixels, canvas};

pub use glam;

/// An element that shows `space` as seen by `camera`, filling its bounds. Where no object is, what
/// lies behind the element stays visible.
pub fn space_view(space: Arc<Space>, camera: Camera) -> Canvas<()> {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| window.paint_space(bounds, space, camera),
    )
}

/// A color or an amount of light as linear red, green and blue. Light may exceed 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinearRgb(Vec3);

impl LinearRgb {
    /// No light.
    pub const BLACK: Self = Self(Vec3::ZERO);
    /// A surface that gives back all light, or light of strength 1.
    pub const WHITE: Self = Self(Vec3::ONE);

    /// Takes linear components; negative ones become 0.
    pub fn new(red: f32, green: f32, blue: f32) -> Self {
        Self(Vec3::new(red, green, blue).max(Vec3::ZERO))
    }

    /// The same color with its light multiplied by `strength`.
    pub fn times(self, strength: f32) -> Self {
        Self(self.0 * strength.max(0.))
    }

    /// The components as a vector.
    pub fn to_vec3(self) -> Vec3 {
        self.0
    }
}

/// A corner of a mesh's triangles.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Vertex {
    /// Where the corner lies, in meters.
    pub position: [f32; 3],
    /// The direction the surface faces there, of length 1.
    pub normal: [f32; 3],
    /// Where the corner lies on the material's textures; 1 is the texture's full width or height.
    pub uv: [f32; 2],
}

/// Why vertices and indices do not make a [`Mesh`].
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum MeshError {
    /// There is no triangle.
    #[error("the mesh has no triangles")]
    Empty,
    /// The number of indices is no multiple of three.
    #[error("{0} indices do not make whole triangles")]
    IncompleteTriangle(usize),
    /// An index points past the vertices.
    #[error("index {index} points past the mesh's {vertices} vertices")]
    IndexOutOfRange {
        /// The index.
        index: u32,
        /// How many vertices there are.
        vertices: usize,
    },
    /// A position is infinite or not a number.
    #[error("the mesh has a vertex without a finite position")]
    NotFinite,
}

/// Identifies a mesh for as long as the program runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MeshId(u64);

/// Identifies a texture for as long as the program runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextureId(u64);

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The shape of an object: triangles, counter-clockwise when seen from their front. Cloning shares it.
#[derive(Clone, Debug)]
pub struct Mesh(Arc<Triangles>);

#[derive(Debug)]
struct Triangles {
    id: MeshId,
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    extent: Extent,
}

impl Mesh {
    /// Makes a mesh of `vertices`, three `indices` per triangle.
    pub fn new(vertices: Vec<Vertex>, indices: Vec<u32>) -> Result<Self, MeshError> {
        if !indices.len().is_multiple_of(3) {
            return Err(MeshError::IncompleteTriangle(indices.len()));
        }
        if let Some(&index) = indices
            .iter()
            .find(|&&index| index as usize >= vertices.len())
        {
            return Err(MeshError::IndexOutOfRange {
                index,
                vertices: vertices.len(),
            });
        }
        let positions = vertices.iter().map(|vertex| Vec3::from(vertex.position));
        if !positions.clone().all(Vec3::is_finite) {
            return Err(MeshError::NotFinite);
        }
        let extent = match Extent::around(positions) {
            Some(extent) if !indices.is_empty() => extent,
            _ => return Err(MeshError::Empty),
        };
        Ok(Self(Arc::new(Triangles {
            id: MeshId(next_id()),
            vertices,
            indices,
            extent,
        })))
    }

    /// The mesh's identity, which its clones share.
    pub fn id(&self) -> MeshId {
        self.0.id
    }

    /// The corners.
    pub fn vertices(&self) -> &[Vertex] {
        &self.0.vertices
    }

    /// Three indices into the vertices per triangle.
    pub fn indices(&self) -> &[u32] {
        &self.0.indices
    }
}

/// The smallest box along the axes that holds some points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extent {
    min: Vec3,
    max: Vec3,
}

impl Extent {
    /// The box around `points`; there is none without points.
    pub fn around(points: impl IntoIterator<Item = Vec3>) -> Option<Self> {
        points
            .into_iter()
            .map(|point| Self {
                min: point,
                max: point,
            })
            .reduce(Self::union)
    }

    fn union(self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// The corner with the smallest coordinates.
    pub fn min(self) -> Vec3 {
        self.min
    }

    /// The corner with the largest coordinates.
    pub fn max(self) -> Vec3 {
        self.max
    }

    fn corners(self) -> [Vec3; 8] {
        std::array::from_fn(|corner| {
            Vec3::select(
                glam::BVec3::new(corner & 1 != 0, corner & 2 != 0, corner & 4 != 0),
                self.max,
                self.min,
            )
        })
    }

    /// The box around this one once `placement` moved it.
    fn placed(self, placement: Affine3A) -> Self {
        let corners = self
            .corners()
            .map(|corner| placement.transform_point3(corner));
        corners[1..].iter().fold(
            Self {
                min: corners[0],
                max: corners[0],
            },
            |extent, &corner| {
                extent.union(Self {
                    min: corner,
                    max: corner,
                })
            },
        )
    }
}

/// What the pixels of a [`Texture`] stand for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Texels {
    /// Colors as seen on a screen (sRGB).
    Colors,
    /// The directions of a normal map.
    Normals,
}

/// Why pixels do not make a [`Texture`].
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
#[error("{bytes} bytes are not an RGBA picture of {width} x {height} pixels")]
pub struct TextureError {
    width: u32,
    height: u32,
    bytes: usize,
}

/// A picture laid on objects. Cloning shares it.
#[derive(Clone, Debug)]
pub struct Texture(Arc<Picture>);

#[derive(Debug)]
struct Picture {
    id: TextureId,
    texels: Texels,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Texture {
    /// Makes a texture of `rgba`, four bytes per pixel, row by row from the top.
    pub fn new(
        texels: Texels,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    ) -> Result<Self, TextureError> {
        let expected = u64::from(width) * u64::from(height) * 4;
        if expected == 0 || expected != rgba.len() as u64 {
            return Err(TextureError {
                width,
                height,
                bytes: rgba.len(),
            });
        }
        Ok(Self(Arc::new(Picture {
            id: TextureId(next_id()),
            texels,
            width,
            height,
            rgba,
        })))
    }

    /// The texture's identity, which its clones share.
    pub fn id(&self) -> TextureId {
        self.0.id
    }

    /// What the pixels stand for.
    pub fn texels(&self) -> Texels {
        self.0.texels
    }

    /// The width in pixels.
    pub fn width(&self) -> u32 {
        self.0.width
    }

    /// The height in pixels.
    pub fn height(&self) -> u32 {
        self.0.height
    }

    /// The pixels, four bytes each, row by row from the top.
    pub fn rgba(&self) -> &[u8] {
        &self.0.rgba
    }
}

/// A texture and how it lies on a surface. It repeats in both directions.
#[derive(Clone, Debug)]
pub struct TextureMap {
    /// The texture.
    pub texture: Texture,
    /// Turns the mesh's texture coordinates into the texture's.
    pub placement: Affine2,
}

/// Small bumps of a surface, given as the directions it faces.
#[derive(Clone, Debug)]
pub struct Relief {
    /// The normal map.
    pub map: TextureMap,
    /// How deep the bumps look; 1 is as in the map.
    pub depth: f32,
}

/// A clear layer over a surface, like the glaze of a cup or varnish.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coat {
    /// How much of the surface it covers, 0 to 1.
    pub strength: f32,
    /// How dull it is, 0 (mirror) to 1.
    pub roughness: f32,
}

/// Which side of a mesh's triangles is visible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sides {
    /// Only the front, as for closed bodies.
    Front,
    /// Front and back, as for paper and leaves.
    Both,
}

/// What a surface is made of.
#[derive(Clone, Debug)]
pub struct Material {
    /// The color, multiplied with the picture if there is one.
    pub color: LinearRgb,
    /// A picture on the surface.
    pub picture: Option<TextureMap>,
    /// Bumps too small for the mesh.
    pub relief: Option<Relief>,
    /// 0 for wood, paper, glaze and the like, 1 for bare metal.
    pub metalness: f32,
    /// How dull the surface is, 0 (mirror) to 1.
    pub roughness: f32,
    /// A clear layer on top.
    pub coat: Option<Coat>,
    /// Which sides are visible.
    pub sides: Sides,
}

impl Material {
    /// A material of one color that does not shine.
    pub fn matte(color: LinearRgb) -> Self {
        Self {
            color,
            picture: None,
            relief: None,
            metalness: 0.,
            roughness: 1.,
            coat: None,
            sides: Sides::Front,
        }
    }
}

/// A mesh of a material at a place.
#[derive(Clone, Debug)]
pub struct Object {
    /// The shape.
    pub mesh: Mesh,
    /// What it is made of.
    pub material: Material,
    /// Where it is, and how it is turned and scaled.
    pub placement: Affine3A,
}

impl Object {
    /// The object after `movement`.
    pub fn moved(&self, movement: Affine3A) -> Self {
        Self {
            placement: movement * self.placement,
            ..self.clone()
        }
    }
}

/// Parallel light from far away that throws shadows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sun {
    towards: Vec3,
    light: LinearRgb,
    radius: f32,
}

impl Sun {
    /// The angle from the middle of the real sun to its rim, in radians.
    pub const REAL_RADIUS: f32 = 0.00465;

    /// A sun that stands in the direction `towards`; there is none without a direction. `light` is
    /// what a white surface facing it gives back, `radius` the angle in radians from its middle to
    /// its rim: the larger, the softer the shadows get with distance.
    pub fn new(towards: Vec3, light: LinearRgb, radius: f32) -> Option<Self> {
        Some(Self {
            towards: towards.try_normalize()?,
            light,
            radius: radius.clamp(0., 0.2),
        })
    }

    /// The direction to the sun, of length 1.
    pub fn towards(self) -> Vec3 {
        self.towards
    }

    /// Its light.
    pub fn light(self) -> LinearRgb {
        self.light
    }

    /// The angle from its middle to its rim, in radians.
    pub fn radius(self) -> f32 {
        self.radius
    }

    /// Turns points of `extent` into the sun's view of them, x and y from -1 to 1 and the depth
    /// from 0 (nearest to the sun) to 1. The second value is the width, height and depth of that
    /// view in meters.
    pub fn view_of(self, extent: Extent) -> (Mat4, Vec3) {
        let up = if self.towards.y.abs() > 0.99 {
            Vec3::Z
        } else {
            Vec3::Y
        };
        let right = up.cross(self.towards).normalize();
        let up = self.towards.cross(right);
        let turn = Mat4::from_cols(
            right.extend(0.),
            up.extend(0.),
            self.towards.extend(0.),
            Vec4::W,
        )
        .transpose();
        let seen = extent.placed(Affine3A::from_mat4(turn));
        // A little more than the objects, so none lies on the rim.
        let margin = Vec3::splat(0.01);
        let (min, max) = (seen.min - margin, seen.max + margin);
        let size = max - min;
        let middle = (min + max) / 2.;
        let fit = Mat4::from_cols(
            Vec4::new(2. / size.x, 0., 0., 0.),
            Vec4::new(0., 2. / size.y, 0., 0.),
            Vec4::new(0., 0., -1. / size.z, 0.),
            Vec4::new(
                -2. * middle.x / size.x,
                -2. * middle.y / size.y,
                max.z / size.z,
                1.,
            ),
        );
        (fit * turn, size)
    }
}

/// Light that comes from everywhere, as from the sky or the walls, ceiling and floor of a room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surroundings {
    /// From above.
    pub above: LinearRgb,
    /// From the sides.
    pub around: LinearRgb,
    /// From below.
    pub below: LinearRgb,
}

/// A glowing rectangle, like a window by day or a lamp's shade. It lights and is mirrored by
/// surfaces in front of it and throws no shadows; it is not visible itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panel {
    /// Its middle.
    pub center: Vec3,
    /// From the middle to the middle of its right edge.
    pub half_width: Vec3,
    /// From the middle to the middle of its upper edge. The panel shines to where `half_width` ×
    /// `half_height` points.
    pub half_height: Vec3,
    /// The light it gives off.
    pub light: LinearRgb,
}

/// All light in a space.
#[derive(Clone, Debug)]
pub struct Lighting {
    sun: Option<Sun>,
    surroundings: Surroundings,
    panels: Vec<Panel>,
}

/// More panels were given than a space can have.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
#[error("{0} panels are more than the {max} a space can have", max = Lighting::MAX_PANELS)]
pub struct TooManyPanels(usize);

impl Lighting {
    /// How many panels a space can have.
    pub const MAX_PANELS: usize = 4;

    /// Puts the light of a space together.
    pub fn new(
        sun: Option<Sun>,
        surroundings: Surroundings,
        panels: Vec<Panel>,
    ) -> Result<Self, TooManyPanels> {
        if panels.len() > Self::MAX_PANELS {
            return Err(TooManyPanels(panels.len()));
        }
        Ok(Self {
            sun,
            surroundings,
            panels,
        })
    }

    /// The sun.
    pub fn sun(&self) -> Option<Sun> {
        self.sun
    }

    /// The light from everywhere.
    pub fn surroundings(&self) -> Surroundings {
        self.surroundings
    }

    /// The glowing panels, at most [`Self::MAX_PANELS`].
    pub fn panels(&self) -> &[Panel] {
        &self.panels
    }
}

/// Objects and the light they stand in.
#[derive(Debug)]
pub struct Space {
    objects: Vec<Object>,
    lighting: Lighting,
}

impl Space {
    /// Makes a space.
    pub fn new(objects: Vec<Object>, lighting: Lighting) -> Self {
        Self { objects, lighting }
    }

    /// The objects.
    pub fn objects(&self) -> &[Object] {
        &self.objects
    }

    /// The light.
    pub fn lighting(&self) -> &Lighting {
        &self.lighting
    }

    /// The box around all objects; there is none in an empty space.
    pub fn extent(&self) -> Option<Extent> {
        self.objects
            .iter()
            .map(|object| object.mesh.0.extent.placed(object.placement))
            .reduce(Extent::union)
    }
}

/// From where and how a space is seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    eye: Vec3,
    /// Turns places in the space into places as seen: x right, y up, looking along -z.
    view: Mat4,
    half_height: f32,
    exposure: f32,
}

impl Camera {
    /// Nothing closer to the eye than this is visible, in meters.
    pub const NEAR: f32 = 0.05;

    /// A camera at `eye` that looks at `target` and sees `field_of_view` radians from the bottom to
    /// the top of its picture. There is none if `target` lies at the eye or straight above or below.
    pub fn new(eye: Vec3, target: Vec3, field_of_view: f32) -> Option<Self> {
        let back = (eye - target).try_normalize()?;
        let right = Vec3::Y.cross(back).try_normalize()?;
        let up = back.cross(right);
        let view = Mat4::from_cols(right.extend(0.), up.extend(0.), back.extend(0.), Vec4::W)
            .transpose()
            * Mat4::from_translation(-eye);
        Some(Self {
            eye,
            view,
            half_height: (field_of_view.clamp(0.01, 3.) / 2.).tan(),
            exposure: 1.,
        })
    }

    /// The same camera with its picture's brightness multiplied by `exposure`.
    pub fn with_exposure(self, exposure: f32) -> Self {
        Self {
            exposure: exposure.max(0.),
            ..self
        }
    }

    /// Where the camera is.
    pub fn eye(self) -> Vec3 {
        self.eye
    }

    /// How much the picture's brightness is multiplied by.
    pub fn exposure(self) -> f32 {
        self.exposure
    }

    /// Turns places in the space into places as seen: x right, y up, looking along -z.
    pub fn view(self) -> Mat4 {
        self.view
    }

    /// Half the picture's width and height at a distance of one meter, for a picture `aspect` times
    /// as wide as high.
    pub fn half_size(self, aspect: f32) -> Vec2 {
        Vec2::new(self.half_height * aspect, self.half_height)
    }

    /// Turns places as seen into places in the picture. The depth is [`Self::NEAR`] over the
    /// distance: 1 at the nearest, 0 at infinity.
    pub fn projection(self, aspect: f32) -> Mat4 {
        let half = self.half_size(aspect);
        Mat4::from_cols(
            Vec4::new(1. / half.x, 0., 0., 0.),
            Vec4::new(0., 1. / half.y, 0., 0.),
            Vec4::new(0., 0., 0., -1.),
            Vec4::new(0., 0., Self::NEAR, 0.),
        )
    }
}

/// A space in a frame's scene.
#[derive(Clone, Debug)]
#[expect(missing_docs)]
pub struct PaintSpace {
    pub order: DrawOrder,
    pub bounds: Bounds<ScaledPixels>,
    pub content_mask: ContentMask<ScaledPixels>,
    pub opacity: f32,
    pub space: Arc<Space>,
    pub camera: Camera,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vertex(position: [f32; 3]) -> Vertex {
        Vertex {
            position,
            normal: [0., 0., 1.],
            uv: [0., 0.],
        }
    }

    #[test]
    fn a_mesh_takes_only_whole_triangles_of_its_own_vertices() {
        let corners = || vec![vertex([0.; 3]), vertex([1., 0., 0.]), vertex([0., 1., 0.])];
        assert!(Mesh::new(corners(), vec![0, 1, 2]).is_ok());
        assert_eq!(Mesh::new(corners(), vec![]).unwrap_err(), MeshError::Empty);
        assert_eq!(
            Mesh::new(corners(), vec![0, 1]).unwrap_err(),
            MeshError::IncompleteTriangle(2)
        );
        assert_eq!(
            Mesh::new(corners(), vec![0, 1, 3]).unwrap_err(),
            MeshError::IndexOutOfRange {
                index: 3,
                vertices: 3
            }
        );
    }

    #[test]
    fn the_camera_puts_its_target_in_the_middle_and_nearer_things_at_a_larger_depth() {
        let camera = Camera::new(Vec3::new(1., 2., 3.), Vec3::new(0., 1., 0.), 0.8).unwrap();
        let picture = camera.projection(1.5) * camera.view();
        let target = picture.project_point3(Vec3::new(0., 1., 0.));
        assert!(target.truncate().length() < 1e-5);
        let nearer = picture.project_point3(Vec3::new(0.5, 1.5, 1.5));
        assert!(nearer.z > target.z && target.z > 0.);
        assert!(Camera::new(Vec3::ZERO, Vec3::Y, 0.8).is_none());
    }

    #[test]
    fn the_suns_view_holds_the_whole_extent() {
        let extent = Extent::around([Vec3::new(-2., 0., -1.), Vec3::new(3., 2., 4.)]).unwrap();
        for towards in [Vec3::Y, Vec3::new(-1., 0.6, 0.4), Vec3::NEG_X] {
            let sun = Sun::new(towards, LinearRgb::WHITE, Sun::REAL_RADIUS).unwrap();
            let (view, _) = sun.view_of(extent);
            for corner in extent.corners() {
                let seen = view.project_point3(corner);
                assert!(seen.x.abs() <= 1. && seen.y.abs() <= 1.);
                assert!((0. ..=1.).contains(&seen.z));
            }
        }
    }
}
