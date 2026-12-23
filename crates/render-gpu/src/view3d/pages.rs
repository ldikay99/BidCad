//! Vertices and indices of many meshes in few buffers: a city has thousands of small meshes, and a
//! buffer for each costs more time than what is in it, when it is made and in every frame.

use super::gpu::VERTEX;

/// The first page is small, for a house; each one is twice as large as the last.
const FIRST: u64 = 256 << 10;
const LARGEST: u64 = 8 << 20;

/// Where the triangles of a mesh are. The buffers live as long as a mesh in them does.
pub(super) struct Place {
    /// Tells pages apart.
    pub page: u32,
    pub vertices: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    /// Its first index.
    pub first: u32,
}

struct Page {
    id: u32,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// Bytes for vertices, and for indices.
    size: [u64; 2],
    /// Bytes on the card, and the ones for the next [`Pages::flush`].
    sent: [u64; 2],
    new: [Vec<u8>; 2],
}

impl Page {
    fn new(device: &wgpu::Device, id: u32, size: [u64; 2]) -> Page {
        let make = |size: u64, usage| {
            let usage = usage | wgpu::BufferUsages::COPY_DST;
            device.create_buffer(&wgpu::BufferDescriptor { label: Some("view3d_mesh"), size: size.max(16), usage, mapped_at_creation: false })
        };
        Page {
            id,
            vertices: make(size[0], wgpu::BufferUsages::VERTEX),
            indices: make(size[1], wgpu::BufferUsages::INDEX),
            size,
            sent: [0; 2],
            new: [Vec::new(), Vec::new()],
        }
    }

    fn used(&self) -> [u64; 2] {
        let [v, i] = &self.new;
        [self.sent[0] + v.len() as u64, self.sent[1] + i.len() as u64]
    }

    fn flush(&mut self, queue: &wgpu::Queue) {
        for ((buffer, sent), new) in [&self.vertices, &self.indices].into_iter().zip(&mut self.sent).zip(&mut self.new) {
            if !new.is_empty() {
                queue.write_buffer(buffer, *sent, new);
                *sent += new.len() as u64;
                new.clear();
            }
        }
    }
}

/// Fills one page after the other.
#[derive(Default)]
pub(super) struct Pages {
    open: Option<Page>,
    /// How many there have been.
    pub made: u32,
}

impl Pages {
    /// Room for a mesh of `vertices` and `indices` bytes; `write` gets the number of its first vertex.
    pub fn add(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        [vertices, indices]: [u64; 2],
        write: impl FnOnce(u32) -> [Vec<u8>; 2],
    ) -> Place {
        let limit = LARGEST.min(device.limits().max_buffer_size);
        let fits = |p: &Page| p.used()[0] + vertices <= p.size[0] && p.used()[1] + indices <= p.size[1];
        if vertices.max(indices) > limit / 4 {
            // One of its own.
            self.made += 1;
            let mut p = Page::new(device, self.made, [vertices, indices]);
            p.new = write(0);
            p.flush(queue);
            return Place { page: p.id, vertices: p.vertices, indices: p.indices, first: 0 };
        }
        let page = match self.open.take() {
            Some(p) if fits(&p) => self.open.insert(p),
            last => {
                let mut size = last.as_ref().map_or(FIRST, |p| p.size[0] * 2);
                if let Some(mut p) = last {
                    p.flush(queue);
                }
                size = size.max(vertices).max(indices * 2).min(limit);
                self.made += 1;
                self.open.insert(Page::new(device, self.made, [size, size / 2]))
            }
        };
        let [v, i] = page.used();
        let bytes = write((v / VERTEX) as u32);
        for (new, b) in page.new.iter_mut().zip(bytes) {
            new.extend(b);
        }
        Place { page: page.id, vertices: page.vertices.clone(), indices: page.indices.clone(), first: (i / 4) as u32 }
    }

    /// Sends what was added.
    pub fn flush(&mut self, queue: &wgpu::Queue) {
        if let Some(p) = &mut self.open {
            p.flush(queue);
        }
    }
}
