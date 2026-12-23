//! Numbers that shaders look up by an index, in textures: what each object is like and what materials are like.
//! WebGL2 has no other lists of that length.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

/// Texels in a row.
const WIDTH: u32 = 1024;
/// Vectors for an object, and for a material.
pub(super) const ROWS: usize = 4;
/// A corner says which part it is of in its lower bits, and in the others the number of its [`Spot`].
const PART_BITS: u32 = 12;
/// Parts of a mesh that can have their materials looked up.
pub(super) const MOST_PARTS: usize = 1 << PART_BITS;
/// Numbers there are for small meshes that are drawn with others.
const MOST_SPOTS: u32 = 1 << (32 - PART_BITS);

/// What a corner of a mesh with this spot says besides its part.
pub(super) fn tag(part: u32, spot: u32) -> u32 {
    part | spot << PART_BITS
}

/// The numbers of small meshes that are there once. Number 0 is an object that is nowhere.
#[derive(Default)]
pub(super) struct Spots {
    /// How many are in use, or were.
    pub most: u32,
    free: Vec<u32>,
    /// Those of meshes that are gone, whose triangles are still in a buffer.
    gone: Vec<(u32, wgpu::Buffer, Range<u64>)>,
}

/// The number of a small mesh, as long as it is there.
pub(super) struct Spot {
    pub number: u32,
    /// Where its indices are, in bytes.
    indices: Option<(wgpu::Buffer, Range<u64>)>,
    all: Rc<RefCell<Spots>>,
}

impl Spot {
    pub fn new(all: &Rc<RefCell<Spots>>) -> Option<Spot> {
        let mut a = all.try_borrow_mut().ok()?;
        let number = match a.free.pop() {
            Some(n) => n,
            None if a.most + 1 < MOST_SPOTS => {
                a.most += 1;
                a.most
            }
            None => return None,
        };
        Some(Spot { number, indices: None, all: Rc::clone(all) })
    }

    pub fn lies(&mut self, buffer: &wgpu::Buffer, indices: Range<u64>) {
        self.indices = Some((buffer.clone(), indices));
    }
}

impl Drop for Spot {
    fn drop(&mut self) {
        let Ok(mut a) = self.all.try_borrow_mut() else { return };
        match self.indices.take() {
            Some((buffer, at)) => a.gone.push((self.number, buffer, at)),
            None => a.free.push(self.number),
        }
    }
}

impl Spots {
    /// Takes the triangles of meshes that are gone out of the buffers, so that they are not drawn with their
    /// neighbours. True when there were any.
    pub fn sweep(&mut self, queue: &wgpu::Queue) -> bool {
        let any = !self.gone.is_empty();
        for (number, buffer, at) in self.gone.drain(..) {
            queue.write_buffer(&buffer, at.start, &vec![0; (at.end - at.start) as usize]);
            self.free.push(number);
        }
        any
    }
}

/// A list on the card, that grows with what is written.
pub(super) struct Table {
    texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    format: wgpu::TextureFormat,
    rows: u32,
}

impl Table {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Table {
        Table::of(device, format, 1)
    }

    fn of(device: &wgpu::Device, format: wgpu::TextureFormat, rows: u32) -> Table {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("view3d_table"),
            size: wgpu::Extent3d { width: WIDTH, height: rows, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        Table { view: texture.create_view(&Default::default()), texture, format, rows }
    }

    /// Write `data` from the beginning on. True when the view is another one than before. What a device has no room
    /// for is left out: millions of objects.
    pub fn write(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, mut data: Vec<u8>) -> bool {
        let row = WIDTH as usize * self.format.block_copy_size(None).unwrap_or(4) as usize;
        let most = device.limits().max_texture_dimension_2d;
        let rows = u32::try_from(data.len().div_ceil(row)).unwrap_or(u32::MAX).min(most);
        if rows == 0 {
            return false;
        }
        let grows = rows > self.rows;
        if grows {
            *self = Table::of(device, self.format, rows.next_power_of_two().min(most));
        }
        data.resize(rows as usize * row, 0);
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row as u32), rows_per_image: Some(rows) };
        queue.write_texture(self.texture.as_image_copy(), &data, layout, wgpu::Extent3d { width: WIDTH, height: rows, depth_or_array_layers: 1 });
        grows
    }
}
